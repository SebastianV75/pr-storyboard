//! Takes the captures: a page address or an HTML file is opened in Chromium without a window, an
//! image is used as it is. Then the two are compared to find what changed.

use rune::{ImageCache, ImageLimits, RasterFormat};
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
/// is one that only `a` had. Those go last, and the rest biggest first.
pub fn changed(a: &Pixels, b: &Pixels, unit: f32) -> Vec<[f32; 4]> {
    const MOST: usize = 5;
    let cell = (8.0 * unit) as u32;
    let [w, h] = b.size;
    let [aw, ah] = a.size;
    // The parts are in a grid that holds both images, and `b` may not reach the end of it.
    let (most_w, most_h) = (w.max(aw), h.max(ah));
    let (cols, rows) = (most_w.div_ceil(cell) as usize, most_h.div_ceil(cell) as usize);
    let (b_cols, b_rows) = (w.div_ceil(cell) as usize, h.div_ceil(cell) as usize);
    let a_stride = aw as usize * 4;
    let b_stride = w as usize * 4;
    let mut hit = vec![false; cols * rows];
    for cy in 0..b_rows {
        let y0 = cy as u32 * cell;
        let y1 = (y0 + cell).min(h);
        let hit_row = &mut hit[cy * cols..][..b_cols];
        for y in y0..y1 {
            let row_b = &b.rgba[y as usize * b_stride..(y as usize + 1) * b_stride];
            if y < ah {
                let row_a = &a.rgba[y as usize * a_stride..(y as usize + 1) * a_stride];
                // Entire scanline identical: skip all columns in one SIMD memcmp.
                if aw == w && row_a == row_b {
                    continue;
                }
                for (cx, cell_hit) in hit_row.iter_mut().enumerate() {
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
                for (cx, cell_hit) in hit_row.iter_mut().enumerate() {
                    if *cell_hit {
                        continue;
                    }
                    let x0 = cx as u32 * cell;
                    let x1 = (x0 + cell).min(w);
                    if row_b[x0 as usize * 4..x1 as usize * 4].as_chunks::<4>().0.iter().any(|pb| pb[0] < 231 || pb[1] < 231 || pb[2] < 231) {
                        *cell_hit = true;
                    }
                }
            }
        }
    }
    if aw > w || ah > h {
        gone(a, b.size, cell as usize, cols, &mut hit);
    }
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

/// Marks in `hit` what `a` had past the end of a smaller image, of size `kept`. Empty space is not
/// marked: the color of the page, or a line that goes on the same to the end, as a sidebar does.
fn gone(a: &Pixels, kept: [u32; 2], cell: usize, cols: usize, hit: &mut [bool]) {
    let [aw, ah] = a.size.map(|v| v as usize);
    let (w, h) = ((kept[0] as usize).min(aw), (kept[1] as usize).min(ah));
    if w == 0 || h == 0 {
        return;
    }
    let same = |p: &[u8; 4], q: &[u8; 4]| p[0].abs_diff(q[0]) <= 24 && p[1].abs_diff(q[1]) <= 24 && p[2].abs_diff(q[2]) <= 24;
    let row = |y: usize| &a.rgba.as_chunks::<4>().0[y * aw..(y + 1) * aw];
    // The most common color in the part both have, so what is gone never passes for the page.
    let mut colors: Vec<[u8; 4]> = (0..h).step_by(cell).flat_map(|y| row(y)[..w].iter().step_by(cell).copied()).collect();
    colors.sort_unstable();
    let page = colors.chunk_by(|p, q| p == q).max_by_key(|c| c.len()).map_or([255; 4], |c| c[0]);
    // To the right.
    for y in 0..h {
        let (edge, past) = (&row(y)[w - 1], &row(y)[w..]);
        if past.iter().all(|p| same(p, edge)) {
            continue;
        }
        for (x, p) in (w..).zip(past) {
            if !same(p, &page) {
                hit[y / cell * cols + x / cell] = true;
            }
        }
    }
    // Below, corner included. A row like the one above says nothing new, and most are.
    let edge = row(h - 1);
    let mut goes_on = vec![true; aw];
    for y in (h..ah).filter(|&y| row(y) != row(y - 1)) {
        for ((on, p), e) in goes_on.iter_mut().zip(row(y)).zip(edge) {
            *on = *on && same(p, e);
        }
    }
    let ends: Vec<usize> = (0..aw).filter(|&x| !goes_on[x]).collect();
    for y in (h..ah).filter(|&y| y == h || y % cell == 0 || row(y) != row(y - 1)) {
        let (row, hit) = (row(y), &mut hit[y / cell * cols..][..cols]);
        for &x in &ends {
            if !hit[x / cell] && !same(&row[x], &page) {
                hit[x / cell] = true;
            }
        }
    }
}
