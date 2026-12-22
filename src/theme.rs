//! Colours and type. Neutral surfaces; red marks a problem, green an improvement, nothing else
//! gets a hue.

use rune::Color;
use rune::tok::TextStyle;
use rune_kit::{Kit, PaletteSeed};

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    /// Window ground, behind the sidebar.
    pub ground: Color,
    /// The main panel.
    pub panel: Color,
    /// Evidence surfaces inside the panel.
    pub raised: Color,
    pub popover: Color,
    pub line: Color,
    pub line_strong: Color,
    pub hover: Color,
    pub active: Color,
    pub text: Color,
    pub text_2: Color,
    pub text_3: Color,
    pub red: Color,
    pub red_soft: Color,
    pub green: Color,
    pub button: Color,
    pub button_hover: Color,
    pub on_button: Color,
    /// Around what the keyboard is on.
    pub ring: Color,
}

pub fn theme(dark: bool) -> Theme {
    let c = Color::srgb;
    if dark {
        Theme {
            dark,
            ground: c(0x08090a),
            panel: c(0x0f1011),
            raised: c(0x151618),
            popover: c(0x1c1d20),
            line: c(0x1f2023),
            line_strong: c(0x2e3034),
            hover: c(0x17181a),
            active: c(0x1e2023),
            text: c(0xf4f5f6),
            text_2: c(0xb0b4bb),
            text_3: c(0x8b909a),
            red: c(0xf2655c),
            red_soft: c(0xf2655c).alpha(0.13),
            green: c(0x58b884),
            button: c(0xe9eaec),
            button_hover: Color::WHITE,
            on_button: c(0x0f1011),
            ring: c(0x5aa7ff),
        }
    } else {
        Theme {
            dark,
            ground: c(0xf3f3f4),
            panel: c(0xffffff),
            raised: c(0xfafafb),
            popover: c(0xffffff),
            line: c(0xe7e8ea),
            line_strong: c(0xd3d5d9),
            hover: c(0xf5f5f6),
            active: c(0xececee),
            text: c(0x17181a),
            text_2: c(0x4a4e56),
            text_3: c(0x61656d),
            red: c(0xc43129),
            red_soft: c(0xc43129).alpha(0.09),
            green: c(0x1b7646),
            button: c(0x1b1c1f),
            button_hover: c(0x33353a),
            on_button: Color::WHITE,
            ring: c(0x0060df),
        }
    }
}

/// The kit's tokens on our surfaces, for the diff view and the text field.
pub fn kit(dark: bool) -> Kit {
    let t = theme(dark);
    let mut k = Kit::from_palette(PaletteSeed {
        bg: t.raised,
        fg: t.text,
        accent: t.text_2,
    });
    k.c.bg_base = t.raised;
    k.c.layer_01 = t.raised;
    k.c.border_weak = t.line;
    k
}

const NUM: &str = "\"tnum\" 1, \"cv11\" 1";
const SANS: &str = "\"cv11\" 1";
pub const TITLE: TextStyle = TextStyle::new(22.0, 600.0)
    .lh(28.0)
    .tracking(-0.35)
    .features(SANS);
pub const LEAD: TextStyle = TextStyle::new(14.5, 400.0)
    .lh(22.0)
    .tracking(-0.08)
    .features(SANS);
pub const BODY: TextStyle = TextStyle::new(13.0, 400.0).lh(19.0).features(SANS);
pub const MEDIUM: TextStyle = TextStyle::new(13.0, 500.0).lh(19.0).features(SANS);
pub const SMALL: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0).features(NUM);
pub const SMALL_MEDIUM: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0).features(NUM);
pub const NUMBER: TextStyle = TextStyle::new(13.0, 500.0).lh(19.0).features(NUM);
pub const MONO: TextStyle = TextStyle::new(11.5, 400.0).lh(16.0).mono();
