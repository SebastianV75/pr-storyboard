//! The evidence panels: captures, measurements and behavior, each before and after, with the
//! findings pointed at where they happen.

use crate::App;
use crate::capture;
use crate::data::{Capture, Mark, Perf, Spot};
use crate::theme::*;
use crate::ui::*;
use rune::tok::motion;
use rune::{Align, Anim, AnimExt, Color, Cursor, Curve, Drag, Edge, El, LineCap, Orientation, Phase, Shape, Transition, Tx, canvas, col, el, memo, row, text};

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
        .child(text((n + 1).to_string()).font(SMALL_MEDIUM.lh(18.0)).color(ink))
        .a11y_hidden()
}

/// How far the outline steps out when its finding is pointed at.
const LOCK: f32 = 3.0;

/// Outlines the marked part and says what about it, beside it. The finding pointed at is solid
/// red; the others keep to a thin outline. Without `labels` only the number stays, on the
/// outline's corner, so a small capture isn't covered.
fn callout(s: &App, c: Capture, at: usize, m: &Mark, k: f32, labels: bool) -> Vec<El> {
    let (cw, ch) = capture::size(c);
    let (cw, ch) = (cw * k, ch * k);
    let [mut x, mut y, mut w, mut h] = m.rect.map(|v| v * k);
    if m.spot == Spot::Changed {
        // Room for the outline, so it doesn't touch what it points at.
        const AIR: f32 = 4.0;
        let (right, bottom) = ((x + w + AIR).min(cw), (y + h + AIR).min(ch));
        (x, y) = ((x - AIR).max(0.0), (y - AIR).max(0.0));
        (w, h) = (right - x, bottom - y);
    }
    let finding = if let Spot::Finding(i) = m.spot { Some(i) } else { None };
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
        .border(if on { 2.0 } else { 1.25 }, if on { c } else { c.alpha(0.75) })
        .fill(c.alpha(if out > 0.0 { 0.08 } else { 0.0 }))
        .transition(Transition::scale(1.05).combined(Transition::opacity()))
        .transition_motion(Curve::tween(0.24, OUT), Anim::INSTANT)
        .enter_delay(wait);
    // Found by comparing: the outline already says everything there is to say.
    if m.spot == Spot::Changed && m.label == "Changed" {
        return vec![outline];
    }
    let badge = el().key("badge").a11y_hidden().size(18.0, 18.0).radius(9.0).center().fill(if on { Color::WHITE } else { c }).child(match m.spot {
        Spot::Finding(i) => text((i + 1).to_string()).font(SMALL_MEDIUM.lh(18.0)).color(if on { c } else { Color::WHITE }),
        Spot::Fine => icon(CHECK, 16.0, c),
        Spot::Changed => el().size(6.0, 6.0).radius(3.0).fill(c),
    });
    let mut chip = row()
        .key(format!("chip-{id}"))
        .label(m.label)
        .h(26.0)
        .px(4.0)
        .gap(7.0)
        .items_center()
        .radius(13.0)
        .fill(if on { c } else { Color::WHITE })
        .border(1.0, if on { c } else { c.alpha(0.45) })
        .shadow(2.0, 8.0, Color::BLACK.alpha(0.14))
        .child(badge);
    if let Some(i) = finding {
        chip = pressable(chip).role("button").focusable(true).on_press(move |s: &mut App, tx: &mut Tx| crate::view::point(s, i, tx));
    }
    if !labels {
        chip = chip.help(m.label);
    } else {
        chip = chip.pr(10.0).child(text(m.label).font(SMALL_MEDIUM).color(if on { Color::WHITE } else { c }).single_line());
    }
    // The label sits under a mark near the top and above one near the bottom.
    let near_top = y < 40.0;
    let slot = row().key(format!("slot-{id}")).transition_motion(Curve::tween(0.18, OUT), Anim::INSTANT).enter_delay(wait + 0.08);
    let slot = if !labels {
        let y = if near_top { y + h - 10.0 } else { y - 16.0 };
        slot.absolute(0.0, y).w((x + w + 8.0).min(cw - 4.0)).justify_end()
    } else {
        let y = if !near_top {
            y - 34.0
        } else if y + h + 34.0 <= ch {
            y + h + 8.0
        } else {
            y + 7.0
        };
        // Hold the chip inside the capture: marks in the right half hang from their right edge.
        if x > cw / 2.0 { slot.absolute(0.0, y).w(x + w).justify_end() } else { slot.absolute(x, y) }
    };
    vec![outline, slot.child(chip)]
}

fn picture(s: &App, c: Capture, after: bool, k: f32) -> El {
    let tag = match c {
        // Real captures hold `Pixels` handles; never retain them in memo across PR switches.
        Capture::Shots(_) => return capture::draw(&s.shots, c, after, k),
        Capture::Invoices => 1u8,
        Capture::DatePicker => 2,
        Capture::Charts => 3,
    };
    memo(if after { "shot-after" } else { "shot-before" }, (tag, after, k.to_bits()), || capture::draw(&s.shots, c, after, k))
}

fn tag(label: &str) -> El {
    row().a11y_hidden().h(24.0).px(9.0).items_center().radius(6.0).fill(Color::srgb(0x101214).alpha(0.82)).child(
        text(label).font(SMALL_MEDIUM).color(Color::WHITE),
    )
}

/// What the outlines on the capture point at, in words.
fn marked(c: Capture) -> String {
    let (mut said, mut changed) = (Vec::new(), 0);
    for m in capture::marks(c) {
        match m.spot {
            Spot::Finding(i) => said.push(format!("Finding {}: {}.", i + 1, m.label)),
            Spot::Changed if m.label == "Changed" => changed += 1,
            Spot::Fine | Spot::Changed => said.push(format!("{}.", m.label)),
        }
    }
    match changed {
        0 => {}
        1 => said.push("1 part changed.".into()),
        n => said.push(format!("{n} parts changed.")),
    }
    said.join(" ")
}

/// The two captures, one over the other with a divider or next to each other. Both are always the
/// same two frames, so changing mode moves them instead of replacing them.
pub fn interface(s: &App, t: &Theme, c: Capture, w: f32) -> El {
    let figure = || col().key("interface").role("figure").label(if capture::has_before(c) { "Captures before and after" } else { "Capture" });
    let caption = match c {
        Capture::Shots(p) if p.before.is_none() => "This page did not exist before.",
        Capture::Shots(p) if p.marks.is_empty() => "Before and after look the same. The captures may not show the change.",
        _ => return figure().description(marked(c)).w(w).child(compare(s, t, c, w)),
    };
    figure().description(marked(c)).w(w).items_center().gap(10.0).child(compare(s, t, c, w)).child(text(caption).font(BODY).color(t.text_2))
}

fn compare(s: &App, t: &Theme, c: Capture, room: f32) -> El {
    /// Tall captures are held to this, so the whole page is in view at once.
    const TALLEST: f32 = 640.0;
    const GAP: f32 = 14.0;
    const NAMES: f32 = 24.0;
    let (cw, ch) = capture::size(c);
    let both = capture::has_before(c);
    let sides = s.side_by_side && both;
    // Images are never blown up past their own pixels.
    let most = if matches!(c, Capture::Shots(_)) { (TALLEST / ch).min(1.0) } else { f32::MAX };
    let k = (room / cw).min(most);
    let (w, h) = (cw * k, ch * k);
    let x = (s.split * w).clamp(0.0, w);
    // Side by side both shrink to `z` of their size, or keep it if there is room.
    let z = if sides { ((room - GAP) / 2.0 / cw).min(most) / k } else { 1.0 };
    let (fw, fh, top) = (w * z, h * z, if sides { NAMES } else { 0.0 });
    let from = (room - if sides { fw * 2.0 + GAP } else { fw }) / 2.0;
    let left = if sides { from + fw + GAP } else { from };

    // Drawn once at full size and scaled, so the picture grows and shrinks as one.
    let shot = |after: bool| el().key("shot").absolute(0.0, 0.0).size(w, h).origin(0.0, 0.0).scale(z).a11y_hidden().child(picture(s, c, after, k));
    let edge = || el().key("edge").absolute(0.0, 0.0).size(fw, fh).radius(9.0).border(1.0, t.line_strong);
    let mut new = el().key("frame-after").absolute(left, top).size(fw, fh).clip_rounded(9.0).child(shot(true));
    let mut old = el()
        .key("frame-before")
        .absolute(from, top)
        .size(if sides { fw } else { x }, fh)
        .clip_corners(if sides { [9.0; 4] } else { [9.0, 0.0, 0.0, 9.0] })
        .child(shot(false));
    // Words need room: a small sample keeps the numbers, which the findings above spell out. What
    // an agent marked is said nowhere else.
    let labels = !sides && fw >= if matches!(c, Capture::Shots(_)) { 360.0 } else { 660.0 };
    for (i, m) in capture::marks(c).iter().enumerate() {
        new = new.children(callout(s, c, i, m, k * z, labels));
        let finding = if let Spot::Finding(i) = m.spot { Some(i) } else { None };
        if sides && finding.is_none_or(|i| s.focus == i) {
            // The same place before the change, so the eye has somewhere to land.
            let [mx, my, mw, mh] = m.rect.map(|v| v * k * z);
            let key = if finding.is_some() { "ghost".to_owned() } else { format!("ghost-{i}") };
            old = old.child(el().key(key).absolute(mx, my).size(mw, mh).radius(7.0).border(1.5, Color::srgb(0x68737d).alpha(0.7)).enter_delay(0.16));
        }
    }
    (new, old) = (new.child(edge()), old.child(edge()));

    let mut e = el().key("compare").w(room).h(top + fh).clip_rounded(9.0).child(new);
    if !both {
        return e;
    }
    e = e.child(old);
    if sides {
        let name = |l: &str, at: f32| text(l.to_owned()).key(format!("name-{l}")).font(SMALL_MEDIUM).color(t.text_2).absolute(at, 0.0).enter_delay(0.14);
        return e.child(swaps(name("Before", from))).child(swaps(name("After", left)));
    }
    // What belongs to the slider waits for the frames to be back over each other.
    let rider = |e: El| swaps(e).enter_delay(0.16);
    let closed = s.split <= 0.001 || s.split >= 0.999;
    let grip = pressable(el())
        .key("grip")
        .absolute(from + x - 15.0, h / 2.0 - 15.0)
        .size(30.0, 30.0)
        .radius(15.0)
        .center()
        .fill(Color::WHITE)
        .shadow(2.0, 8.0, Color::BLACK.alpha(0.28))
        // The frame clips its own ring, and this is the part the arrows move. It is on the page, so
        // it keeps the light theme's blue.
        .focus_ring(2.5, 2.0, theme(false).ring)
        .child(icon("M6 4.5 2.5 8 6 11.5M10 4.5 13.5 8 10 11.5", 15.0, Color::srgb(0x23282d)));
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
        .cursor(Cursor::ResizeEw)
        .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| {
            let to = ((d.x - from) / w).clamp(0.0, 1.0);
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
        .child(rider(el().key("seam").absolute(from + x - 1.0, 0.0).size(2.0, h).fill(Color::srgb(0x23282d).alpha(if closed { 0.0 } else { 1.0 }))))
        .child(rider(grip));
    // The names ride along with the divider, so each stays on its own side of it.
    if x > 90.0 {
        e = e.child(rider(row().key("tag-b").absolute(from, h - 34.0).w(x - 10.0).justify_end().child(tag("Before"))));
    }
    if w - x > 80.0 {
        e = e.child(rider(tag("After").key("tag-a").absolute(from + x + 10.0, h - 34.0)));
    }
    e
}

pub fn no_capture(t: &Theme, file: &str) -> El {
    col()
        .key("no-capture")
        .w_full()
        .h(300.0)
        .center()
        .gap(6.0)
        .radius(9.0)
        .fill(t.raised)
        .border(1.0, t.line)
        .child(text("No before and after to look at").font(MEDIUM).color(t.text))
        .child(text(format!("{file} changes what people see, and no captures came with it.")).font(BODY).color(t.text_2))
        .child(el().h(10.0))
        .child(button(t, "ask-captures", "Ask for captures", None, false).on_press(|s: &mut App, tx: &mut Tx| crate::view::compose(s, tx)))
}

fn number(v: f32) -> String {
    if v >= 1000.0 {
        let n = v.round() as u32;
        if n >= 1_000_000 { format!("{},{:03},{:03}", n / 1_000_000, n / 1000 % 1000, n % 1000) } else { format!("{},{:03}", n / 1000, n % 1000) }
    } else if v.fract().abs() > 0.01 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    }
}

fn with_unit(v: f32, unit: &str) -> String {
    if unit.is_empty() { number(v) } else { format!("{} {unit}", number(v)) }
}

/// "9× faster" reads better than "−89%" once the change is large.
fn change(before: f32, after: f32) -> String {
    if before == 0.0 || after == 0.0 {
        return if after < before { "to zero".into() } else { "from zero".into() };
    }
    let r = before / after;
    if r >= 2.0 {
        format!("{}× less", number(if r >= 10.0 { r.round() } else { (r * 10.0).round() / 10.0 }))
    } else {
        let p = (after - before) / before * 100.0;
        format!("{}{:.0}%", if p > 0.0 { "+" } else { "−" }, p.abs())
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
        .child(memo("perf-metrics", (t.dark, std::ptr::from_ref(p) as usize, s.focus, w.to_bits()), || metrics(s, t, p, w)))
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
    let pts = |v: &[f32]| v.iter().enumerate().map(|(i, &v)| [px(i), py(v)]).collect::<Vec<_>>();
    let (before, after) = (pts(p.before), pts(p.after));

    let mut grid = Shape::new();
    // The points can be read one at a time below. This is the shape of it.
    let went = |v: &[f32]| format!("{} to {}", number(v[0]), with_unit(v[n - 1], p.unit));
    let mut about = format!("Over {} to {} {}. Before: {}. After: {}.", p.xs[0], p.xs[n - 1], p.x_label, went(p.before), went(p.after));
    if let Some(b) = p.budget {
        about += &format!(" Target: {}.", with_unit(b, p.unit));
    }
    let mut e = el().key("chart").role("figure").label(p.title).description(about).w(w).h(PH + 36.0);
    // Whichever split gives round numbers.
    let steps = if p.top % 3.0 == 0.0 { 3 } else { 4 };
    for i in 0..=steps {
        let v = p.top * i as f32 / steps as f32;
        grid = grid.line([left, py(v)], [left + pw, py(v)], 1.0, LineCap::Butt, t.line);
        e = e.child(text(number(v)).font(SMALL).color(t.text_3).align(Align::End).w(left - 10.0).absolute(0.0, py(v) - 8.0).a11y_hidden());
    }
    // The gained area, faintly, so the difference reads before any number does.
    let mut area = before.clone();
    area.extend(after.iter().rev());
    let gained = Shape::new().fill(area, t.green.alpha(0.10));
    if let Some(b) = p.budget {
        let mut x = left;
        while x < left + pw {
            grid = grid.line([x, py(b)], [(x + 4.0).min(left + pw), py(b)], 1.0, LineCap::Butt, t.text_3);
            x += 8.0;
        }
        e = e.child(text(format!("Target {}", with_unit(b, p.unit))).font(SMALL).color(t.text_2).absolute(left + 8.0, py(b) - 20.0).a11y_hidden());
    }
    if let Some(i) = s.hover {
        grid = grid.line([px(i), 8.0], [px(i), 8.0 + PH], 1.0, LineCap::Butt, t.line_strong);
    }
    let dot = |sh: Shape, [x, y]: [f32; 2], c: Color| {
        sh.rounded_rect([x - 5.0, y - 5.0, 10.0, 10.0], 5.0, t.panel).rounded_rect([x - 3.5, y - 3.5, 7.0, 7.0], 3.5, c)
    };
    let at = s.hover.unwrap_or(n - 1).min(n - 1);
    let dots = dot(dot(Shape::new(), before[at], t.text_3), after[at], t.green);
    // How it was, then how it is, then what that gained. Moving to a PR with the keyboard skips it.
    let layer = |key: &str, sh: Shape| canvas(sh).key(key.to_owned()).a11y_hidden().absolute(0.0, 0.0).size(w, PH + 16.0);
    let line = |key: &str, pts: Vec<[f32; 2]>, width: f32, c: Color, wait: f32| {
        layer(key, Shape::new().stroke(pts, width, c))
            .transition(Transition::draw())
            .transition_motion(Curve::tween(0.32, IN_OUT).delay(wait), Anim::INSTANT)
    };
    let late = |e: El| e.transition(Transition::opacity()).transition_motion(Curve::tween(0.2, OUT).delay(LATE), Anim::INSTANT);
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
        let label = if i == n - 1 { format!("{x} {}", p.x_label) } else { x.to_string() };
        let c = if s.hover == Some(i) { t.text } else { t.text_3 };
        let l = text(label).font(SMALL).color(c).single_line().a11y_hidden();
        e = e.child(if i == n - 1 { l.absolute(px(i) - 14.0, PH + 18.0) } else { l.align(Align::Center).w(60.0).absolute(px(i) - 30.0, PH + 18.0) });
    }
    // The lines are named at their ends, so there is no legend to match up.
    let end = |label: &str, v: f32, c: Color, y: f32| {
        col()
            .a11y_hidden()
            .absolute(left + pw + 14.0, y)
            .child(text(label).font(SMALL).color(t.text_2))
            .child(text(with_unit(v, p.unit)).font(NUMBER).color(c))
    };
    let (yb, ya) = (py(p.before[n - 1]) - 9.0, py(p.after[n - 1]) - 26.0);
    e = e.child(late(end("Before", p.before[at], t.text, yb).key("end-before"))).child(late(end("After", p.after[at], t.green, ya.max(yb + 42.0)).key("end-after")));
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
            .a11y_value(format!("{} {}: before {}, after {}", p.xs[at], p.x_label, with_unit(p.before[at], p.unit), with_unit(p.after[at], p.unit)))
            .focusable(true)
            .on_step(move |s: &mut App, by: i32, _| s.hover = Some((s.hover.unwrap_or(n - 1) as i32 + by).clamp(0, n as i32 - 1) as usize))
            .on_step_limit(move |s: &mut App, end: bool, _| s.hover = Some(if end { n - 1 } else { 0 })),
    )
}

fn metrics(s: &App, t: &Theme, p: &'static Perf, w: f32) -> El {
    let bar_w = (w * 0.26).min(240.0);
    let mut table = col().w_full();
    for (i, m) in p.metrics.iter().enumerate() {
        let max = m.before.max(m.after).max(0.001);
        let flagged = m.finding.is_some();
        let better = if m.up { m.after > m.before } else { m.after < m.before } && !flagged;
        let tone = if flagged { t.red } else if better { t.green } else { t.text_2 };
        // Two thin bars on one scale: before above, after below.
        let bars = col()
            .w(bar_w)
            .gap(3.0)
            .child(el().h(4.0).radius(2.0).w((bar_w * m.before / max).max(2.0)).fill(t.text_3.alpha(0.55)))
            .child(el().h(4.0).radius(2.0).w((bar_w * m.after / max).max(2.0)).fill(if flagged { t.red } else if better { t.green } else { t.text_2 }));
        let num = |v: f32, c: Color| text(with_unit(v, m.unit)).font(NUMBER).color(c).align(Align::End).w(78.0).single_line();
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
            .child(icon("M3 8h10M9.500 4.500 13 8l-3.500 3.500", 12.0, t.text_3))
            .child(num(m.after, t.text))
            .child(text(change(m.before, m.after)).font(SMALL_MEDIUM).color(tone).align(Align::End).w(74.0).single_line());
        if let Some(f) = m.finding {
            r = r.role("button").label(format!("{}, {} to {}, {}", m.name, with_unit(m.before, m.unit), with_unit(m.after, m.unit), change(m.before, m.after))).description(format!("Finding {}", f + 1)).focusable(true).on_press(move |s: &mut App, tx: &mut Tx| crate::view::point(s, f, tx));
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
            .line([left, ys], [left + pw, ys], 1.0, LineCap::Butt, t.line_strong)
            .line([left, yr], [left + pw, yr], 1.0, LineCap::Butt, t.line_strong);
        let sends: &[f32] = if after { &[0.0, 30.0] } else { &[0.0] };
        let mut e = el()
            .key(if after { "lane-after" } else { "lane-before" })
            .role("figure")
            .label(if after { "After: retried after 30 s" } else { "Before: no retry" })
            .description(if after {
                "Harbor sends the webhook and gives up at 10 s. The receiver accepts it at 12 s. Harbor sends it again at 30 s and the receiver accepts it again, so the customer is charged twice. This is finding 1."
            } else {
                "Harbor sends the webhook and gives up at 10 s. The receiver accepts it at 12 s. Nothing is sent again."
            })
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
                .stroke(vec![[x(at) - 3.5, yr - 13.0], [x(at), yr - 9.0], [x(at) + 3.5, yr - 13.0]], 1.5, c)
                .rounded_rect([x(at), yr - 7.0, x(12.0) - x(0.0), 14.0], 4.0, if dup { t.red.alpha(0.55) } else { t.text_3.alpha(0.55) })
                .rounded_rect([x(at) - 4.0, ys - 4.0, 8.0, 8.0], 4.0, c);
            // The sender giving up at 10 s, before the receiver is done.
            let gx = x(at + 10.0);
            g = g
                .line([gx - 3.5, ys - 3.5], [gx + 3.5, ys + 3.5], 1.5, LineCap::Round, t.text_2)
                .line([gx - 3.5, ys + 3.5], [gx + 3.5, ys - 3.5], 1.5, LineCap::Round, t.text_2);
            e = e
                .child(text(if dup { "Retry" } else { "Send" }).a11y_hidden().font(SMALL_MEDIUM).color(if dup { t.red } else { t.text }).absolute(x(at) - 4.0, ys - 27.0))
                .child(text(if dup { "Gives up" } else { "Gives up at 10 s" }).a11y_hidden().font(SMALL).color(t.text_2).absolute(gx - 4.0, ys - 27.0).single_line());
            e = e.child(if dup {
                row()
                    .a11y_hidden()
                    .absolute(0.0, yr + 17.0 + low)
                    .w(x(at + 12.0))
                    .justify_end()
                    .gap(8.0)
                    .items_center()
                    .child(pin(t, 0, s.focus == 0))
                    .child(text("Accepted again, so the customer is charged twice").font(SMALL_MEDIUM).color(t.red).single_line())
            } else {
                text("Accepted at 12 s").a11y_hidden().font(SMALL).color(t.text_2).single_line().absolute(x(at), yr + 14.0)
            });
        }
        for (y, l) in [(ys, "Harbor"), (yr, "Receiver")] {
            e = e.child(text(l).a11y_hidden().font(SMALL).color(t.text_2).absolute(16.0, y - 8.0));
        }
        // Placed by time, the words only make sense seen. The description tells it in order.
        e.child(canvas(g).absolute(0.0, 0.0).size(w, h).a11y_hidden())
    };
    let title = |l: &str, d: &str| {
        row().gap(10.0).child(text(l).font(SMALL_MEDIUM).color(t.text)).child(text(d).font(SMALL).color(t.text_3))
    };
    col()
        .w(w)
        .gap(8.0)
        .child(title("Before", "the receiver needs 12 s, and nothing is retried"))
        .child(lane(false))
        .child(el().h(4.0))
        .child(title("After", "same receiver, retried after 30 s"))
        .child(lane(true))
}
