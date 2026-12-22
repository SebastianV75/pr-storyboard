//! Small shared pieces.

use crate::data::Status;
use crate::theme::*;
use rune::{Color, El, LineCap, Shape, canvas, el, row, text};

/// A 16-unit stroked icon.
pub fn icon(d: &str, size: f32, c: Color) -> El {
    canvas(Shape::new().stroke_svg(d, 1.4, LineCap::Round, c).view_box(16.0, 16.0)).size(size, size)
}

pub const CHECK: &str = "M4.500 8.300 7 10.800 11.500 5.600";

pub fn status(t: &Theme, s: Status, size: f32) -> El {
    const RING: &str = "M8 1.700A6.300 6.300 0 1 1 8 14.300A6.300 6.300 0 1 1 8 1.700Z";
    let sh = Shape::new();
    let sh = match s {
        Status::New => sh.stroke_svg(RING, 1.5, LineCap::Round, t.text_2).fill_svg("M8 5.800A2.200 2.200 0 1 1 8 10.200A2.200 2.200 0 1 1 8 5.800Z", t.text),
        Status::Decision => sh.stroke_svg(RING, 1.5, LineCap::Round, t.red).fill_svg("M8 4.800A3.200 3.200 0 1 1 8 11.200A3.200 3.200 0 1 1 8 4.800Z", t.red),
        Status::Ready => sh.fill_svg("M8 1A7 7 0 1 1 8 15A7 7 0 1 1 8 1Z", t.green).stroke_svg(CHECK, 1.6, LineCap::Round, t.panel),
        Status::Agent => sh.stroke_svg(RING, 1.5, LineCap::Round, t.text_3).fill_svg("M8 4.500A3.500 3.500 0 0 1 8 11.500Z", t.text_2),
        Status::Merged => sh.fill_svg("M8 1A7 7 0 1 1 8 15A7 7 0 1 1 8 1Z", t.text_3).stroke_svg(CHECK, 1.6, LineCap::Round, t.panel),
    };
    canvas(sh.view_box(16.0, 16.0)).size(size, size)
}

pub fn keycap(t: &Theme, k: &str, on_primary: bool) -> El {
    let c = if on_primary { t.on_button.alpha(0.55) } else { t.text_3 };
    text(k.to_owned()).font(SMALL).color(c)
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
        .radius(7.0)
        .press_scale(0.98);
    b = if primary {
        b.fill(t.button).hover_fill(t.button_hover)
    } else {
        b.fill(t.raised).border(1.0, t.line_strong).hover_fill(t.active)
    };
    b = b.child(text(label.to_owned()).font(MEDIUM).color(if primary { t.on_button } else { t.text }).single_line());
    if let Some(k) = shortcut {
        b = b.child(keycap(t, k, primary));
    }
    b
}

pub fn icon_button(t: &Theme, key: &str, label: &str, d: &str) -> El {
    el().key(key.to_owned())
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

/// A row of choices where one is on.
pub fn tab(t: &Theme, key: String, label: &str, on: bool, count: Option<usize>) -> El {
    let mut e = row()
        .key(key)
        .role("tab")
        .label(label.to_owned())
        .checked(on)
        .focusable(true)
        .h(28.0)
        .px(11.0)
        .gap(7.0)
        .items_center()
        .radius(14.0)
        .border(1.0, if on { t.line_strong } else { t.line })
        .hover_fill(t.active)
        .child(text(label.to_owned()).font(MEDIUM).color(if on { t.text } else { t.text_2 }).single_line());
    if on {
        e = e.fill(t.active);
    }
    if let Some(n) = count.filter(|n| *n > 0) {
        e = e.child(text(n.to_string()).font(SMALL_MEDIUM).color(t.red));
    }
    e
}
