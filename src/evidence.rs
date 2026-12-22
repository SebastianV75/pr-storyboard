//! The evidence panels: captures, measurements and behavior, each before and after, with the
//! findings pointed at where they happen.

use crate::App;
use crate::capture;
use crate::data::{Capture, Mark, Perf, Spot};
use crate::theme::*;
use crate::ui::*;
use rune::tok::motion;
use rune::{
    Align, Anim, AnimExt, Color, Cursor, Curve, Drag, Edge, El, LineCap, Orientation, Phase,
    ScrollPos, ScrollSource, Shape, Transition, Tx, canvas, col, el, memo, row, text,
};

/// A numbered pin: the same number names the finding in the list. Solid where it's pointed at.
pub fn pin(t: &Theme, n: usize, on: bool) -> El {
    let ink = match (on, t.dark) {
        (false, _) => t.red,
        (true, true) => Color::srgb(0x240806),
        (true, false) => Color::WHITE,
    };
    el().size(18.0, 18.0)
        .radius(9.0)
        .center()
        .fill(if on { t.red } else { t.red.alpha(0.0) })
        .border(1.25, if on { t.red } else { t.red.alpha(0.7) })
        .child(
            text((n + 1).to_string())
                .font(SMALL_MEDIUM.lh(18.0))
                .color(ink),
        )
}

/// How far the outline steps out when its finding is pointed at.
const LOCK: f32 = 3.0;

/// How tall a label is, and how wide it is with only its number.
const CHIP: f32 = 26.0;

fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// Where a mark's label goes, and whether there is room for its words.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    rect: [f32; 4],
    whole: bool,
}

/// Places the labels of `marks` on a capture of `size` so none covers another label or another
/// mark. One without room for its words keeps its number, on a corner of its mark. `wide` is how
/// wide each label is with its words; a mark without a label has none.
fn place(
    marks: &[[f32; 4]],
    wide: &[Option<f32>],
    size: [f32; 2],
    words: bool,
) -> Vec<Option<Place>> {
    const AWAY: f32 = 8.0;
    /// The part of the capture's width a label can take without being asked for.
    const MOST: f32 = 0.65;
    let mut taken: Vec<[f32; 4]> = Vec::new();
    let inside = |r: [f32; 4]| {
        r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= size[0] && r[1] + r[3] <= size[1]
    };
    let mut out = Vec::new();
    for (i, (&[x, y, w, h], wide)) in marks.iter().zip(wide).enumerate() {
        let Some(wide) = *wide else {
            out.push(None);
            continue;
        };
        let around =
            |o: &[f32; 4]| o[0] <= x && o[1] <= y && o[0] + o[2] >= x + w && o[1] + o[3] >= y + h;
        let clear = |r: [f32; 4], taken: &[[f32; 4]]| {
            // A mark inside another can't help being on it.
            !taken.iter().any(|&o| overlap(r, o))
                && !marks
                    .iter()
                    .enumerate()
                    .any(|(j, o)| j != i && !around(o) && overlap(r, *o))
        };
        let wide = wide.min(size[0]);
        // Lined up with the side of the mark that has more room.
        let (l, r) = (x, x + w - wide);
        let (one, two) = if x > size[0] / 2.0 { (r, l) } else { (l, r) };
        let (above, below) = (y - CHIP - AWAY, y + h + AWAY);
        // Not lined up with either, as long as it stays over or under its mark.
        let near = one.clamp(0.0, size[0] - wide);
        let mut spots = vec![
            [one, above],
            [one, below],
            [two, above],
            [two, below],
            [near, above],
            [near, below],
        ];
        if h >= CHIP * 3.0 && w >= wide + AWAY * 2.0 {
            // The mark reaches both edges, and is large enough to lend a corner.
            spots.push([x + AWAY, y + AWAY]);
        }
        let whole = spots
            .into_iter()
            .map(|[x, y]| [x, y, wide, CHIP])
            .find(|&r| words && wide <= size[0] * MOST && inside(r) && clear(r, &taken));
        let rect = whole.unwrap_or_else(|| {
            let hold = |[x, y]: [f32; 2]| {
                [
                    x.clamp(0.0, (size[0] - CHIP).max(0.0)),
                    y.clamp(0.0, (size[1] - CHIP).max(0.0)),
                    CHIP,
                    CHIP,
                ]
            };
            let (l, r, t, b) = (x - 8.0, x + w - 18.0, y - 16.0, y + h - 10.0);
            let corners = [[r, t], [r, b], [l, t], [l, b]].map(hold);
            corners
                .into_iter()
                .find(|&c| !taken.iter().any(|&o| overlap(c, o)))
                .unwrap_or(corners[0])
        });
        taken.push(rect);
        out.push(Some(Place {
            rect,
            whole: whole.is_some(),
        }));
    }
    out
}

/// Where the outline of a mark goes on a capture drawn at `k`.
fn outlined(c: Capture, m: &Mark, k: f32) -> [f32; 4] {
    let (cw, ch) = capture::size(c);
    let [x, y, w, h] = m.rect.map(|v| v * k);
    if m.spot != Spot::Changed {
        return [x, y, w, h];
    }
    // Room for the outline, so it doesn't touch what it points at.
    const AIR: f32 = 4.0;
    let (right, bottom) = ((x + w + AIR).min(cw * k), (y + h + AIR).min(ch * k));
    let (x, y) = ((x - AIR).max(0.0), (y - AIR).max(0.0));
    [x, y, right - x, bottom - y]
}

/// Outlines the marked parts and says what about each, beside it. The finding pointed at is solid
/// red; the others keep to a thin outline. Without `labels`, or without room, only the number
/// stays, on the outline's corner; with `labels`, pointing at it brings its words.
fn callouts(s: &App, c: Capture, k: f32, labels: bool) -> Vec<El> {
    let marks = capture::marks(c);
    let (cw, ch) = capture::size(c);
    let size = [cw * k, ch * k];
    let rects: Vec<_> = marks.iter().map(|m| outlined(c, m, k)).collect();
    // Found by comparing: the outline already says everything there is to say.
    let plain = |m: &Mark| m.spot == Spot::Changed && m.label == "Changed";
    // The words are measured by eye, on the wide side.
    let wide: Vec<_> = marks
        .iter()
        .map(|m| (!plain(m)).then(|| 41.0 + m.label.chars().count() as f32 * 6.8))
        .collect();
    let places = place(&rects, &wide, size, labels);
    marks
        .iter()
        .enumerate()
        .flat_map(|(at, m)| {
            callout(
                s,
                at,
                m,
                rects[at],
                places[at].zip(wide[at]),
                size[0],
                labels,
            )
        })
        .collect()
}

fn callout(
    s: &App,
    at: usize,
    m: &Mark,
    [x, y, w, h]: [f32; 4],
    label: Option<(Place, f32)>,
    cw: f32,
    labels: bool,
) -> Vec<El> {
    let finding = if let Spot::Finding(i) = m.spot {
        Some(i)
    } else {
        None
    };
    let on = finding.is_none_or(|i| s.focus == i);
    let c = Color::srgb(match m.spot {
        Spot::Finding(_) => 0xcf3a31,
        Spot::Fine => 0x1f7a4d,
        Spot::Changed => 0x2864d8,
    });
    let id = finding.map_or(format!("spot-{at}"), |i| i.to_string());
    let out = if on && finding.is_some() { LOCK } else { 0.0 };
    // On opening, the page is read first; then each outline closes in on its spot, in order.
    let wait = 0.1 + 0.04 * at.min(4) as f32;
    let outline = el()
        .key(format!("mark-{id}"))
        .absolute(x - out, y - out)
        .size(w + out * 2.0, h + out * 2.0)
        .radius(7.0 + out)
        .border(
            if on { 2.0 } else { 1.25 },
            if on { c } else { c.alpha(0.75) },
        )
        .fill(c.alpha(if out > 0.0 { 0.08 } else { 0.0 }))
        .transition(Transition::scale(1.05).combined(Transition::opacity()))
        .transition_motion(Curve::tween(0.24, OUT), Anim::INSTANT)
        .enter_delay(wait);
    let Some((place, wide)) = label else {
        return vec![outline];
    };
    let badge = el()
        .key("badge")
        .size(18.0, 18.0)
        .radius(9.0)
        .center()
        .fill(if on { Color::WHITE } else { c })
        .child(match m.spot {
            Spot::Finding(i) => text((i + 1).to_string())
                .font(SMALL_MEDIUM.lh(18.0))
                .color(if on { c } else { Color::WHITE }),
            Spot::Fine => icon(CHECK, 16.0, c),
            Spot::Changed => el().size(6.0, 6.0).radius(3.0).fill(c),
        });
    // Pointed at, a label without room says its words over what is around it.
    let asked = labels
        && !place.whole
        && (s.lit == Some(at) || s.spot == Some(at) || finding == Some(s.focus));
    let words = place.whole || asked;
    let mut chip = row()
        .key(format!("chip-{id}"))
        .label(m.label)
        .h(CHIP)
        .px(4.0)
        .gap(7.0)
        .items_center()
        .radius(13.0)
        .fill(if on { c } else { Color::WHITE })
        .border(1.0, if on { c } else { c.alpha(0.45) })
        .shadow(2.0, 8.0, Color::BLACK.alpha(0.14))
        .child(badge);
    if let Some(i) = finding {
        chip = pressable(chip)
            .role("button")
            .focusable(true)
            .on_press(move |s: &mut App, tx: &mut Tx| crate::view::point(s, i, tx));
    }
    if !labels {
        chip = chip.help(m.label);
    }
    let wide = wide.min(cw);
    if words {
        chip = chip.max_w(wide).pr(10.0).child(
            text(m.label)
                .font(SMALL_MEDIUM)
                .color(if on { Color::WHITE } else { c })
                .truncate()
                .min_w(0.0)
                .shrink(),
        );
    }
    if labels && !place.whole {
        chip = chip.on_hover_change(move |s: &mut App, over, _| {
            if over {
                s.lit = Some(at);
            } else if s.lit == Some(at) {
                s.lit = None;
            }
        });
    }
    let [px, py, pw, _] = place.rect;
    // It grows away from the nearest edge, and stays under the pointer that asked for it.
    let left = if place.whole {
        x <= cw / 2.0
    } else {
        px <= cw / 2.0
    };
    let (px, pw) = match (asked, left) {
        (false, _) => (px, pw),
        (true, true) => (px.min(cw - wide), wide),
        (true, false) => ((px + pw - wide).max(0.0), wide),
    };
    let mut slot = row()
        .key(format!("slot-{id}"))
        .transition_motion(Curve::tween(0.18, OUT), Anim::INSTANT)
        .enter_delay(wait + 0.08)
        .absolute(px, py)
        .w(pw);
    if !left {
        slot = slot.justify_end();
    }
    if asked {
        slot = slot.paint_order(1);
    }
    vec![outline, slot.child(chip)]
}

fn picture(s: &App, c: Capture, after: bool, k: f32) -> El {
    let tag = match c {
        // Real captures hold `Pixels` handles; never retain them in memo across PR switches.
        Capture::Shots(_) => return capture::draw(&s.shots, &s.sharp, c, after, k),
        Capture::Invoices => 1u8,
        Capture::DatePicker => 2,
        Capture::Charts => 3,
    };
    memo(
        if after { "shot-after" } else { "shot-before" },
        (tag, after, k.to_bits()),
        || capture::draw(&s.shots, &s.sharp, c, after, k),
    )
}

fn tag(label: &str) -> El {
    row()
        .h(24.0)
        .px(9.0)
        .items_center()
        .radius(6.0)
        .fill(Color::srgb(0x101214).alpha(0.82))
        .child(text(label).font(SMALL_MEDIUM).color(Color::WHITE))
}

/// The two captures, one over the other with a divider or next to each other. Both are always the
/// same two frames, so changing mode moves them instead of replacing them.
pub fn interface(s: &App, t: &Theme, c: Capture, w: f32) -> El {
    if matches!(c, Capture::Shots(_)) && s.broken(1) {
        return missing(
            t,
            "This capture can't be opened",
            "The image is missing or damaged. Ask for it again.".into(),
        );
    }
    let caption = match c {
        Capture::Shots(_) if s.broken(0) => {
            "The capture from before can't be opened: it is missing or damaged."
        }
        Capture::Shots(p) if p.before.is_none() => "This page did not exist before.",
        Capture::Shots(p) if p.marks.is_empty() => {
            "Before and after look the same. The captures may not show the change."
        }
        _ => return compare(s, t, c, w),
    };
    col()
        .w(w)
        .items_center()
        .gap(10.0)
        .child(compare(s, t, c, w))
        .child(text(caption).font(BODY).color(t.text_2))
}

const GAP: f32 = 14.0;

/// How a capture is laid out: how large it is drawn, and the frame it is seen through. At 1× the
/// frame holds all of it.
#[derive(Clone, Copy, Debug)]
pub struct Fit {
    /// The capture as drawn.
    pub w: f32,
    pub h: f32,
    /// The frame.
    pub vw: f32,
    pub vh: f32,
}

impl Fit {
    pub fn new(c: Capture, [room, tall]: [f32; 2], zoom: f32, sides: bool) -> Fit {
        let (cw, ch) = capture::size(c);
        let slot = if sides { (room - GAP) / 2.0 } else { room };
        let k = (slot / cw).min(most_scale(c)) * zoom;
        let (w, h) = (cw * k, ch * k);
        Fit {
            w,
            h,
            vw: w.min(slot),
            vh: if zoom > 1.0 { h.min(tall) } else { h },
        }
    }

    /// `at` moved the least that keeps the frame full.
    pub fn held(&self, at: [f32; 2]) -> [f32; 2] {
        let hold = |at: f32, v: f32, all: f32| {
            let half = (v / all / 2.0).min(0.5);
            at.clamp(half, 1.0 - half)
        };
        [hold(at[0], self.vw, self.w), hold(at[1], self.vh, self.h)]
    }

    /// How far into the capture the frame starts, with `at` in its middle.
    pub fn offset(&self, at: [f32; 2]) -> [f32; 2] {
        let [x, y] = self.held(at);
        [
            (x * self.w - self.vw / 2.0).max(0.0),
            (y * self.h - self.vh / 2.0).max(0.0),
        ]
    }

    /// The middle of the frame when it starts at `offset`.
    pub fn middle(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        self.held([(x + self.vw / 2.0) / self.w, (y + self.vh / 2.0) / self.h])
    }
}

/// Fitted images are never blown up past their own pixels.
fn most_scale(c: Capture) -> f32 {
    if matches!(c, Capture::Shots(_)) {
        (capture::tallest(c) / capture::size(c).1).min(1.0)
    } else {
        f32::MAX
    }
}

/// How far to zoom in is still worth it: four points for each pixel.
pub fn most_zoom(c: Capture, room: f32) -> f32 {
    4.0 / (room / capture::size(c).0).min(most_scale(c))
}

fn compare(s: &App, t: &Theme, c: Capture, room: f32) -> El {
    const NAMES: f32 = 24.0;
    let both = capture::has_before(c);
    let sides = s.side_by_side && both;
    let Fit {
        w: pw,
        h: ph,
        vw,
        vh,
    } = s.fit(c);
    let fit = s.fit(c);
    let [ox, oy] = fit.offset(s.at);
    let zoomed = s.zoom > 1.0;
    // Drawn once at the size of the slider and scaled, so the picture grows and shrinks as one.
    let base = Fit::new(c, s.room.get(), 1.0, false);
    let (w, h, z) = (base.w, base.h, pw / base.w);
    let k = w / capture::size(c).0;
    let x = (s.split * vw).clamp(0.0, vw);
    let top = if sides { NAMES } else { 0.0 };
    let from = (room - if sides { vw * 2.0 + GAP } else { vw }) / 2.0;
    let left = if sides { from + vw + GAP } else { from };

    let shot = |after: bool| {
        el().key("shot")
            .absolute(-ox, -oy)
            .size(w, h)
            .origin(0.0, 0.0)
            .scale(z)
            .child(picture(s, c, after, k))
    };
    let edge = || {
        el().key("edge")
            .absolute(0.0, 0.0)
            .size(vw, vh)
            .radius(9.0)
            .border(1.0, t.line_strong)
    };
    let new = el()
        .key("frame-after")
        .absolute(left, top)
        .size(vw, vh)
        .clip_rounded(9.0)
        .child(shot(true));
    let old = el()
        .key("frame-before")
        .absolute(from, top)
        .size(if sides { vw } else { x }, vh)
        .clip_corners(if sides {
            [9.0; 4]
        } else {
            [9.0, 0.0, 0.0, 9.0]
        })
        .child(shot(false));
    // Words need room: a small sample keeps the numbers, which the findings above spell out. What
    // an agent marked is said nowhere else.
    let labels = !sides
        && vw
            >= if matches!(c, Capture::Shots(_)) {
                360.0
            } else {
                660.0
            };
    let over = |key: &str| el().key(key.to_owned()).absolute(-ox, -oy).size(pw, ph);
    let new = new
        .child(over("marks").children(callouts(s, c, k * z, labels)))
        .child(edge());
    let mut ghosts = over("ghosts");
    for (i, m) in capture::marks(c).iter().enumerate().filter(|_| sides) {
        let finding = if let Spot::Finding(i) = m.spot {
            Some(i)
        } else {
            None
        };
        if finding.is_none_or(|i| s.focus == i) {
            // The same place before the change, so the eye has somewhere to land.
            let [mx, my, mw, mh] = m.rect.map(|v| v * k * z);
            let key = if finding.is_some() {
                "ghost".to_owned()
            } else {
                format!("ghost-{i}")
            };
            ghosts = ghosts.child(
                el().key(key)
                    .absolute(mx, my)
                    .size(mw, mh)
                    .radius(7.0)
                    .border(1.5, Color::srgb(0x68737d).alpha(0.7))
                    .enter_delay(0.16),
            );
        }
    }
    let old = old.child(ghosts).child(edge());

    let mut e = el()
        .key("compare")
        .w(room)
        .h(top + vh)
        .clip_rounded(9.0)
        .child(new);
    if both {
        e = e.child(old);
    }
    if !zoomed && ph > 640.0 {
        // Where the window goes back to after looking closer.
        e = e.child(
            el().key("here")
                .absolute(0.0, fit.h * s.at[1])
                .size(1.0, 1.0),
        );
    }
    if zoomed {
        e = e.cursor(Cursor::Grab);
    }
    // Up close, the capture is dragged by hand; the wheel moves it too.
    let hold = move |s: &mut App, d: &mut Drag, tx: &mut Tx| {
        if d.phase == Phase::Down {
            s.grab = Some(fit.held(s.at));
        }
        let Some([x, y]) = s.grab else { return };
        tx.instant();
        s.at = fit.held([x - d.dx / pw, y - d.dy / ph]);
        crate::view::aim(s, tx);
        if d.phase == Phase::Up {
            s.grab = None;
        }
    };
    let wheel = zoomed.then(|| {
        let across = if sides { vw * 2.0 + GAP } else { vw };
        el().key("pan")
            .absolute(from, top)
            .size(across, vh)
            .scroll_xy()
            .on_scroll_offset_state(move |s: &mut App, p: ScrollPos, tx: &mut Tx| {
                let to = fit.offset(s.at);
                if (p.offset[0] - to[0]).abs() < 0.5 && (p.offset[1] - to[1]).abs() < 0.5 {
                    tx.live_only();
                } else if matches!(
                    p.source,
                    ScrollSource::Direct | ScrollSource::Momentum | ScrollSource::EdgeReturn
                ) {
                    tx.instant();
                    s.at = fit.middle(p.offset);
                } else {
                    // The frame changed size: what was in its middle stays there.
                    tx.live_only();
                    tx.scroll_to_instant("pan", to[0], to[1]);
                }
            })
            .child(el().size(across + pw - vw, ph))
    });
    if sides {
        let name = |l: &str, at: f32| {
            text(l.to_owned())
                .key(format!("name-{l}"))
                .font(SMALL_MEDIUM)
                .color(t.text_2)
                .absolute(at, 0.0)
                .enter_delay(0.14)
        };
        e = e
            .child(swaps(name("Before", from)))
            .child(swaps(name("After", left)));
    }
    if sides || !both {
        return if zoomed {
            e.on_drag(hold).children(wheel)
        } else {
            e
        };
    }
    // What belongs to the slider waits for the frames to be back over each other.
    let rider = |e: El| swaps(e).enter_delay(0.16);
    let closed = s.split <= 0.001 || s.split >= 0.999;
    let grip = pressable(el())
        .key("grip")
        // On a long page, still where the window starts.
        .absolute(from + x - 15.0, vh.min(640.0) / 2.0 - 15.0)
        .size(30.0, 30.0)
        .radius(15.0)
        .center()
        .fill(Color::WHITE)
        .shadow(2.0, 8.0, Color::BLACK.alpha(0.28))
        // The frame clips its own ring, and this is the part the arrows move. It is on the page, so
        // it keeps the light theme's blue.
        .focus_ring(2.5, 2.0, theme(false).ring)
        .child(icon(
            "M6 4.5 2.5 8 6 11.5M10 4.5 13.5 8 10 11.5",
            15.0,
            Color::srgb(0x23282d),
        ));
    e = e
        .role("slider")
        .label("Compare before and after")
        .orientation(Orientation::Horizontal)
        .range_value((s.split * 100.0).round() as f64, 0.0, 100.0)
        .range_step(5.0)
        .a11y_value(format!("{:.0}% before", s.split * 100.0))
        .focusable(true)
        .on_step(|s: &mut App, by: i32, tx: &mut Tx| {
            tx.instant();
            s.split = (s.split + by as f32 * 0.05).clamp(0.0, 1.0);
        })
        .on_step_limit(|s: &mut App, end: bool, tx: &mut Tx| {
            tx.motion(motion::SNAP);
            s.split = if end { 1.0 } else { 0.0 };
        })
        .on_set_value(|s: &mut App, v: f64, tx: &mut Tx| {
            tx.instant();
            s.split = (v as f32 / 100.0).clamp(0.0, 1.0);
        })
        .cursor(if zoomed {
            Cursor::Grab
        } else {
            Cursor::ResizeEw
        })
        .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| {
            // Up close, only the divider itself moves the divider.
            if zoomed
                && (s.grab.is_some() || d.phase == Phase::Down && (d.x - from - x).abs() > 22.0)
            {
                return hold(s, d, tx);
            }
            let to = ((d.x - from) / vw).clamp(0.0, 1.0);
            if d.phase != Phase::Down {
                // Held: the divider is the pointer.
                tx.instant();
                s.split = to;
            } else if (to - s.split).abs() > 0.03 {
                // Pressed somewhere else: it comes to the pointer.
                tx.animated();
                tx.motion(motion::SNAP);
                s.split = to;
            }
        })
        .child(rider(
            el().key("seam")
                .absolute(from + x - 1.0, 0.0)
                .size(2.0, vh)
                .fill(Color::srgb(0x23282d).alpha(if closed { 0.0 } else { 1.0 })),
        ))
        .child(rider(grip));
    // The names ride along with the divider, so each stays on its own side of it.
    let low = vh.min(640.0) - 34.0;
    if x > 90.0 {
        e = e.child(rider(
            row()
                .key("tag-b")
                .absolute(from, low)
                .w(x - 10.0)
                .justify_end()
                .child(tag("Before")),
        ));
    }
    if vw - x > 80.0 {
        e = e.child(rider(
            tag("After").key("tag-a").absolute(from + x + 10.0, low),
        ));
    }
    // On top, or the wheel would not find it.
    e.children(wheel)
}

pub fn no_capture(t: &Theme, file: &str) -> El {
    missing(
        t,
        "No before and after to look at",
        format!("{file} changes what people see, and no captures came with it."),
    )
}

fn missing(t: &Theme, title: &str, why: String) -> El {
    col()
        .key("no-capture")
        .w_full()
        .h(300.0)
        .center()
        .gap(6.0)
        .radius(9.0)
        .fill(t.raised)
        .border(1.0, t.line)
        .child(text(title.to_owned()).font(MEDIUM).color(t.text))
        .child(text(why).font(BODY).color(t.text_2))
        .child(el().h(10.0))
        .child(
            button(t, "ask-captures", "Ask for captures", None, false)
                .on_press(|s: &mut App, tx: &mut Tx| crate::view::ask_captures(s, tx)),
        )
}

fn number(v: f32) -> String {
    if v >= 999.5 {
        let digits = format!("{v:.0}");
        let mut s = String::new();
        for (i, d) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                s.push(',');
            }
            s.push(d);
        }
        return s;
    }
    // A layout shift of 0.04 is not 0.0: small numbers keep the digits that tell them apart.
    let s = match v {
        _ if v >= 10.0 => format!("{v:.1}"),
        _ if v >= 0.1 => format!("{v:.2}"),
        _ => format!("{v:.4}"),
    };
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn with_unit(v: f32, unit: &str) -> String {
    if unit.is_empty() {
        number(v)
    } else {
        format!("{} {unit}", number(v))
    }
}

/// "9× faster" reads better than "−89%" once the change is large.
fn change(before: f32, after: f32) -> String {
    if before == after {
        return "same".into();
    }
    if before == 0.0 || after == 0.0 {
        return if after < before {
            "to zero".into()
        } else {
            "from zero".into()
        };
    }
    let r = before / after;
    if r >= 2.0 {
        format!(
            "{}× less",
            number(if r >= 10.0 {
                r.round()
            } else {
                (r * 10.0).round() / 10.0
            })
        )
    } else {
        let p = (after - before) / before * 100.0;
        let sign = if p > 0.0 { "+" } else { "−" };
        match p.abs() {
            p if p < 0.1 => format!("{sign}<0.1%"),
            p if p < 1.0 => format!("{sign}{p:.1}%"),
            p => format!("{sign}{p:.0}%"),
        }
    }
}

pub fn performance(s: &App, t: &Theme, p: &'static Perf, w: f32) -> El {
    let head = row()
        .w_full()
        .items_center()
        .gap(16.0)
        .child(text(p.title).font(MEDIUM).color(t.text))
        .child(text(p.source).font(SMALL).color(t.text_3))
        .child(el().grow(1.0));
    col()
        .w(w)
        .gap(14.0)
        .child(head)
        .children((p.xs.len() > 1).then(|| chart(s, t, p, w)))
        .child(memo(
            "perf-metrics",
            (t.dark, std::ptr::from_ref(p) as usize, s.focus, w.to_bits()),
            || metrics(s, t, p, w),
        ))
}

fn chart(s: &App, t: &Theme, p: &'static Perf, w: f32) -> El {
    const PH: f32 = 208.0;
    /// When the lines are about to land, their ends and values show.
    const LATE: f32 = 0.28;
    let (left, right) = (44.0, 116.0);
    let pw = w - left - right;
    let n = p.xs.len();
    let px = move |i: usize| left + pw * i as f32 / (n - 1) as f32;
    let py = move |v: f32| 8.0 + PH * (1.0 - v / p.top);
    let pts = |v: &[f32]| {
        v.iter()
            .enumerate()
            .map(|(i, &v)| [px(i), py(v)])
            .collect::<Vec<_>>()
    };
    let (before, after) = (pts(p.before), pts(p.after));

    let mut grid = Shape::new();
    let mut e = el().key("chart").w(w).h(PH + 36.0);
    // Whichever split gives round numbers.
    let steps = if p.top % 3.0 == 0.0 { 3 } else { 4 };
    for i in 0..=steps {
        let v = p.top * i as f32 / steps as f32;
        grid = grid.line(
            [left, py(v)],
            [left + pw, py(v)],
            1.0,
            LineCap::Butt,
            t.line,
        );
        e = e.child(
            text(number(v))
                .font(SMALL)
                .color(t.text_3)
                .align(Align::End)
                .w(left - 10.0)
                .absolute(0.0, py(v) - 8.0),
        );
    }
    // The gained area, faintly, so the difference reads before any number does.
    let mut area = before.clone();
    area.extend(after.iter().rev());
    let gained = Shape::new().fill(area, t.green.alpha(0.10));
    if let Some(b) = p.budget {
        let mut x = left;
        while x < left + pw {
            grid = grid.line(
                [x, py(b)],
                [(x + 4.0).min(left + pw), py(b)],
                1.0,
                LineCap::Butt,
                t.text_3,
            );
            x += 8.0;
        }
        e = e.child(
            text(format!("Target {}", with_unit(b, p.unit)))
                .font(SMALL)
                .color(t.text_2)
                .absolute(left + 8.0, py(b) - 20.0),
        );
    }
    if let Some(i) = s.hover {
        grid = grid.line(
            [px(i), 8.0],
            [px(i), 8.0 + PH],
            1.0,
            LineCap::Butt,
            t.line_strong,
        );
    }
    let dot = |sh: Shape, [x, y]: [f32; 2], c: Color| {
        sh.rounded_rect([x - 5.0, y - 5.0, 10.0, 10.0], 5.0, t.panel)
            .rounded_rect([x - 3.5, y - 3.5, 7.0, 7.0], 3.5, c)
    };
    let at = s.hover.unwrap_or(n - 1).min(n - 1);
    let dots = dot(dot(Shape::new(), before[at], t.text_3), after[at], t.green);
    // How it was, then how it is, then what that gained. Moving to a PR with the keyboard skips it.
    let layer = |key: &str, sh: Shape| {
        canvas(sh)
            .key(key.to_owned())
            .absolute(0.0, 0.0)
            .size(w, PH + 16.0)
    };
    let line = |key: &str, pts: Vec<[f32; 2]>, width: f32, c: Color, wait: f32| {
        layer(key, Shape::new().stroke(pts, width, c))
            .transition(Transition::draw())
            .transition_motion(Curve::tween(0.32, IN_OUT).delay(wait), Anim::INSTANT)
    };
    let late = |e: El| {
        e.transition(Transition::opacity())
            .transition_motion(Curve::tween(0.2, OUT).delay(LATE), Anim::INSTANT)
    };
    e = e
        .child(layer("grid", grid))
        .child(
            layer("gained", gained)
                .transition(Transition::reveal(Edge::Leading))
                .transition_motion(Curve::tween(0.32, IN_OUT).delay(0.16), Anim::INSTANT),
        )
        .child(line("line-before", before, 1.75, t.text_3, 0.0))
        .child(line("line-after", after, 2.0, t.green, 0.1))
        .child(late(layer("dots", dots)));

    for (i, x) in p.xs.iter().enumerate() {
        let label = if i == n - 1 {
            format!("{x} {}", p.x_label)
        } else {
            x.to_string()
        };
        let c = if s.hover == Some(i) { t.text } else { t.text_3 };
        let l = text(label).font(SMALL).color(c).single_line();
        e = e.child(if i == n - 1 {
            l.absolute(px(i) - 14.0, PH + 18.0)
        } else {
            l.align(Align::Center)
                .w(60.0)
                .absolute(px(i) - 30.0, PH + 18.0)
        });
    }
    // The lines are named at their ends, so there is no legend to match up.
    let end = |label: &str, v: f32, c: Color, y: f32| {
        col()
            .absolute(left + pw + 14.0, y)
            .child(text(label).font(SMALL).color(t.text_2))
            .child(text(with_unit(v, p.unit)).font(NUMBER).color(c))
    };
    let (yb, ya) = (py(p.before[n - 1]) - 9.0, py(p.after[n - 1]) - 26.0);
    e = e
        .child(late(
            end("Before", p.before[at], t.text, yb).key("end-before"),
        ))
        .child(late(
            end("After", p.after[at], t.green, ya.max(yb + 42.0)).key("end-after"),
        ));
    e.child(
        el().key("chart-hit")
            .absolute(left - 20.0, 0.0)
            .size(pw + 40.0, PH + 16.0)
            .on_pointer_move_local(move |s: &mut App, ev, _| {
                let f = (ev.x - 20.0) / pw * (n - 1) as f32;
                s.hover = Some(f.round().clamp(0.0, (n - 1) as f32) as usize);
            })
            .on_hover_change(|s: &mut App, over, _| {
                if !over {
                    s.hover = None;
                }
            })
            .role("slider")
            .label(format!("{}, one point at a time", p.title))
            .range_value(at as f64, 0.0, (n - 1) as f64)
            .range_step(1.0)
            .a11y_value(format!(
                "{} {}: before {}, after {}",
                p.xs[at],
                p.x_label,
                with_unit(p.before[at], p.unit),
                with_unit(p.after[at], p.unit)
            ))
            .focusable(true)
            .on_step(move |s: &mut App, by: i32, _| {
                s.hover =
                    Some((s.hover.unwrap_or(n - 1) as i32 + by).clamp(0, n as i32 - 1) as usize)
            })
            .on_step_limit(move |s: &mut App, end: bool, _| {
                s.hover = Some(if end { n - 1 } else { 0 })
            }),
    )
}

fn metrics(s: &App, t: &Theme, p: &'static Perf, w: f32) -> El {
    let bar_w = (w * 0.26).min(240.0);
    // Every row gets the room the longest number needs.
    let longest = p
        .metrics
        .iter()
        .flat_map(|m| [m.before, m.after].map(|v| with_unit(v, m.unit).chars().count()))
        .max()
        .unwrap_or(0);
    let num_w = (longest as f32 * 7.6).clamp(78.0, 128.0);
    let mut table = col().w_full();
    for (i, m) in p.metrics.iter().enumerate() {
        let max = m.before.max(m.after).max(0.001);
        let flagged = m.finding.is_some();
        let better = if m.up {
            m.after > m.before
        } else {
            m.after < m.before
        } && !flagged;
        let tone = if flagged {
            t.red
        } else if better {
            t.green
        } else {
            t.text_2
        };
        // Two thin bars on one scale: before above, after below.
        let bars = col()
            .w(bar_w)
            .gap(3.0)
            .child(
                el().h(4.0)
                    .radius(2.0)
                    .w((bar_w * m.before / max).max(2.0))
                    .fill(t.text_3.alpha(0.55)),
            )
            .child(
                el().h(4.0)
                    .radius(2.0)
                    .w((bar_w * m.after / max).max(2.0))
                    .fill(if flagged {
                        t.red
                    } else if better {
                        t.green
                    } else {
                        t.text_2
                    }),
            );
        let num = |v: f32, c: Color| {
            text(with_unit(v, m.unit))
                .font(NUMBER)
                .color(c)
                .align(Align::End)
                .w(num_w)
                .truncate()
        };
        let mut name = row().grow(1.0).min_w(0.0).gap(8.0).items_center();
        if let Some(f) = m.finding {
            name = name.child(pin(t, f, s.focus == f));
        }
        name = name.child(text(m.name).font(BODY).color(t.text).truncate());
        let mut r = row()
            .key(format!("metric-{i}"))
            .w_full()
            .h(38.0)
            .gap(12.0)
            .items_center()
            .border_sides([1.0, 0.0, 0.0, 0.0], t.line)
            .child(name)
            .child(bars)
            .child(num(m.before, t.text_2))
            .child(icon(
                "M3 8h10M9.500 4.500 13 8l-3.500 3.500",
                12.0,
                t.text_3,
            ))
            .child(num(m.after, t.text))
            .child(
                text(change(m.before, m.after))
                    .font(SMALL_MEDIUM)
                    .color(tone)
                    .align(Align::End)
                    .w(74.0)
                    .single_line(),
            );
        if let Some(f) = m.finding {
            r = r
                .role("button")
                .label(format!(
                    "{}, {} to {}",
                    m.name,
                    with_unit(m.before, m.unit),
                    with_unit(m.after, m.unit)
                ))
                .focusable(true)
                .on_press(move |s: &mut App, tx: &mut Tx| crate::view::point(s, f, tx));
        }
        table = table.child(r);
    }
    table
}

/// What happens to one webhook when the receiver takes longer than the sender waits.
pub fn behavior(s: &App, t: &Theme, w: f32) -> El {
    let lane = |after: bool| {
        let left = 84.0;
        let pw = w - left - 34.0;
        let x = move |sec: f32| left + pw * sec / 46.0;
        // Narrow, what went wrong takes a line of its own.
        let low = if after && w < 680.0 { 20.0 } else { 0.0 };
        let (ys, yr, h) = (44.0, 104.0, if after { 154.0 + low } else { 146.0 });
        let mut g = Shape::new()
            .line(
                [left, ys],
                [left + pw, ys],
                1.0,
                LineCap::Butt,
                t.line_strong,
            )
            .line(
                [left, yr],
                [left + pw, yr],
                1.0,
                LineCap::Butt,
                t.line_strong,
            );
        let sends: &[f32] = if after { &[0.0, 30.0] } else { &[0.0] };
        let mut e = el()
            .key(if after { "lane-after" } else { "lane-before" })
            .w(w)
            .h(h)
            .radius(9.0)
            .fill(t.raised)
            .border(1.0, t.line);
        for (i, &at) in sends.iter().enumerate() {
            let dup = i == 1;
            let c = if dup { t.red } else { t.text_2 };
            // The request going down, and the receiver working on it for 12 seconds.
            g = g
                .line([x(at), ys], [x(at), yr - 9.0], 1.5, LineCap::Round, c)
                .stroke(
                    vec![
                        [x(at) - 3.5, yr - 13.0],
                        [x(at), yr - 9.0],
                        [x(at) + 3.5, yr - 13.0],
                    ],
                    1.5,
                    c,
                )
                .rounded_rect(
                    [x(at), yr - 7.0, x(12.0) - x(0.0), 14.0],
                    4.0,
                    if dup {
                        t.red.alpha(0.55)
                    } else {
                        t.text_3.alpha(0.55)
                    },
                )
                .rounded_rect([x(at) - 4.0, ys - 4.0, 8.0, 8.0], 4.0, c);
            // The sender giving up at 10 s, before the receiver is done.
            let gx = x(at + 10.0);
            g = g
                .line(
                    [gx - 3.5, ys - 3.5],
                    [gx + 3.5, ys + 3.5],
                    1.5,
                    LineCap::Round,
                    t.text_2,
                )
                .line(
                    [gx - 3.5, ys + 3.5],
                    [gx + 3.5, ys - 3.5],
                    1.5,
                    LineCap::Round,
                    t.text_2,
                );
            e = e
                .child(
                    text(if dup { "Retry" } else { "Send" })
                        .font(SMALL_MEDIUM)
                        .color(if dup { t.red } else { t.text })
                        .absolute(x(at) - 4.0, ys - 27.0),
                )
                .child(
                    text(if dup { "Gives up" } else { "Gives up at 10 s" })
                        .font(SMALL)
                        .color(t.text_2)
                        .absolute(gx - 4.0, ys - 27.0)
                        .single_line(),
                );
            e = e.child(if dup {
                row()
                    .absolute(0.0, yr + 17.0 + low)
                    .w(x(at + 12.0))
                    .justify_end()
                    .gap(8.0)
                    .items_center()
                    .child(pin(t, 0, s.focus == 0))
                    .child(
                        text("Accepted again, so the customer is charged twice")
                            .font(SMALL_MEDIUM)
                            .color(t.red)
                            .single_line(),
                    )
            } else {
                text("Accepted at 12 s")
                    .font(SMALL)
                    .color(t.text_2)
                    .single_line()
                    .absolute(x(at), yr + 14.0)
            });
        }
        for (y, l) in [(ys, "Harbor"), (yr, "Receiver")] {
            e = e.child(text(l).font(SMALL).color(t.text_2).absolute(16.0, y - 8.0));
        }
        e.child(canvas(g).absolute(0.0, 0.0).size(w, h))
    };
    let title = |l: &str, d: &str| {
        row()
            .gap(10.0)
            .child(text(l).font(SMALL_MEDIUM).color(t.text))
            .child(text(d).font(SMALL).color(t.text_3))
    };
    col()
        .w(w)
        .gap(8.0)
        .child(title(
            "Before",
            "the receiver needs 12 s, and nothing is retried",
        ))
        .child(lane(false))
        .child(el().h(4.0))
        .child(title("After", "same receiver, retried after 30 s"))
        .child(lane(true))
}

#[cfg(test)]
mod tests {
    use super::{change, number, overlap, place};

    #[test]
    fn numbers_keep_what_tells_them_apart() {
        for (v, says) in [
            (0.04, "0.04"),
            (0.25, "0.25"),
            (0.0, "0"),
            (5.0, "5"),
            (840.0, "840"),
            (12.34, "12.3"),
            (999.96, "1,000"),
            (1284.0, "1,284"),
            (8_589_934_592.0, "8,589,934,592"),
        ] {
            assert_eq!(number(v), says);
        }
    }

    #[test]
    fn a_change_is_told_as_it_is() {
        for (a, b, says) in [
            (0.0, 0.0, "same"),
            (5.0, 5.0, "same"),
            (5.0, 0.0, "to zero"),
            (0.0, 5.0, "from zero"),
            (900.0, 300.0, "3× less"),
            (1000.0, 996.0, "−0.4%"),
            (100.0, 150.0, "+50%"),
        ] {
            assert_eq!(change(a, b), says);
        }
    }

    #[test]
    fn labels_never_cover_each_other_or_leave_the_capture() {
        let size = [800.0, 400.0];
        // Packed, at the edges, one inside another, and one as large as the capture.
        let marks = [
            [10.0, 10.0, 90.0, 24.0],
            [10.0, 40.0, 90.0, 24.0],
            [104.0, 10.0, 90.0, 24.0],
            [700.0, 370.0, 96.0, 28.0],
            [600.0, 370.0, 96.0, 28.0],
            [300.0, 100.0, 300.0, 200.0],
            [320.0, 180.0, 60.0, 30.0],
            [0.0, 0.0, 800.0, 400.0],
        ];
        for words in [true, false] {
            let places: Vec<_> = place(&marks, &[Some(200.0); 8], size, words)
                .into_iter()
                .flatten()
                .collect();
            assert_eq!(places.len(), marks.len());
            for (i, a) in places.iter().enumerate() {
                let [x, y, w, h] = a.rect;
                assert!(
                    x >= 0.0 && y >= 0.0 && x + w <= size[0] && y + h <= size[1],
                    "{i}: {a:?}"
                );
                assert!(words || !a.whole);
                for (j, b) in places.iter().enumerate().skip(i + 1) {
                    assert!(!overlap(a.rect, b.rect), "{i} and {j}: {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_label_alone_keeps_its_words() {
        let alone = |m| place(&[m], &[Some(200.0)], [800.0, 400.0], true)[0].unwrap();
        for m in [
            [10.0, 10.0, 90.0, 24.0],
            [700.0, 370.0, 96.0, 28.0],
            [300.0, 100.0, 60.0, 60.0],
            [0.0, 0.0, 800.0, 400.0],
        ] {
            assert!(alone(m).whole, "{m:?}");
        }
        assert_eq!(place(&[[1.0; 4]], &[None], [800.0, 400.0], true), [None]);
    }
}
