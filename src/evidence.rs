//! The evidence panels: captures, measurements and behavior, each before and after, with the
//! findings pointed at where they happen.

use crate::App;
use crate::capture;
use crate::data::{Capture, Mark, Perf, Spot};
use crate::theme::*;
use crate::ui::*;
use rune::tok::motion;
use rune::{Align, Color, Cursor, Drag, El, LineCap, Phase, Shape, Tx, canvas, col, el, memo, row, text};

/// A numbered pin: the same number names the finding in the list.
pub fn pin(t: &Theme, n: usize, on: bool) -> El {
    el().size(18.0, 18.0).radius(9.0).center().fill(if on { t.red } else { t.red.mix(t.panel, 0.25) }).child(
        text((n + 1).to_string())
            .font(SMALL_MEDIUM.lh(18.0))
            .color(if t.dark { Color::srgb(0x240806) } else { Color::WHITE }),
    )
}

/// Outlines the marked part and says what about it, beside it. Without `labels` only the number
/// stays, on the outline's corner, so a small capture isn't covered.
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
    let mut out = vec![
        el().key(format!("mark-{id}"))
            .absolute(x, y)
            .size(w, h)
            .radius(7.0)
            .border(if on { 2.0 } else { 1.5 }, c)
            .fill(c.alpha(if on && finding.is_some() { 0.10 } else { 0.0 }))
            .motion(motion::SNAPPY),
    ];
    // Found by comparing: the outline already says everything there is to say.
    if m.spot == Spot::Changed && m.label == "Changed" {
        return out;
    }
    let badge = el().size(18.0, 18.0).radius(9.0).center().fill(Color::WHITE).child(match m.spot {
        Spot::Finding(i) => text((i + 1).to_string()).font(SMALL_MEDIUM.lh(18.0)).color(c),
        Spot::Fine => icon(CHECK, 16.0, c),
        Spot::Changed => el().size(6.0, 6.0).radius(3.0).fill(c),
    });
    let mut chip = row()
        .key(format!("chip-{id}"))
        .label(m.label)
        .gap(7.0)
        .items_center()
        .radius(13.0)
        .fill(c)
        .shadow(3.0, 10.0, Color::BLACK.alpha(0.18))
        .child(badge);
    if let Some(i) = finding {
        chip = chip.role("button").on_press(move |s: &mut App| s.focus = i);
    }
    // The label sits under a mark near the top and above one near the bottom.
    let near_top = y < 40.0;
    if !labels {
        out.push(chip.px(2.0).py(2.0).absolute((x + w - 8.0).min(cw - 24.0), if near_top { y + h - 6.0 } else { y - 16.0 }));
        return out;
    }
    let chip = chip.h(26.0).pl(4.0).pr(10.0).child(text(m.label).font(SMALL_MEDIUM).color(Color::WHITE).single_line());
    let ly = if !near_top {
        y - 33.0
    } else if y + h + 33.0 <= ch {
        y + h + 7.0
    } else {
        y + 7.0
    };
    // Hold the chip inside the capture: marks in the right half hang from their right edge.
    out.push(if x > cw / 2.0 {
        row().absolute(0.0, ly).w(x + w).justify_end().child(chip)
    } else {
        row().absolute(x, ly).child(chip)
    });
    out
}

fn shot(s: &App, c: Capture, after: bool, k: f32, labels: bool) -> El {
    let base = match c {
        // Real captures hold `Pixels` handles; never retain them in memo across PR switches.
        Capture::Shots(_) => capture::draw(&s.shots, c, after, k),
        _ => {
            let tag = match c {
                Capture::Invoices => 1u8,
                Capture::DatePicker => 2,
                Capture::Charts => 3,
                Capture::Shots(_) => 0,
            };
            let id = if after { "shot-after" } else { "shot-before" };
            memo(id, (tag, after, k.to_bits()), || capture::draw(&s.shots, c, after, k))
        }
    };
    if !after {
        return base;
    }
    let (cw, ch) = capture::size(c);
    let mut e = el().size(cw * k, ch * k).child(base);
    for (i, m) in capture::marks(c).iter().enumerate() {
        e = e.children(callout(s, c, i, m, k, labels));
    }
    e
}

fn tag(label: &str) -> El {
    row().h(24.0).px(9.0).items_center().radius(6.0).fill(Color::srgb(0x101214).alpha(0.82)).child(
        text(label).font(SMALL_MEDIUM).color(Color::WHITE),
    )
}

pub fn interface(s: &App, t: &Theme, c: Capture, w: f32) -> El {
    let caption = match c {
        Capture::Shots(p) if p.before.is_none() => "This page did not exist before.",
        Capture::Shots(p) if p.marks.is_empty() => "Before and after look the same. The captures may not show the change.",
        _ => return compare(s, t, c, w),
    };
    col().w(w).items_center().gap(10.0).child(compare(s, t, c, w)).child(text(caption).font(BODY).color(t.text_2))
}

fn compare(s: &App, t: &Theme, c: Capture, room: f32) -> El {
    /// Tall captures are held to this, so the whole page is in view at once.
    const TALLEST: f32 = 640.0;
    let (cw, ch) = capture::size(c);
    // Images are never blown up past their own pixels.
    let most = if matches!(c, Capture::Shots(_)) { (TALLEST / ch).min(1.0) } else { f32::MAX };
    let frame = |w: f32, h: f32, r: f32| el().absolute(0.0, 0.0).size(w, h).radius(r).border(1.0, t.line_strong);
    if !capture::has_before(c) {
        let k = (room / cw).min(most);
        let (w, h) = (cw * k, ch * k);
        return el().key("compare").size(w, h).clip_rounded(9.0).child(shot(s, c, true, k, true)).child(frame(w, h, 9.0));
    }
    if s.side_by_side {
        let gap = 14.0;
        let k = (((room - gap) / 2.0) / cw).min(most);
        let one = |after: bool| {
            col()
                .gap(8.0)
                .child(text(if after { "After" } else { "Before" }).font(SMALL_MEDIUM).color(t.text_2))
                .child(
                    el().size(cw * k, ch * k)
                        .clip_rounded(8.0)
                        .child(shot(s, c, after, k, false))
                        .child(frame(cw * k, ch * k, 8.0)),
                )
        };
        return row().key("sides").w(room).justify_center().gap(gap).child(one(false)).child(one(true));
    }
    let k = (room / cw).min(most);
    let (w, h) = (cw * k, ch * k);
    let x = (s.split * w).clamp(0.0, w);
    let edge = s.split <= 0.001 || s.split >= 0.999;
    let old = el()
        .key("before-clip")
        .absolute(0.0, 0.0)
        .size(x, h)
        .clip_soft(0.0)
        .child(shot(s, c, false, k, false).absolute(0.0, 0.0));
    let grip = el()
        .key("grip")
        .absolute(x - 15.0, h / 2.0 - 15.0)
        .size(30.0, 30.0)
        .radius(15.0)
        .center()
        .fill(Color::WHITE)
        .shadow(2.0, 8.0, Color::BLACK.alpha(0.28))
        .child(icon("M6 4.5 2.5 8 6 11.5M10 4.5 13.5 8 10 11.5", 15.0, Color::srgb(0x23282d)));
    let mut e = el()
        .key("compare")
        .role("slider")
        .label("Compare before and after")
        .size(w, h)
        .clip_rounded(9.0)
        .cursor(Cursor::ResizeEw)
        .on_drag(|s: &mut App, d: &mut Drag, tx: &mut Tx| {
            tx.instant();
            if d.phase != Phase::Down || (d.x / d.w - s.split).abs() > 0.03 {
                s.split = (d.x / d.w).clamp(0.0, 1.0);
            }
        })
        .child(shot(s, c, true, k, true).absolute(0.0, 0.0))
        .child(old)
        .child(el().key("seam").absolute(x - 1.0, 0.0).size(2.0, h).fill(Color::srgb(0x23282d).alpha(if edge { 0.0 } else { 1.0 })))
        .child(grip);
    // The names ride along with the divider, so each stays on its own side of it.
    if x > 90.0 {
        e = e.child(row().key("tag-b").absolute(0.0, h - 34.0).w(x - 10.0).justify_end().child(tag("Before")));
    }
    if w - x > 80.0 {
        e = e.child(tag("After").key("tag-a").absolute(x + 10.0, h - 34.0));
    }
    e.child(frame(w, h, 9.0))
}

pub fn no_capture(t: &Theme, file: &str) -> El {
    col()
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
        .child(button(t, "ask-captures", "Ask for captures", None, false).on_press(|s: &mut App, tx: &mut Tx| s.compose(tx)))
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
    let (left, right) = (44.0, 116.0);
    let pw = w - left - right;
    let n = p.xs.len();
    let px = move |i: usize| left + pw * i as f32 / (n - 1) as f32;
    let py = move |v: f32| 8.0 + PH * (1.0 - v / p.top);
    let pts = |v: &[f32]| v.iter().enumerate().map(|(i, &v)| [px(i), py(v)]).collect::<Vec<_>>();
    let (before, after) = (pts(p.before), pts(p.after));

    let mut grid = Shape::new();
    let mut e = el().key("chart").w(w).h(PH + 36.0);
    // Whichever split gives round numbers.
    let steps = if p.top % 3.0 == 0.0 { 3 } else { 4 };
    for i in 0..=steps {
        let v = p.top * i as f32 / steps as f32;
        grid = grid.line([left, py(v)], [left + pw, py(v)], 1.0, LineCap::Butt, t.line);
        e = e.child(text(number(v)).font(SMALL).color(t.text_3).align(Align::End).w(left - 10.0).absolute(0.0, py(v) - 8.0));
    }
    // The gained area, faintly, so the difference reads before any number does.
    let mut area = before.clone();
    area.extend(after.iter().rev());
    grid = grid.fill(area, t.green.alpha(if t.dark { 0.07 } else { 0.08 }));
    if let Some(b) = p.budget {
        let mut x = left;
        while x < left + pw {
            grid = grid.line([x, py(b)], [(x + 4.0).min(left + pw), py(b)], 1.0, LineCap::Butt, t.text_3);
            x += 8.0;
        }
        e = e.child(text(format!("Target {}", with_unit(b, p.unit))).font(SMALL).color(t.text_2).absolute(left + 8.0, py(b) - 20.0));
    }
    if let Some(i) = s.hover {
        grid = grid.line([px(i), 8.0], [px(i), 8.0 + PH], 1.0, LineCap::Butt, t.line_strong);
    }
    let dot = |sh: Shape, [x, y]: [f32; 2], c: Color| {
        sh.rounded_rect([x - 5.0, y - 5.0, 10.0, 10.0], 5.0, t.panel).rounded_rect([x - 3.5, y - 3.5, 7.0, 7.0], 3.5, c)
    };
    let at = s.hover.unwrap_or(n - 1).min(n - 1);
    grid = grid.stroke(before.clone(), 1.75, t.text_3).stroke(after.clone(), 2.0, t.green);
    grid = dot(dot(grid, before[at], t.text_3), after[at], t.green);
    e = e.child(canvas(grid).absolute(0.0, 0.0).size(w, PH + 16.0));

    for (i, x) in p.xs.iter().enumerate() {
        let label = if i == n - 1 { format!("{x} {}", p.x_label) } else { x.to_string() };
        let c = if s.hover == Some(i) { t.text } else { t.text_3 };
        let l = text(label).font(SMALL).color(c).single_line();
        e = e.child(if i == n - 1 { l.absolute(px(i) - 14.0, PH + 18.0) } else { l.align(Align::Center).w(60.0).absolute(px(i) - 30.0, PH + 18.0) });
    }
    // The lines are named at their ends, so there is no legend to match up.
    let end = |label: &str, v: f32, c: Color, y: f32| {
        col()
            .absolute(left + pw + 14.0, y)
            .child(text(label).font(SMALL).color(t.text_2))
            .child(text(with_unit(v, p.unit)).font(NUMBER).color(c))
    };
    let (yb, ya) = (py(p.before[n - 1]) - 9.0, py(p.after[n - 1]) - 26.0);
    e = e.child(end("Before", p.before[at], t.text, yb)).child(end("After", p.after[at], t.green, ya.max(yb + 42.0)));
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
            }),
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
            r = r.on_press(move |s: &mut App| s.focus = f);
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
        let (ys, yr, h) = (44.0, 104.0, if after { 154.0 } else { 146.0 });
        let mut g = Shape::new()
            .line([left, ys], [left + pw, ys], 1.0, LineCap::Butt, t.line_strong)
            .line([left, yr], [left + pw, yr], 1.0, LineCap::Butt, t.line_strong);
        let sends: &[f32] = if after { &[0.0, 30.0] } else { &[0.0] };
        let mut e = el().w(w).h(h).radius(9.0).fill(t.raised).border(1.0, t.line);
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
                .child(text(if dup { "Retry" } else { "Send" }).font(SMALL_MEDIUM).color(if dup { t.red } else { t.text }).absolute(x(at) - 4.0, ys - 27.0))
                .child(text(if dup { "Gives up" } else { "Gives up at 10 s" }).font(SMALL).color(t.text_2).absolute(gx - 4.0, ys - 27.0).single_line());
            e = e.child(if dup {
                row()
                    .absolute(0.0, yr + 17.0)
                    .w(x(at + 12.0))
                    .justify_end()
                    .gap(8.0)
                    .items_center()
                    .child(pin(t, 0, s.focus == 0))
                    .child(text("Accepted again, so the customer is charged twice").font(SMALL_MEDIUM).color(t.red).single_line())
            } else {
                text("Accepted at 12 s").font(SMALL).color(t.text_2).single_line().absolute(x(at), yr + 14.0)
            });
        }
        for (y, l) in [(ys, "Harbor"), (yr, "Receiver")] {
            e = e.child(text(l).font(SMALL).color(t.text_2).absolute(16.0, y - 8.0));
        }
        e.child(canvas(g).absolute(0.0, 0.0).size(w, h))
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
