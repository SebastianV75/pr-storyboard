//! Takes the captures: a page address or an HTML file is opened in Chromium without a window, an
//! image is used as it is. Then the two are compared to find what changed.

use rune::{ImageCache, ImageLimits, RasterFormat};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

#[cfg(not(target_os = "macos"))]
const BROWSERS: &[&str] = &["chromium", "chromium-browser", "google-chrome-stable", "google-chrome", "brave", "microsoft-edge-stable"];
/// macOS apps are not on `PATH`, so they are started from where they get installed.
#[cfg(target_os = "macos")]
const BROWSERS: &[&str] = &[
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "chromium",
];
const LIMIT: Duration = Duration::from_secs(45);
/// Pages are captured at twice their size so they stay sharp.
pub const SCALE: f32 = 2.0;
/// The longest side of a PNG that the window shows, in pixels.
pub const SIDE: u32 = 32_768;

pub struct Pixels {
    pub size: [u32; 2],
    /// Four bytes each, premultiplied.
    pub rgba: Vec<u8>,
}

/// Saves `from` as a PNG at `to`. Returns how many image pixels one of its own pixels takes.
pub fn capture(from: &str, to: &Path, size: [u32; 2]) -> Result<f32, String> {
    let web = from.starts_with("http://") || from.starts_with("https://");
    let html = [".html", ".htm"].iter().any(|e| from.to_lowercase().ends_with(e));
    if !web && !html {
        // localhost:3000 looks like a file without its beginning.
        let hint = if from.contains(':') { ". If it is a page address, start it with http://" } else { "" };
        fs::copy(from, to).map_err(|e| format!("can't read {from}: {e}{hint}"))?;
        return Ok(1.0);
    }
    let url = if web {
        from.to_owned()
    } else {
        let p = fs::canonicalize(from).map_err(|e| format!("can't read {from}: {e}"))?;
        format!("file://{}", p.display().to_string().replace('%', "%25").replace('#', "%23").replace('?', "%3F"))
    };
    let profile = env::temp_dir().join(format!("twoup-{}-{}", std::process::id(), to.file_name().unwrap_or_default().display()));
    let args = [
        "--headless".into(),
        "--hide-scrollbars".into(),
        "--no-first-run".into(),
        "--disable-extensions".into(),
        format!("--window-size={},{}", size[0], size[1]),
        format!("--force-device-scale-factor={SCALE}"),
        // Lets the page load and its entrance animations finish.
        "--virtual-time-budget=6000".into(),
        // A clean profile: no session or cookies of the person end up in a capture.
        format!("--user-data-dir={}", profile.display()),
        format!("--screenshot={}", to.display()),
        url,
    ];
    let set = env::var("TWOUP_BROWSER").ok();
    let mut child = None;
    for b in set.iter().map(String::as_str).chain(BROWSERS.iter().copied()) {
        if let Ok(c) = Command::new(b).args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            child = Some(c);
            break;
        }
    }
    let mut child = child.ok_or("no Chromium-based browser found; install one, set TWOUP_BROWSER, or pass a PNG")?;
    let start = Instant::now();
    let done = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if start.elapsed() < LIMIT => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let _ = fs::remove_dir_all(&profile);
    if done && to.exists() { Ok(SCALE) } else { Err(format!("the browser could not capture {from}. Check that it opens and that its server is running")) }
}

pub fn open(path: &Path) -> Result<Pixels, String> {
    let bytes = fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    // Decode PNGs directly without building an unused mip pyramid or cloning mip 0.
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let img = rune::image::png_rgba8(&bytes).map_err(|e| format!("{} is not an image: {e}", path.display()))?;
        let (w, h) = img.dimensions();
        if w.max(h) > SIDE {
            return Err(format!("{} is larger than the window can show", path.display()));
        }
        let mut rgba = img.into_raw();
        if rgba.as_chunks::<4>().0.iter().any(|px| px[3] != 255) {
            for px in rgba.as_chunks_mut::<4>().0 {
                let a = px[3];
                if a == 255 {
                    continue;
                }
                if a == 0 {
                    px[0] = 0;
                    px[1] = 0;
                    px[2] = 0;
                } else {
                    let a = u16::from(a);
                    px[0] = ((u16::from(px[0]) * a + 127) / 255) as u8;
                    px[1] = ((u16::from(px[1]) * a + 127) / 255) as u8;
                    px[2] = ((u16::from(px[2]) * a + 127) / 255) as u8;
                }
            }
        }
        return Ok(Pixels { size: [w, h], rgba });
    }
    let img = ImageCache::new(Arc::new(|| {})).load(bytes);
    img.wait().map_err(|e| format!("{} is not an image: {e}", path.display()))?;
    img.with_mip(0, |w, h, px| Pixels { size: [w, h], rgba: px.to_vec() }).ok_or_else(|| "empty image".into())
}

/// Why a picture that `open` didn't take is too large, if that is why. It says how large it is and the
/// most it can be, which are the limits of Rune: the memory a PNG takes, and the sides of the others.
/// The window has one more, for the sides of a PNG.
pub fn too_large(path: &Path) -> Option<String> {
    const MEMORY: u64 = 256 << 20;
    let bytes = fs::read(path).ok()?;
    // Without limits, to learn the size of what is over them.
    let any = ImageLimits::new().with_max_source_side(u32::MAX).with_max_source_pixels(u64::MAX).with_max_source_alloc(u64::MAX);
    let (info, format) = rune::probe_raster_with_format(&bytes, any).ok()?;
    let [w, h] = info.encoded_size;
    let is = format!("it is {w}x{h}, and the most is");
    if format != RasterFormat::Png {
        let side = ImageLimits::new().max_side();
        return (w.max(h) > side).then(|| format!("{is} {side} pixels on each side. Make it smaller, or pass a PNG, which can be longer"));
    }
    let (bits, kind) = (*bytes.get(24)?, *bytes.get(25)?);
    let colors = match kind {
        2 => 3,
        4 => 2,
        6 => 4,
        _ => 1,
    };
    // It is drawn with four bytes for each pixel, and read with those it has.
    let most = MEMORY / (u64::from(bits) * colors / 8).max(4);
    let side = most.isqrt();
    let most = match () {
        _ if u64::from(w) * u64::from(h) > most => format!("{most} pixels in all, such as {side}x{side}"),
        _ if w.max(h) > SIDE => format!("{SIDE} pixels on each side"),
        _ => return None,
    };
    Some(format!("{is} {most}. Make it smaller, or capture only the part that changed"))
}

/// The parts that differ, as `[x, y, w, h]` in pixels. Nearby changes count as one part, and `unit`
/// is the size of a page pixel. Both images start at the same corner, so a part past the end of `b`
/// is one that only `a` had. Those go last, and the rest biggest first. When something was added or
/// removed and the rest of the page only moved up or down, what moved is not a part.
pub fn changed(a: &Pixels, b: &Pixels, unit: f32) -> Vec<[f32; 4]> {
    const MOST: usize = 5;
    let cell = (8.0 * unit) as u32;
    let [w, h] = b.size;
    let [aw, ah] = a.size;
    let (b_cols, b_rows) = (w.div_ceil(cell) as usize, h.div_ceil(cell) as usize);
    // The parts are in a grid that holds both images, and `b` may not reach the end of it.
    let (most_w, mut most_h) = (w.max(aw), h.max(ah));
    let cols = most_w.div_ceil(cell) as usize;
    let mut hit = vec![false; cols * most_h.div_ceil(cell) as usize];
    differ(a, b, cell, cols, 0..b_cols, |y| (y < ah as usize).then_some(y), &mut hit);
    if aw > w || ah > h {
        gone(a, b.size, cell as usize, cols, &mut hit);
    }
    // What moved is followed where the images differ, so a sidebar that stayed is not in the way. It is
    // only worth it when it leaves less to look at.
    let differs = |x: &usize| hit.iter().skip(*x).step_by(cols).any(|h| *h);
    let wide = (0..b_cols).find(differs).zip((0..b_cols).rfind(differs)).map(|(from, to)| from..to + 1);
    if let Some(wide) = wide.filter(|_| aw == w)
        && let across = (wide.start * cell as usize..(wide.end * cell as usize).min(w as usize))
        && let Some(moved) = follow(a, b, across.clone(), cell as usize)
    {
        let mut less = vec![false; cols * b_rows];
        differ(a, b, cell, cols, wide, |y| moved.rows[y], &mut less);
        for seam in &moved.seams {
            seam.mark(a, across.clone(), cell as usize, cols, &mut less);
        }
        let count = |hit: &[bool]| hit.iter().filter(|h| **h).count();
        if count(&less) < count(&hit) {
            (hit, most_h) = (less, h);
        }
    }
    let rows = hit.len() / cols;
    let mut seen = vec![false; hit.len()];
    let mut out: Vec<[usize; 4]> = Vec::new();
    const REACH: isize = 3;
    for start in 0..hit.len() {
        if !hit[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut todo = vec![start];
        let mut b = [usize::MAX, usize::MAX, 0, 0];
        while let Some(i) = todo.pop() {
            let (x, y) = (i % cols, i / cols);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            for dy in -REACH..=REACH {
                for dx in -REACH..=REACH {
                    let (nx, ny) = (x as isize + dx, y as isize + dy);
                    if nx >= 0 && ny >= 0 && (nx as usize) < cols && (ny as usize) < rows {
                        let n = ny as usize * cols + nx as usize;
                        if hit[n] && !seen[n] {
                            seen[n] = true;
                            todo.push(n);
                        }
                    }
                }
            }
        }
        out.push(b);
    }
    // One outline inside another says nothing new.
    while let Some((i, j)) = (0..out.len()).flat_map(|i| (0..i).map(move |j| (j, i))).find(|&(i, j)| {
        let (p, q) = (out[i], out[j]);
        p[0] < q[2] && q[0] < p[2] && p[1] < q[3] && q[1] < p[3]
    }) {
        let q = out.remove(j);
        let p = &mut out[i];
        *p = [p[0].min(q[0]), p[1].min(q[1]), p[2].max(q[2]), p[3].max(q[3])];
    }
    out.sort_by_key(|b| (b[0] >= b_cols || b[1] >= b_rows, std::cmp::Reverse((b[2] - b[0]) * (b[3] - b[1]))));
    // When not all fit, one of them still says that something is gone.
    let ends = |b: &[usize; 4]| b[2] > b_cols || b[3] > b_rows;
    if out.len() > MOST && !out[..MOST].iter().any(ends) && let Some(i) = out.iter().position(ends) {
        out.swap(MOST - 1, i);
    }
    out.truncate(MOST);
    let px = |c: usize, max: u32| (c as u32 * cell).min(max) as f32;
    out.iter()
        .map(|b| [px(b[0], most_w), px(b[1], most_h), px(b[2], most_w) - px(b[0], most_w), px(b[3], most_h) - px(b[1], most_h)])
        .collect()
}

/// Marks in `hit` the cells of `b` that differ from `a`. `from` says which row of `a` each row of `b`
/// is compared with; without one, the row is new, and what is not the color of the page is marked.
/// Only the columns in `wide` are looked at.
fn differ(a: &Pixels, b: &Pixels, cell: u32, cols: usize, wide: Range<usize>, from: impl Fn(usize) -> Option<usize>, hit: &mut [bool]) {
    let ([w, h], aw) = (b.size, a.size[0]);
    let b_rows = h.div_ceil(cell) as usize;
    let page = std::cell::LazyCell::new(|| page_color(b, b.size, cell as usize));
    let a_stride = aw as usize * 4;
    let b_stride = w as usize * 4;
    let across = wide.start * cell as usize * 4..(wide.end * cell as usize * 4).min(b_stride);
    for cy in 0..b_rows {
        let y0 = cy as u32 * cell;
        let y1 = (y0 + cell).min(h);
        let hit_row = &mut hit[cy * cols..][wide.clone()];
        for y in y0..y1 {
            let row_b = &b.rgba[y as usize * b_stride..(y as usize + 1) * b_stride];
            if let Some(ya) = from(y as usize) {
                let row_a = &a.rgba[ya * a_stride..(ya + 1) * a_stride];
                // Entire scanline identical: skip all columns in one SIMD memcmp.
                if aw == w && row_a[across.clone()] == row_b[across.clone()] {
                    continue;
                }
                for (cx, cell_hit) in wide.clone().zip(hit_row.iter_mut()) {
                    if *cell_hit {
                        continue;
                    }
                    let x0 = cx as u32 * cell;
                    let x1 = (x0 + cell).min(w);
                    let x0_b = x0 as usize * 4;
                    let x1_b = x1 as usize * 4;
                    let overlap_x1 = x1.min(aw);
                    let overlap_b = overlap_x1 as usize * 4;
                    if x0 < overlap_x1 {
                        let sa = &row_a[x0_b..overlap_b];
                        let sb = &row_b[x0_b..overlap_b];
                        if sa != sb
                            && sa.as_chunks::<4>().0.iter().zip(sb.as_chunks::<4>().0.iter()).any(|(pa, pb)| {
                                pa[0].abs_diff(pb[0]) > 24 || pa[1].abs_diff(pb[1]) > 24 || pa[2].abs_diff(pb[2]) > 24
                            })
                        {
                            *cell_hit = true;
                            continue;
                        }
                    }
                    if overlap_x1 < x1
                        && row_b[overlap_b.max(x0_b)..x1_b].as_chunks::<4>().0.iter().any(|pb| pb[0] < 231 || pb[1] < 231 || pb[2] < 231)
                    {
                        *cell_hit = true;
                    }
                }
            } else {
                for (cx, cell_hit) in wide.clone().zip(hit_row.iter_mut()) {
                    if *cell_hit {
                        continue;
                    }
                    let x0 = cx as u32 * cell;
                    let x1 = (x0 + cell).min(w);
                    if row_b[x0 as usize * 4..x1 as usize * 4].as_chunks::<4>().0.iter().any(|pb| !near(pb, &page)) {
                        *cell_hit = true;
                    }
                }
            }
        }
    }
}

/// Where each row of the new image was in the old one, and the places where rows came or went.
struct Moved {
    rows: Vec<Option<usize>>,
    seams: Vec<Seam>,
}

/// Rows only one of the images has: `old` were in `a`, and `new` are in `b`, at the same place.
struct Seam {
    old: Range<usize>,
    new: Range<usize>,
}

impl Seam {
    /// Something added is already marked by its own pixels. Something removed leaves none, and neither
    /// does more or less space, so the place itself gets a mark, as wide as what was there.
    fn mark(&self, a: &Pixels, across: Range<usize>, cell: usize, cols: usize, hit: &mut [bool]) {
        let last = hit.len() / cols - 1;
        let (top, end) = (self.new.start / cell, self.new.end.div_ceil(cell).max(self.new.start / cell + 1));
        if self.old.is_empty() && hit[top.min(last) * cols..end.min(last + 1) * cols].contains(&true) {
            return;
        }
        let w = a.size[0] as usize;
        let row = |y: usize| &a.rgba.as_chunks::<4>().0[y * w..(y + 1) * w][across.clone()];
        let wide = self.old.clone().fold(None, |wide: Option<(usize, usize)>, y| {
            let row = row(y);
            let (Some(from), Some(to)) = (row.iter().position(|p| !near(p, &row[0])), row.iter().rposition(|p| !near(p, &row[0]))) else {
                return wide;
            };
            Some(wide.map_or((from, to), |(f, t)| (f.min(from), t.max(to))))
        });
        let (from, to) = wide.unwrap_or((0, across.len() - 1));
        hit[top.min(last) * cols..][(across.start + from) / cell..=(across.start + to) / cell].fill(true);
    }
}

/// Finds the parts of `a` that are in `b` higher or lower, looking only `across` some pixels of two
/// images that are as wide. `None` if nothing moved.
/// The rows that appear once in each image say where the rest goes, as in a patience diff.
fn follow(a: &Pixels, b: &Pixels, across: Range<usize>, least: usize) -> Option<Moved> {
    let (ah, bh, stride) = (a.size[1] as usize, b.size[1] as usize, a.size[0] as usize * 4);
    let bytes = |y: usize| y * stride + across.start * 4..y * stride + across.end * 4;
    let (row_a, row_b) = (|y: usize| &a.rgba[bytes(y)], |y: usize| &b.rgba[bytes(y)]);
    let mut once: HashMap<u64, [Option<usize>; 2]> = HashMap::new();
    let mut again = HashSet::new();
    for (side, y, row) in (0..ah).map(|y| (0, y, row_a(y))).chain((0..bh).map(|y| (1, y, row_b(y)))) {
        let sum = sum(row);
        if once.entry(sum).or_default()[side].replace(y).is_some() {
            again.insert(sum);
        }
    }
    let mut pairs: Vec<(usize, usize)> =
        once.iter().filter(|(sum, _)| !again.contains(sum)).filter_map(|(_, &[ya, yb])| Some((yb?, ya?))).collect();
    pairs.sort_unstable();
    // Blocks of equal rows, in order in both images.
    let mut blocks: Vec<[usize; 3]> = Vec::new();
    for (yb, ya) in in_order(&pairs) {
        let (end_b, end_a) = blocks.last().map_or((0, 0), |&[b, a, n]| (b + n, a + n));
        if yb < end_b || ya < end_a || row_a(ya) != row_b(yb) {
            continue;
        }
        let up = (0..(yb - end_b).min(ya - end_a)).take_while(|i| row_a(ya - i - 1) == row_b(yb - i - 1)).count();
        let down = (0..(bh - yb).min(ah - ya)).take_while(|i| row_a(ya + i) == row_b(yb + i)).count();
        // A few equal rows can be a coincidence.
        if up + down >= least {
            blocks.push([yb - up, ya - up, up + down]);
        }
    }
    if blocks.iter().all(|[b, a, _]| a == b) {
        return None;
    }
    let mut moved = Moved { rows: vec![None; bh], seams: Vec::new() };
    let (mut at_b, mut at_a) = (0, 0);
    for [yb, ya, n] in blocks.into_iter().chain([[bh, ah, 0]]) {
        // Between two blocks, what is in both images is compared from the top.
        let both = (yb - at_b).min(ya - at_a);
        (0..both).for_each(|i| moved.rows[at_b + i] = Some(at_a + i));
        let seam = Seam { old: at_a + both..ya, new: at_b + both..yb };
        // In a window that kept its height, what went out or came in at the bottom was only pushed.
        let pushed = yb == bh && ah == bh;
        if !pushed && !(seam.old.is_empty() && seam.new.is_empty()) {
            moved.seams.push(seam);
        }
        (0..n).for_each(|i| moved.rows[yb + i] = Some(ya + i));
        (at_b, at_a) = (yb + n, ya + n);
    }
    Some(moved)
}

/// The most pairs, sorted by the first number, whose second number also goes up.
fn in_order(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![usize::MAX; pairs.len()];
    for (i, p) in pairs.iter().enumerate() {
        let at = ends.partition_point(|&e| pairs[e].1 < p.1);
        if at > 0 {
            before[i] = ends[at - 1];
        }
        if at == ends.len() { ends.push(i) } else { ends[at] = i }
    }
    let mut out: Vec<_> = std::iter::successors(ends.last().copied(), |&i| Some(before[i]).filter(|&i| i != usize::MAX)).map(|i| pairs[i]).collect();
    out.reverse();
    out
}

/// A number for a row of pixels. Two rows with the same one are still compared.
fn sum(row: &[u8]) -> u64 {
    let add = |sum: u64, word: u64| (sum.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    // Four sums at once take a quarter of the time.
    let (blocks, rest) = row.as_chunks::<32>();
    let mut sums = [0; 4];
    for block in blocks {
        for (sum, word) in sums.iter_mut().zip(block.as_chunks::<8>().0) {
            *sum = add(*sum, u64::from_ne_bytes(*word));
        }
    }
    let rest = rest.as_chunks::<4>().0.iter().map(|p| u64::from(u32::from_ne_bytes(*p)));
    sums.into_iter().chain(rest).fold(0, add)
}

/// The most common color in the first `size` pixels of an image.
fn page_color(p: &Pixels, size: [u32; 2], cell: usize) -> [u8; 4] {
    let (stride, [w, h]) = (p.size[0] as usize, size.map(|v| v as usize));
    let row = |y: usize| &p.rgba.as_chunks::<4>().0[y * stride..][..w];
    let mut colors: Vec<[u8; 4]> = (0..h).step_by(cell).flat_map(|y| row(y).iter().step_by(cell).copied()).collect();
    colors.sort_unstable();
    colors.chunk_by(|p, q| p == q).max_by_key(|c| c.len()).map_or([255; 4], |c| c[0])
}

/// The same color for a person.
fn near(p: &[u8; 4], q: &[u8; 4]) -> bool {
    p[0].abs_diff(q[0]) <= 24 && p[1].abs_diff(q[1]) <= 24 && p[2].abs_diff(q[2]) <= 24
}

/// Marks in `hit` what `a` had past the end of a smaller image, of size `kept`. Empty space is not
/// marked: the color of the page, or a line that goes on the same to the end, as a sidebar does.
fn gone(a: &Pixels, kept: [u32; 2], cell: usize, cols: usize, hit: &mut [bool]) {
    let [aw, ah] = a.size.map(|v| v as usize);
    let (w, h) = ((kept[0] as usize).min(aw), (kept[1] as usize).min(ah));
    if w == 0 || h == 0 {
        return;
    }
    let row = |y: usize| &a.rgba.as_chunks::<4>().0[y * aw..(y + 1) * aw];
    // From the part both have, so what is gone never passes for the page.
    let page = page_color(a, [w as u32, h as u32], cell);
    // To the right.
    for y in 0..h {
        let (edge, past) = (&row(y)[w - 1], &row(y)[w..]);
        if past.iter().all(|p| near(p, edge)) {
            continue;
        }
        for (x, p) in (w..).zip(past) {
            if !near(p, &page) {
                hit[y / cell * cols + x / cell] = true;
            }
        }
    }
    // Below, corner included. A row like the one above says nothing new, and most are.
    let edge = row(h - 1);
    let mut goes_on = vec![true; aw];
    for y in (h..ah).filter(|&y| row(y) != row(y - 1)) {
        for ((on, p), e) in goes_on.iter_mut().zip(row(y)).zip(edge) {
            *on = *on && near(p, e);
        }
    }
    let ends: Vec<usize> = (0..aw).filter(|&x| !goes_on[x]).collect();
    for y in (h..ah).filter(|&y| y == h || y % cell == 0 || row(y) != row(y - 1)) {
        let (row, hit) = (row(y), &mut hit[y / cell * cols..][..cols]);
        for &x in &ends {
            if !hit[x / cell] && !near(&row[x], &page) {
                hit[x / cell] = true;
            }
        }
    }
}
