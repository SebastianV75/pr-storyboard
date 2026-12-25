//! Every shortcut of the window, on one panel.

use crate::App;
use crate::theme::*;
use crate::ui::*;
use rune::tok::motion;
use rune::{El, LiveRegion, Transition, Tx, col, el, row, text};

/// The keys and what they do, in the order of a review. The README has the same ones.
pub const KEYS: [(&str, &[(&[&str], &str)]); 4] = [
    ("Look", &[(&["j", "k"], "Next or previous pull request"), (&["PgUp", "PgDn"], "Read up or down the page"), (&["Home", "End"], "Start or end of the page"), (&["n"], "Next finding or change"), (&["←", "→"], "Previous or next published capture"), (&["1", "9"], "Open or close a kind of evidence"), (&["l"], "Only the new code, or all of it"), (&["o"], "Open it on GitHub")]),
    ("Compare", &[(&["b"], "Flip before and after"), (&["s"], "Slider or side by side"), (&["+", "-", "0"], "Zoom in, out or fit"), (&["Shift", "arrows"], "Move a zoomed capture")]),
    ("Decide", &[(&["m"], "Merge yours"), (&["a"], "Approve somebody else's"), (&["r"], "Request changes"), (&[SEND, "Enter"], "Send the request"), (&["h"], "Postpone until tomorrow"), (&["z"], "Undo")]),
    ("Window", &[(&["w"], "Show what is waiting"), (&["["], "Show or hide the sidebar"), (&["u"], "Check for updates"), (&["?"], "These shortcuts")]),
];

const SEND: &str = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };

pub fn show(s: &mut App, tx: &mut Tx) {
    s.keys = true;
    tx.motion(motion::SNAP);
    tx.announce("Shortcuts", LiveRegion::Polite);
    tx.focus_when_shown("keys-close", tx.focus_visible());
}

pub fn close(s: &mut App, tx: &mut Tx) {
    s.keys = false;
    tx.motion(motion::SNAP);
}

fn cap(t: &Theme, k: &str) -> El {
    let k = if k.chars().count() == 1 { k.to_uppercase() } else { k.to_owned() };
    row().h(20.0).min_w(20.0).px(5.0).center().radius(5.0).fill(t.raised).border(1.0, t.line_strong).child(text(k).font(SMALL_MEDIUM).color(t.text).single_line())
}

fn group(t: &Theme, title: &'static str, keys: &[(&[&str], &'static str)]) -> El {
    let mut e = col().role("group").label(title).w_full().gap(6.0).child(text(title).role("heading").level(3).font(SMALL).color(t.text_3).mb(2.0));
    for (k, does) in keys {
        let between = match k {
            ["1", ..] => Some("to"),
            ["Shift", ..] | [SEND, ..] => Some("+"),
            _ => None,
        };
        let mut caps = row().gap(4.0).items_center().w(104.0);
        for (i, k) in k.iter().enumerate() {
            caps = caps.children(between.filter(|_| i > 0).map(|b| text(b).font(SMALL).color(t.text_3).single_line())).child(cap(t, k));
        }
        e = e.child(row().w_full().min_h(22.0).gap(10.0).items_center().child(caps).child(text(*does).font(BODY).color(t.text_2).wrap().grow(1.0).min_w(0.0)));
    }
    e
}

pub fn panel(s: &App, t: &Theme) -> Option<El> {
    if !s.keys {
        return None;
    }
    let half = |a: usize, b: usize| col().grow(1.0).flex_basis(0.0).min_w(0.0).gap(20.0).children([a, b].map(|i| group(t, KEYS[i].0, KEYS[i].1)));
    let card = col()
        .key("keys-panel")
        .role("dialog")
        .label("Shortcuts")
        .modal_tx(true, close)
        .w(680.0)
        .px(20.0)
        .py(20.0)
        .gap(18.0)
        .radius(12.0)
        .fill(t.popover)
        .border(1.0, t.line_strong)
        .shadow(12.0, 40.0, rune::Color::BLACK.alpha(if t.dark { 0.6 } else { 0.18 }))
        .transition(Transition::scale(0.97).combined(Transition::opacity()))
        .transition_motion(motion::SNAP, motion::SNAP_EXIT)
        .child(row().w_full().items_center().child(text("Shortcuts").role("heading").level(2).font(LEAD).color(t.text).grow(1.0)).child(icon_button(t, "keys-close", "Close", CROSS).on_press(close)))
        .child(row().w_full().gap(28.0).child(half(0, 1)).child(half(2, 3)));
    let all = |e: El| e.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    Some(
        all(el().key("keys-layer"))
            .child(all(el().key("keys-shade")).fill(rune::Color::BLACK.alpha(if t.dark { 0.45 } else { 0.2 })).transition(Transition::opacity()).transition_motion(motion::SNAP, motion::SNAP_EXIT))
            .child(all(col()).center().child(card)),
    )
}
