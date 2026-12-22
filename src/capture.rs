//! The sample app's screens, drawn at any scale. Captures sent by agents
//! are images; these stand in for them in the sample pull requests.

use crate::data::{Capture, Mark, Spot};
use rune::tok::TextStyle;
use rune::{Align, Color, El, Image, el, text};

pub const W: f32 = 880.0;
pub const H: f32 = 420.0;

/// The size a capture is drawn at when nothing scales it.
pub fn size(c: Capture) -> (f32, f32) {
    let Capture::Shots(s) = c else { return (W, H) };
    // A page that grew is still shown whole.
    let [w, h] = s.before.as_ref().map_or(s.after.1, |b| {
        [b.1[0].max(s.after.1[0]), b.1[1].max(s.after.1[1])]
    });
    (w.max(1) as f32, h.max(1) as f32)
}

/// The tallest a capture is drawn. Most are held to a height that shows the whole page at once. A
/// long page would end up too thin to read, so it keeps a readable width and the window scrolls.
pub fn tallest(c: Capture) -> f32 {
    const WHOLE: f32 = 640.0;
    const READABLE: f32 = 480.0;
    /// Twice this is as large as every graphics card takes.
    const MOST: f32 = 4000.0;
    let (w, h) = size(c);
    (READABLE.min(w) / w * h).clamp(WHOLE, MOST)
}

/// Whether there is a "before" to compare with.
pub fn has_before(c: Capture) -> bool {
    !matches!(c, Capture::Shots(s) if s.before.is_none())
}

pub fn marks(c: Capture) -> &'static [Mark] {
    match c {
        Capture::Invoices => &[
            Mark {
                spot: Spot::Finding(0),
                rect: [532.0, 362.0, 320.0, 48.0],
                label: "All 1,284 rows, not the 4 on screen",
            },
            Mark {
                spot: Spot::Finding(1),
                rect: [750.0, 22.0, 102.0, 34.0],
                label: "Nobody asked for this",
            },
        ],
        Capture::DatePicker => &[Mark {
            spot: Spot::Fine,
            rect: [300.0, 150.0, 280.0, 270.0],
            label: "Now fits the screen",
        }],
        Capture::Charts => &[Mark {
            spot: Spot::Finding(0),
            rect: [540.0, 24.0, 312.0, 30.0],
            label: "Different colors",
        }],
        Capture::Shots(s) => &s.marks,
    }
}

const INK: u32 = 0x1d2329;
const MUTED: u32 = 0x68737d;
const RULE: u32 = 0xe4e8eb;
const BLUE: u32 = 0x2b5f8f;

struct Pen {
    s: f32,
    out: El,
}

impl Pen {
    fn put(&mut self, e: El) {
        self.out.push_child(e);
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        let s = self.s;
        self.put(
            el().absolute(x * s, y * s)
                .size(w * s, h * s)
                .radius(r * s)
                .fill(Color::srgb(c)),
        );
    }
    fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        let s = self.s;
        self.put(
            el().absolute(x * s, y * s)
                .size(w * s, h * s)
                .radius(r * s)
                .border(1.0, Color::srgb(c)),
        );
    }
    fn text(&mut self, x: f32, y: f32, t: &str, size: f32, weight: f32, c: u32) {
        let s = self.s;
        let st = TextStyle::new(size * s, weight).lh(size * 1.3 * s);
        self.put(
            text(t)
                .font(st)
                .color(Color::srgb(c))
                .single_line()
                .absolute(x * s, y * s),
        );
    }
    /// Text in a box `w` wide, aligned inside it.
    #[allow(clippy::too_many_arguments)]
    fn text_in(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        a: Align,
        t: &str,
        size: f32,
        weight: f32,
        c: u32,
    ) {
        let s = self.s;
        let st = TextStyle::new(size * s, weight)
            .lh(size * 1.3 * s)
            .features("\"tnum\" 1");
        self.put(
            text(t)
                .font(st)
                .color(Color::srgb(c))
                .single_line()
                .align(a)
                .w(w * s)
                .absolute(x * s, y * s),
        );
    }
    fn button(&mut self, x: f32, y: f32, w: f32, t: &str, primary: bool) {
        self.rect(x, y, w, 30.0, 6.0, if primary { BLUE } else { 0xffffff });
        if !primary {
            self.frame(x, y, w, 30.0, 6.0, 0xccd3d8);
        }
        self.text_in(
            x,
            y + 7.0,
            w,
            Align::Center,
            t,
            12.5,
            500.0,
            if primary { 0xffffff } else { INK },
        );
    }
}

/// `sharp` goes over `shots` once it is ready.
pub fn draw(
    shots: &[Option<Image>; 2],
    sharp: &[Option<Image>; 2],
    c: Capture,
    after: bool,
    s: f32,
) -> El {
    if let Capture::Shots(p) = c {
        let (w, h) = size(c);
        let e = el().size(w * s, h * s).fill(Color::WHITE);
        let side = if after {
            Some(&p.after)
        } else {
            p.before.as_ref()
        };
        let (Some((_, [iw, ih])), Some(image)) = (side, &shots[after as usize]) else {
            return e;
        };
        let (iw, ih) = (*iw as f32 * s, *ih as f32 * s);
        let layer = |i: &Image| el().absolute(0.0, 0.0).size(iw, ih).pixels(i.pixels());
        return e.child(layer(image)).children(
            sharp[after as usize]
                .as_ref()
                .filter(|i| i.is_ready() && i.error().is_none())
                .map(layer),
        );
    }
    let ground = if matches!(c, Capture::DatePicker) {
        0xdfe4e8
    } else {
        0xffffff
    };
    let mut p = Pen {
        s,
        out: el().size(W * s, H * s).fill(Color::srgb(ground)),
    };
    match c {
        Capture::Invoices => invoices(&mut p, after),
        Capture::DatePicker => picker(&mut p, after),
        Capture::Charts => charts(&mut p, after),
        Capture::Shots(_) => {}
    }
    p.out
}

fn invoices(p: &mut Pen, after: bool) {
    p.text(28.0, 24.0, "Invoices", 21.0, 650.0, INK);
    if after {
        p.button(640.0, 24.0, 100.0, "Export CSV", true);
        p.button(754.0, 24.0, 94.0, "Export PDF", false);
    }
    for (x, w, t) in [(28.0, 92.0, "Unpaid  ×"), (128.0, 124.0, "Last 30 days  ×")] {
        p.rect(x, 70.0, w, 26.0, 13.0, 0xe6eef5);
        p.text_in(x, 75.0, w, Align::Center, t, 12.0, 500.0, BLUE);
    }
    p.text(266.0, 75.0, "4 of 1,284 invoices", 12.0, 400.0, MUTED);
    for (x, t) in [
        (28.0, "Number"),
        (170.0, "Client"),
        (468.0, "Issued"),
        (600.0, "Status"),
    ] {
        p.text(x, 116.0, t, 11.5, 500.0, MUTED);
    }
    p.text_in(
        740.0,
        116.0,
        108.0,
        Align::End,
        "Amount",
        11.5,
        500.0,
        MUTED,
    );
    let rows = [
        ("INV-2041", "Northwind Trading", "Dec 18", "$1,240.00"),
        ("INV-2038", "Fabrikam", "Dec 12", "$860.00"),
        ("INV-2031", "Contoso", "Dec 4", "$2,115.50"),
        ("INV-2027", "Tailspin Toys", "Nov 28", "$430.00"),
    ];
    for (i, (n, who, day, sum)) in rows.iter().enumerate() {
        let y = 142.0 + i as f32 * 48.0;
        p.rect(28.0, y, 824.0, 1.0, 0.0, RULE);
        p.text(28.0, y + 15.0, n, 13.0, 400.0, MUTED);
        p.text(170.0, y + 15.0, who, 13.0, 500.0, INK);
        p.text(468.0, y + 15.0, day, 13.0, 400.0, INK);
        p.text(600.0, y + 15.0, "Unpaid", 13.0, 400.0, 0x9a5b13);
        p.text_in(740.0, y + 15.0, 108.0, Align::End, sum, 13.0, 400.0, INK);
    }
    p.rect(28.0, 334.0, 824.0, 1.0, 0.0, RULE);
    if after {
        // The browser's download notice.
        p.rect(536.0, 366.0, 312.0, 40.0, 8.0, 0xf3f5f7);
        p.frame(536.0, 366.0, 312.0, 40.0, 8.0, 0xdde2e6);
        p.text(550.0, 378.0, "invoices.csv", 13.0, 500.0, INK);
        p.text_in(
            640.0,
            378.0,
            194.0,
            Align::End,
            "1,284 rows, 212 kB",
            13.0,
            400.0,
            MUTED,
        );
    }
}

fn picker(p: &mut Pen, after: bool) {
    // A phone, cut off at the bottom like a cropped capture.
    let (x, y, w) = (290.0, 24.0, 300.0);
    p.rect(x - 8.0, y - 8.0, w + 16.0, H, 34.0, 0x23282d);
    p.rect(x, y, w, H, 27.0, 0xffffff);
    p.text(x + 20.0, y + 26.0, "New invoice", 18.0, 650.0, INK);
    p.text(x + 20.0, y + 64.0, "Due date", 12.0, 500.0, MUTED);
    p.frame(x + 20.0, y + 84.0, w - 40.0, 36.0, 7.0, 0xc3cbd1);
    p.text(x + 32.0, y + 94.0, "Mar 17, 2027", 13.0, 400.0, INK);
    let (cx, cell) = if after {
        (x + 14.0, 36.0)
    } else {
        (x + 96.0, 40.0)
    };
    let cw = cell * 7.0 + 20.0;
    // Inside the phone's screen only, so what runs off its edge is cut.
    let s = p.s;
    let mut screen = Pen {
        s,
        out: el()
            .absolute(x * s, (y + 128.0) * s)
            .size(w * s, (H - y - 128.0) * s)
            .clip_soft(0.0),
    };
    let ox = cx - x;
    screen.rect(ox, 2.0, cw, 262.0, 10.0, 0xffffff);
    screen.frame(ox, 2.0, cw, 262.0, 10.0, 0xc3cbd1);
    screen.text(ox + 16.0, 16.0, "March 2027", 13.5, 600.0, INK);
    for (i, d) in ["M", "T", "W", "T", "F", "S", "S"].iter().enumerate() {
        screen.text_in(
            ox + 10.0 + i as f32 * cell,
            46.0,
            cell,
            Align::Center,
            d,
            11.0,
            500.0,
            MUTED,
        );
    }
    for d in 1..=31 {
        let (c, r) = ((d - 1) % 7, (d - 1) / 7);
        let (dx, dy) = (ox + 10.0 + c as f32 * cell, 68.0 + r as f32 * 36.0);
        if d == 17 {
            screen.rect(dx + cell / 2.0 - 15.0, dy, 30.0, 30.0, 15.0, BLUE);
        }
        screen.text_in(
            dx,
            dy + 6.5,
            cell,
            Align::Center,
            &d.to_string(),
            13.0,
            400.0,
            if d == 17 { 0xffffff } else { INK },
        );
    }
    let e = std::mem::replace(&mut screen.out, el());
    p.put(e);
}

fn charts(p: &mut Pen, after: bool) {
    let (a, b) = if after {
        (0xd9722e, 0x7a4fc0)
    } else {
        (0x275d8c, 0x79b8d1)
    };
    p.text(28.0, 24.0, "Revenue by plan", 19.0, 650.0, INK);
    for (x, c, t) in [(556.0, a, "Business"), (652.0, b, "Starter")] {
        p.rect(x, 33.0, 11.0, 11.0, 3.0, c);
        p.text(x + 18.0, 30.0, t, 12.5, 400.0, INK);
    }
    p.text(744.0, 30.0, "Last 8 months", 12.5, 400.0, MUTED);
    for i in 0..5 {
        let y = 88.0 + i as f32 * 68.0;
        p.rect(66.0, y, 786.0, 1.0, 0.0, RULE);
        p.text_in(
            20.0,
            y - 8.0,
            36.0,
            Align::End,
            ["$80k", "$60k", "$40k", "$20k", "$0"][i],
            11.0,
            400.0,
            MUTED,
        );
    }
    let v = [
        (92.0, 58.0),
        (118.0, 66.0),
        (109.0, 81.0),
        (146.0, 88.0),
        (172.0, 96.0),
        (163.0, 120.0),
        (205.0, 131.0),
        (238.0, 142.0),
    ];
    for (i, (h1, h2)) in v.iter().enumerate() {
        let x = 90.0 + i as f32 * 96.0;
        p.rect(x, 360.0 - h1, 30.0, *h1, 3.0, a);
        p.rect(x + 34.0, 360.0 - h2, 30.0, *h2, 3.0, b);
        p.text_in(
            x,
            372.0,
            64.0,
            Align::Center,
            ["May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][i],
            11.5,
            400.0,
            MUTED,
        );
    }
}
