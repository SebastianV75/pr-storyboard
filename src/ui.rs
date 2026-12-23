//! Small shared pieces.

use crate::flow::Tone;
use crate::theme::*;
use rune::tok::motion;
use rune::{Anim, Color, Curve, Easing, El, FocusGroupAxis, LineCap, ScrollSpec, Shape, Transition, canvas, col, el, row, text};

/// A strong ease-out, for what enters and for presses.
pub const OUT: Easing = Easing::cubic(0.23, 1.0, 0.32, 1.0);
/// A strong ease-in-out, for lines that draw themselves.
pub const IN_OUT: Easing = Easing::cubic(0.77, 0.0, 0.175, 1.0);

/// Answers a press within a frame or two, and lets go a little slower.
pub fn pressable(e: El) -> El {
    e.press_scale(0.97).press_motion(Curve::tween(0.1, OUT), Curve::tween(0.16, OUT))
}

/// Fades in, and leaves at once: two versions of the same content never show through each other.
pub fn swaps(e: El) -> El {
    e.transition(Transition::opacity()).transition_motion(Curve::tween(0.15, OUT), Anim::INSTANT)
}

/// The mark behind the chosen option. It slides from the option it was on; `group` names the
/// control it belongs to.
fn thumb(t: &Theme, group: &str, radius: f32) -> El {
    el().key("thumb")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(radius)
        .fill(t.active)
        .border(1.0, t.line_strong)
        .matched(group.to_owned())
        .matched_in_place()
        .matched_motion(motion::SNAP)
}

/// A 16-unit stroked icon.
pub fn icon(d: &str, size: f32, c: Color) -> El {
    canvas(Shape::new().stroke_svg(d, 1.4, LineCap::Round, c).view_box(16.0, 16.0)).size(size, size).a11y_hidden()
}

pub const BELL: &str = "M4 10.500V7a4 4 0 0 1 8 0v3.500l1 1.500H3zM6.800 14h2.400";
pub const BELL_OFF: &str = "M4 10.500V7a4 4 0 0 1 8 0v3.500l1 1.500H3zM6.800 14h2.400M2.500 2.500l11 11";
pub const CROSS: &str = "M5.500 5.500l5 5M10.500 5.500l-5 5";
pub const CHECK: &str = "M4.500 8.300 7 10.800 11.500 5.600";

/// How a pull request looks at a glance. Only a problem is red.
pub fn tone(t: &Theme, s: Tone, size: f32) -> El {
    const RING: &str = "M8 1.700A6.300 6.300 0 1 1 8 14.300A6.300 6.300 0 1 1 8 1.700Z";
    const FULL: &str = "M8 1A7 7 0 1 1 8 15A7 7 0 1 1 8 1Z";
    let sh = Shape::new();
    let sh = match s {
        Tone::Plain => sh.stroke_svg(RING, 1.5, LineCap::Round, t.text_2).fill_svg("M8 5.800A2.200 2.200 0 1 1 8 10.200A2.200 2.200 0 1 1 8 5.800Z", t.text),
        Tone::Problem => sh.fill_svg(FULL, t.red).stroke_svg("M5.700 5.700l4.600 4.600M10.300 5.700l-4.600 4.600", 1.7, LineCap::Round, t.panel),
        Tone::Good => sh.fill_svg(FULL, t.green).stroke_svg(CHECK, 1.6, LineCap::Round, t.panel),
        Tone::Waiting => sh.stroke_svg(RING, 1.5, LineCap::Round, t.text_3).fill_svg("M8 4.500A3.500 3.500 0 0 1 8 11.500Z", t.text_2),
    };
    canvas(sh.view_box(16.0, 16.0)).size(size, size).a11y_hidden()
}

pub fn keycap(t: &Theme, k: &str, on_primary: bool) -> El {
    let c = match (on_primary, t.dark) {
        (false, _) => t.text_3,
        (true, true) => Color::srgb(0x555552),
        (true, false) => t.on_button.alpha(0.55),
    };
    // The button says it as a shortcut, so it isn't part of its name.
    text(k.to_owned()).font(SMALL).color(c).a11y_hidden()
}

pub fn button(t: &Theme, key: &str, label: &str, shortcut: Option<&str>, primary: bool) -> El {
    let mut b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .h(28.0)
        .px(11.0)
        .gap(8.0)
        .items_center()
        .radius(7.0);
    b = pressable(b);
    b = if primary {
        b.fill(t.button).hover_fill(t.button_hover)
    } else {
        b.fill(t.raised).border(1.0, t.line_strong).hover_fill(t.active)
    };
    b = b.child(text(label.to_owned()).font(MEDIUM).color(if primary { t.on_button } else { t.text }).single_line());
    if let Some(k) = shortcut {
        b = b.shortcut_hint(k.replace(' ', "+").replace('↵', "Enter")).child(keycap(t, k, primary));
    }
    b
}

pub fn icon_button(t: &Theme, key: &str, label: &str, d: &str) -> El {
    pressable(el())
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .focusable(true)
        .size(28.0, 28.0)
        .radius(7.0)
        .center()
        .hover_fill(t.active)
        .child(icon(d, 16.0, t.text_2))
}

/// One of a row of evidence kinds, with how many findings it shows.
pub fn tab(t: &Theme, group: &str, key: String, label: &str, on: bool, count: Option<usize>) -> El {
    let count = count.filter(|n| *n > 0);
    let mut e = row()
        .key(key)
        .role("tab")
        .label(match count {
            Some(1) => format!("{label}, 1 finding"),
            Some(n) => format!("{label}, {n} findings"),
            None => label.to_owned(),
        })
        .checked(on)
        .focusable(true)
        .focus_selected(on)
        .h(28.0)
        .px(11.0)
        .gap(7.0)
        .items_center()
        .radius(14.0)
        .border(1.0, t.line)
        .hover_fill(t.hover);
    if on {
        // Under its neighbours, so the thumb passes behind their labels.
        e = e.paint_order(-1).child(thumb(t, group, 14.0));
    }
    e = e.child(text(label.to_owned()).font(MEDIUM).color(if on { t.text } else { t.text_2 }).single_line());
    if let Some(n) = count {
        e = e.child(text(n.to_string()).font(SMALL_MEDIUM).color(t.red).a11y_hidden());
    }
    e
}

pub const SLIDER: &str = "M2.500 3.500h11v9h-11zM8 1.500v13";
pub const SIDES: &str = "M1.500 3.500h5.500v9h-5.500zM9 3.500h5.500v9h-5.500z";

/// One side of a two-way switch, in words or as an icon. Wrap the options in [`switch`].
pub fn option(t: &Theme, group: &str, key: &str, label: &str, d: Option<&str>, on: bool) -> El {
    let mut e = row().key(key.to_owned()).role("radio").label(label.to_owned()).checked(on).focusable(true).focus_selected(on).h(24.0).px(9.0).items_center().radius(6.0);
    if on {
        e = e.paint_order(-1).child(thumb(t, group, 6.0));
    }
    let ink = if on { t.text } else { t.text_2 };
    match d {
        Some(d) => e.help(label.to_owned()).child(icon(d, 16.0, ink)),
        None => e.child(text(label.to_owned()).font(SMALL_MEDIUM).color(ink).single_line()),
    }
}

pub fn switch(t: &Theme) -> El {
    row().role("radiogroup").label("Comparison").focus_group().focus_group_axis(FocusGroupAxis::Horizontal).h(28.0).px(1.0).items_center().radius(8.0).fill(t.raised).border(1.0, t.line)
}

/// A list of choices over the window. Place it with `anchored_fit`, and close it with `modal_tx`.
pub fn menu(t: &Theme, key: &str, label: &str, w: f32, items: Vec<El>) -> El {
    col()
        .key(key.to_owned())
        .role("menu")
        .label(label.to_owned())
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Vertical)
        .focus_group_wrap(true)
        .w(w)
        .max_h(320.0)
        .px(4.0)
        .py(4.0)
        .radius(9.0)
        .fill(t.popover)
        .border(1.0, t.line_strong)
        .shadow(12.0, 36.0, Color::BLACK.alpha(if t.dark { 0.5 } else { 0.16 }))
        .scroll(ScrollSpec::default())
        .transition(Transition::scale(0.98).combined(Transition::opacity()))
        .transition_motion(motion::SNAP, motion::SNAP_EXIT)
        .children(items)
}

/// One choice of a [`menu`]. `role` says whether it does something or is one of several.
pub fn menu_item(t: &Theme, key: &str, role: &'static str, d: Option<&str>, label: &str, after: Option<&str>) -> El {
    row()
        .key(key.to_owned())
        .role(role)
        .focusable(true)
        .w_full()
        .h(30.0)
        .px(9.0)
        .gap(9.0)
        .items_center()
        .radius(6.0)
        .hover_fill(t.pointed)
        .focus_fill(t.pointed)
        .child(el().size(16.0, 16.0).children(d.map(|d| icon(d, 16.0, t.text_2))))
        .child(text(label.to_owned()).font(BODY).color(t.text).truncate().min_w(0.0).grow(1.0))
        .children(after.map(|a| text(a.to_owned()).font(SMALL).color(t.text_3).a11y_hidden()))
}
