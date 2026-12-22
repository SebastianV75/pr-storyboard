//! Colours and type. Neutral surfaces; red marks a problem, green an improvement, nothing else
//! gets a hue. Amber is only where before meets after.

use rune::Color;
use rune::tok::TextStyle;
use rune_kit::{Kit, PaletteSeed};

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    /// Window ground, behind the list.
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
    /// What the pointer or the keyboard is on, over a popover.
    pub pointed: Color,
    pub text: Color,
    pub text_2: Color,
    pub text_3: Color,
    pub red: Color,
    pub red_soft: Color,
    pub green: Color,
    /// Where before meets after, and nothing else.
    pub seam: Color,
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
            ground: c(0x0a0a0a),
            panel: c(0x121212),
            raised: c(0x1c1c1b),
            popover: c(0x232322),
            line: c(0x242423),
            line_strong: c(0x3a3a37),
            hover: c(0x171716),
            active: c(0x232322),
            pointed: c(0x32322f),
            text: c(0xf2f2ef),
            text_2: c(0xb9b9b3),
            text_3: c(0x9c9c95),
            red: c(0xf2655c),
            red_soft: c(0xf2655c).alpha(0.13),
            green: c(0x58b884),
            seam: c(0xffb020),
            button: c(0xf2f2ef),
            button_hover: Color::WHITE,
            on_button: c(0x121212),
            ring: c(0x5aa7ff),
        }
    } else {
        Theme {
            dark,
            ground: c(0xf2f2ef),
            panel: c(0xffffff),
            raised: c(0xf5f5f2),
            popover: c(0xffffff),
            line: c(0xe4e4df),
            line_strong: c(0xcfcfc9),
            hover: c(0xeaeae6),
            active: c(0xe0e0db),
            pointed: c(0xefefeb),
            text: c(0x171817),
            text_2: c(0x474845),
            text_3: c(0x5c5d58),
            // Darker than on black, so they can be read.
            red: c(0xb92c25),
            red_soft: c(0xb92c25).alpha(0.09),
            green: c(0x1b7646),
            seam: c(0xffb020),
            button: c(0x171817),
            button_hover: c(0x33342f),
            on_button: Color::WHITE,
            ring: c(0x0060df),
        }
    }
}

/// The kit's tokens on our surfaces, for the diff view and the text field.
pub fn kit(dark: bool) -> Kit {
    let t = theme(dark);
    let mut k = Kit::from_palette(PaletteSeed { bg: t.raised, fg: t.text, accent: t.text_2 });
    k.c.bg_base = t.raised;
    k.c.layer_01 = t.raised;
    k.c.border_weak = t.line;
    k
}

const NUM: &str = "\"tnum\" 1, \"cv11\" 1";
const SANS: &str = "\"cv11\" 1";
pub const TITLE: TextStyle = TextStyle::new(22.0, 600.0).lh(28.0).tracking(-0.35).features(SANS);
pub const LEAD: TextStyle = TextStyle::new(14.5, 400.0).lh(22.0).tracking(-0.08).features(SANS);
/// What a panel over the window is about.
pub const HEAD: TextStyle = TextStyle::new(14.5, 600.0).lh(22.0).tracking(-0.08).features(SANS);
pub const BODY: TextStyle = TextStyle::new(13.0, 400.0).lh(19.0).features(SANS);
pub const MEDIUM: TextStyle = TextStyle::new(13.0, 500.0).lh(19.0).features(SANS);
pub const SMALL: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0).features(NUM);
pub const SMALL_MEDIUM: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0).features(NUM);
pub const NUMBER: TextStyle = TextStyle::new(13.0, 500.0).lh(19.0).features(NUM);
pub const MONO: TextStyle = TextStyle::new(11.5, 400.0).lh(16.0).mono();
/// Repositories and numbers of pull requests, next to words of [`BODY`].
pub const MONO_BODY: TextStyle = TextStyle::new(12.5, 400.0).lh(19.0).mono();
