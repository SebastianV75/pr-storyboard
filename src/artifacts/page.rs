//! Finds the pictures in a published page, and what the page says each one is.
//!
//! Whoever opened the pull request wrote the page, so it is only read: nothing in it runs, nothing
//! it points at is opened, and reading it takes time in proportion to its length whatever it holds.

use super::label::{Say, clean, say};

#[cfg(test)]
std::thread_local! {
    static WORK: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, u64::MAX)) };
}

#[cfg(test)]
fn step(n: usize) {
    WORK.with(|w| {
        let (done, limit) = w.get();
        let next = done.saturating_add(n as u64);
        w.set((next, limit));
        assert!(next <= limit, "work exceeded limit: {next} > {limit}");
    });
}

#[cfg(not(test))]
#[inline(always)]
fn step(_: usize) {}

#[cfg(test)]
pub(super) fn work(limit: u64, run: impl FnOnce()) -> u64 {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            WORK.with(|w| w.set((0, u64::MAX)));
        }
    }
    let _reset = Reset;
    WORK.with(|w| w.set((0, limit)));
    run();
    WORK.with(|w| w.get().0)
}

/// The most pictures taken from one page, the most it can name in all, and the most elements kept
/// open at once.
const PICTURES: usize = 60;
const NAMED: usize = 240;
const DEEP: usize = 200;
/// The most of its words that are kept, in bytes.
const WORDS: usize = 2_000;
/// A label is at most this long, in characters. Anything longer is a paragraph.
const LABEL: usize = 80;

/// A picture of the page, and what the page says about it.
#[derive(Debug, Default)]
pub struct Shot<'a> {
    /// The image, still as text. Nothing if it can't be shown: it still has its place, or the ones
    /// around it would look like they go together.
    pub data: Option<&'a str>,
    /// The words that name it, the closest first: its caption, its description, what is over it.
    pub names: Vec<String>,
    /// Words over its side, that say what it is of.
    pub over: String,
    /// The heading it is under, and which part of the page that is.
    pub heading: String,
    pub part: usize,
    /// Whether it comes from a script.
    pub code: bool,
}

impl Shot<'_> {
    /// Which side of a change the page says it is. Nothing if it doesn't say, or says two things.
    pub fn side(&self) -> Option<bool> {
        let mut side = None;
        for name in &self.names {
            match (say(name), side) {
                (Say::Both, _) => return None,
                (Say::Side(new, _), Some(old)) if new != old => return None,
                (Say::Side(new, _), _) => side = Some(new),
                (Say::Nothing, _) => {}
            }
        }
        side
    }
}

#[derive(Debug, Default)]
pub struct Page<'a> {
    pub shots: Vec<Shot<'a>>,
    /// Pictures that are somewhere else. They are never asked for.
    pub elsewhere: u32,
    /// Pictures in the page that are of a kind that isn't shown, or too many.
    pub odd: u32,
    /// How it starts, as plain words.
    pub words: String,
    /// It names more pictures than were looked at, so its last part is not whole.
    pub cut: bool,
}

enum Piece<'a> {
    Text(&'a str),
    Open { name: &'a str, attrs: &'a str, alone: bool },
    Close(&'a str),
    /// What is inside a `script`.
    Script(&'a str),
}

struct Pieces<'a> {
    rest: &'a str,
    /// The element whose inside is not markup.
    raw: Option<&'static str>,
}

/// Where `</name` starts. Looks at each byte once.
fn close_of(s: &str, name: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = s[from..].find("</") {
        let at = from + i;
        step(i + 2);
        if s.as_bytes().get(at + 2..at + 2 + name.len()).is_some_and(|n| n.eq_ignore_ascii_case(name.as_bytes())) {
            return Some(at);
        }
        from = at + 2;
    }
    step(s.len() - from);
    None
}

/// Where the tag that starts at the beginning of `s` ends: a `>` that is not in quotes.
fn end_of_tag(s: &str) -> usize {
    let mut quote = None;
    let mut value = false;
    for (i, b) in s.bytes().enumerate() {
        match (quote, b) {
            (Some(q), b) if q == b => quote = None,
            (Some(_), _) => {}
            // Quotes only count where a value starts.
            (None, b'"' | b'\'') if value => (quote, value) = (Some(b), false),
            (None, b'>') => {
                step(i + 1);
                return i;
            }
            (None, b'=') => value = true,
            (None, b) if b.is_ascii_whitespace() => {}
            (None, _) => value = false,
        }
    }
    step(s.len());
    s.len()
}

impl<'a> Iterator for Pieces<'a> {
    type Item = Piece<'a>;

    fn next(&mut self) -> Option<Piece<'a>> {
        loop {
            if let Some(name) = self.raw.take() {
                let end = close_of(self.rest, name).unwrap_or(self.rest.len());
                let (inside, rest) = self.rest.split_at(end);
                self.rest = rest;
                if name == "script" {
                    return Some(Piece::Script(inside));
                }
            }
            if self.rest.is_empty() {
                return None;
            }
            let Some(after) = self.rest.strip_prefix('<') else {
                let end = self.rest.find('<').unwrap_or(self.rest.len());
                step(end);
                let (text, rest) = self.rest.split_at(end);
                self.rest = rest;
                return Some(Piece::Text(text));
            };
            if let Some(note) = after.strip_prefix("!--") {
                let end = note.find("-->");
                step(end.map_or(note.len(), |i| i + 3));
                self.rest = end.map_or("", |i| &note[i + 3..]);
                continue;
            }
            let (closes, tag) = after.strip_prefix('/').map_or((false, after), |t| (true, t));
            if !tag.starts_with(|c: char| c.is_ascii_alphabetic()) {
                if after.starts_with(['!', '?', '/']) {
                    let end = after.find('>');
                    step(end.map_or(after.len(), |i| i + 1));
                    self.rest = end.map_or("", |i| &after[i + 1..]);
                    continue;
                }
                // Only a sign.
                step(1);
                self.rest = after;
                return Some(Piece::Text("<"));
            }
            let end = end_of_tag(tag);
            let whole = &tag[..end];
            self.rest = tag.get(end + 1..).unwrap_or("");
            let cut = whole.find(|c: char| c.is_ascii_whitespace() || c == '/').unwrap_or(whole.len());
            step(cut);
            let (name, attrs) = whole.split_at(cut);
            if closes {
                return Some(Piece::Close(name));
            }
            self.raw = ["script", "style", "title", "textarea", "iframe", "noembed", "noframes", "xmp"].into_iter().find(|r| r.eq_ignore_ascii_case(name));
            return Some(Piece::Open { name, attrs, alone: attrs.ends_with('/') });
        }
    }
}

/// The value of an attribute, as it is written.
fn attr<'a>(attrs: &'a str, want: &str) -> Option<&'a str> {
    let mut rest = attrs;
    loop {
        let before = rest.len();
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        if rest.is_empty() {
            step(before);
            return None;
        }
        let end = rest.bytes().skip(1).position(|b| b == b'=' || b == b'/' || b.is_ascii_whitespace()).map_or(rest.len(), |i| i + 1);
        // A name starts where it can: what is not text in this place is stepped over whole.
        let (name, after) = rest.split_at(end);
        let after = after.trim_start();
        let value = if let Some(v) = after.strip_prefix('=') {
            let v = v.trim_start();
            let (value, left) = match v.bytes().next() {
                Some(q @ (b'"' | b'\'')) => v[1..].split_once(q as char).unwrap_or((&v[1..], "")),
                _ => v.split_at(v.find(|c: char| c.is_ascii_whitespace()).unwrap_or(v.len())),
            };
            rest = left;
            value
        } else {
            rest = after;
            ""
        };
        step(1 + before - rest.len());
        if name.eq_ignore_ascii_case(want) {
            return Some(value);
        }
    }
}

/// Text as it reads, without the codes for signs.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        step(i + 1);
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        // No code is longer than this.
        let mut scanned = 0;
        let code = rest.bytes().take(10).inspect(|_| scanned += 1).position(|b| b == b';').map(|e| &rest[..e]);
        step(scanned);
        let sign = code.and_then(|c| match c {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "middot" => Some('·'),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "rarr" => Some('→'),
            "hellip" => Some('…'),
            "aacute" => Some('á'),
            "eacute" => Some('é'),
            "iacute" => Some('í'),
            "oacute" => Some('ó'),
            "uacute" => Some('ú'),
            "ntilde" => Some('ñ'),
            c => {
                let n = c.strip_prefix('#')?;
                let n = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
                n.and_then(char::from_u32)
            }
        });
        match (sign, code) {
            (Some(sign), Some(code)) => {
                out.push(sign);
                rest = &rest[code.len() + 1..];
            }
            _ => out.push('&'),
        }
    }
    step(rest.len());
    out.push_str(rest);
    out
}

/// The start of `s`, at most `most` bytes long.
fn start(s: &str, most: usize) -> &str {
    let mut end = most.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// The start of the text of a `data:` image this app can draw, and whether `s` is a `data:` one at all.
fn inside(s: &str) -> (Option<&str>, bool) {
    let raw_len = s.len();
    let s = s.trim_start();
    step(raw_len - s.len());
    let Some(d) = s.get(..5).filter(|p| p.eq_ignore_ascii_case("data:")).map(|_| &s[5..]) else { return (None, false) };
    // What kind it is comes first, and is short.
    let mut scanned = 0;
    let Some(comma) = d.bytes().take(120).inspect(|_| scanned += 1).position(|b| b == b',') else {
        step(scanned);
        return (None, true);
    };
    step(scanned);
    let kind = d[..comma].to_ascii_lowercase();
    let fine = ["image/png", "image/jpeg", "image/jpg", "image/webp"].iter().any(|k| kind.strip_prefix(k).is_some_and(|r| r.starts_with(';'))) && kind.ends_with(";base64");
    (fine.then(|| &d[comma + 1..]), true)
}

#[derive(Default)]
struct Frame<'a> {
    name: &'a str,
    /// The words in it since the last picture, one block on each line. Too many are not a label.
    text: String,
    /// The pictures directly under those words, and whether one came before any words.
    named: Vec<(usize, String)>,
    bare: bool,
    pictures: bool,
    /// Whether the first picture is under words that say no side.
    vague: bool,
    /// Which picture came first in it.
    from: usize,
    caption: Option<String>,
}

struct Reader<'a> {
    page: Page<'a>,
    open: Vec<Frame<'a>>,
    heading: String,
    part: usize,
    /// How many more pictures there is room for.
    room: usize,
}

const VOID: &[&str] = &["img", "br", "hr", "input", "meta", "link", "source", "wbr", "area", "col", "embed", "track", "param", "base"];
/// These end where another one starts.
const LONE: &[&str] = &["p", "li", "td", "th", "tr", "dt", "dd", "option"];
const BLOCKS: &[&str] = &[
    "p", "li", "td", "th", "tr", "dt", "dd", "div", "section", "article", "header", "footer", "main", "figure", "figcaption", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "table", "pre", "blockquote", "summary", "details", "br", "hr",
];

fn one_of(name: &str, all: &[&str]) -> bool {
    all.iter().any(|a| a.eq_ignore_ascii_case(name))
}

fn heads(name: &str) -> bool {
    one_of(name, &["h1", "h2", "h3", "h4", "h5", "h6"])
}

impl<'a> Reader<'a> {
    fn text(&mut self, raw: &str) {
        step(raw.len());
        if raw.trim().is_empty() {
            if let Some(f) = self.open.last_mut().filter(|f| !f.text.is_empty() && f.text.len() < LABEL * 4) {
                f.text.push(' ');
            }
            if !self.page.words.is_empty() && !self.page.words.ends_with(['\n', ' ']) {
                self.page.words.push(' ');
            }
            return;
        }
        let said = plain(start(raw, WORDS));
        if self.page.words.len() < WORDS {
            for (i, w) in said.split_whitespace().enumerate() {
                if (i > 0 || said.starts_with(char::is_whitespace)) && !self.page.words.is_empty() && !self.page.words.ends_with(['\n', ' ']) {
                    self.page.words.push(' ');
                }
                self.page.words.push_str(w);
            }
            if said.ends_with(char::is_whitespace) {
                self.page.words.push(' ');
            }
        }
        if let Some(f) = self.open.last_mut().filter(|f| f.text.len() < LABEL * 4) {
            // A line here is a block, not how the page is written.
            f.text.push_str(&start(&said, LABEL * 4).replace(['\n', '\r'], " "));
        }
    }

    fn line(&mut self) {
        let w = &mut self.page.words;
        w.truncate(w.trim_end_matches(' ').len());
        if !w.is_empty() && !w.ends_with('\n') && w.len() < WORDS {
            w.push('\n');
        }
    }

    fn start(&mut self, name: &'a str, attrs: &'a str, alone: bool) {
        if one_of(name, BLOCKS) {
            self.line();
            self.split();
        }
        if one_of(name, &["video", "canvas", "object", "embed", "iframe"]) {
            // Something is seen there, and it isn't known what.
            self.picture("", None);
        } else if !one_of(name, &["body", "img"]) && attr(attrs, "style").is_some_and(|s| {
            step(s.len());
            s.contains("url(")
        }) {
            // A picture too, behind whatever is in it.
            self.picture("", None);
        }
        if name.eq_ignore_ascii_case("img") {
            return self.picture(attr(attrs, "src").unwrap_or_default(), attr(attrs, "alt"));
        }
        if alone || one_of(name, VOID) {
            return;
        }
        if one_of(name, LONE) && self.open.last().is_some_and(|f| f.name.eq_ignore_ascii_case(name)) {
            self.end();
        }
        // Whatever is deeper than this counts as being here.
        if self.open.len() < DEEP {
            self.open.push(Frame { name, from: self.page.shots.len(), ..Frame::default() });
        }
    }

    fn picture(&mut self, src: &'a str, alt: Option<&str>) {
        let (data, here) = inside(src);
        let data = data.filter(|_| self.room > 0);
        self.room -= data.is_some() as usize;
        if data.is_none() {
            *(if here { &mut self.page.odd } else { &mut self.page.elsewhere }) += !src.trim().is_empty() as u32;
        }
        if self.page.shots.len() == NAMED {
            self.page.cut = true;
            return;
        }
        let (at, gone) = (self.page.shots.len(), data.is_none());
        let names = alt.map(|a| clean(&plain(start(a, LABEL * 8)), LABEL * 2)).filter(|a| !a.is_empty()).into_iter().collect();
        self.page.shots.push(Shot { data, names, over: String::new(), heading: self.heading.clone(), part: self.part, code: false });
        // The words over it, in whatever it is wrapped in.
        let mut over = Vec::new();
        let mut named = false;
        for f in self.open.iter_mut().rev() {
            step(1 + f.text.len());
            f.pictures = true;
            if named {
                // Too far to name it, but it can say what it is of.
                if !f.text.is_empty() {
                    over.push(clean(&f.text, LABEL * 4));
                    f.text.clear();
                }
                continue;
            }
            let mut said = clean(&f.text, usize::MAX);
            let first = !f.bare && !f.vague && f.named.is_empty();
            // Nothing before the first one can be about another, so what is right over it is its name.
            if let Some(near) = f.text.lines().rev().map(|l| clean(l, usize::MAX)).find(|l| !l.is_empty()).filter(|l| first && matches!(say(l), Say::Side(..))) {
                over.push(clean(said.strip_suffix(near.as_str()).unwrap_or(&said), LABEL * 4));
                said = near;
            }
            f.text.clear();
            if said.is_empty() {
                // One that isn't shown says nothing about how the ones before it are named.
                f.bare |= first || !gone;
                named = one_of(f.name, &["figure", "td", "th", "li"]);
                continue;
            }
            let short = said.chars().count() <= LABEL;
            let side = short && matches!(say(&said), Say::Side(..));
            f.vague |= first && !side;
            if !side {
                over.push(clean(&said, LABEL * 4));
            }
            if short {
                f.named.push((at, said));
            }
            named = true;
        }
        over.retain(|o| !o.is_empty());
        self.page.shots[at].over = over.join(" ");
    }

    fn close(&mut self, name: &str) {
        if one_of(name, BLOCKS) {
            self.line();
        }
        if let Some(i) = self.open.iter().rposition(|f| f.name.eq_ignore_ascii_case(name)) {
            step(self.open.len() - i);
            while self.open.len() > i {
                self.end();
            }
        } else {
            step(self.open.len());
        }
    }

    /// Starts another block in the words of what is open.
    fn split(&mut self) {
        if let Some(f) = self.open.last_mut().filter(|f| !f.text.is_empty() && !f.text.ends_with('\n')) {
            f.text.push('\n');
        }
    }

    /// Gives the pictures of an element the words over them, if that is where they are named.
    fn name(&mut self, f: &mut Frame) {
        step(1 + f.text.len() + f.named.len());
        let sided = |s: &str| s.chars().count() <= LABEL && !matches!(say(s), Say::Nothing);
        let next = f.text.lines().map(|l| clean(l, usize::MAX)).find(|l| !l.is_empty()).unwrap_or_default();
        // A side under the last picture, or none over the first one and one over another: the words
        // could be under the picture they are about, and then every one of them is about another.
        let under = f.bare || sided(&next) || f.vague && f.named.iter().any(|(_, n)| sided(n));
        for (at, name) in std::mem::take(&mut f.named) {
            if !under {
                self.page.shots[at].names.push(name);
            }
        }
        (f.bare, f.vague) = (false, false);
    }

    /// Closes the last element, and works out what its words name.
    fn end(&mut self) {
        let Some(mut f) = self.open.pop() else { return };
        let said = clean(&f.text, usize::MAX);
        self.name(&mut f);
        let head = heads(f.name) && !said.is_empty() && matches!(say(&said), Say::Nothing | Say::Both);
        if let Some(caption) = f.caption.filter(|c| !c.is_empty()) {
            if self.page.shots.len() == f.from && !matches!(say(&caption), Say::Nothing) {
                // It names something that isn't a picture here, like a drawing.
                self.picture("", None);
            }
            step(self.page.shots.len() - f.from);
            for s in &mut self.page.shots[f.from..] {
                s.names.insert(0, caption.clone());
            }
        }
        if head {
            self.heading = clean(&said, LABEL);
            self.part += 1;
            // What is over it is about what was before, and it names all that follows, not a picture.
            step(self.open.len());
            for i in 0..self.open.len() {
                let f = &self.open[i];
                if !f.text.is_empty() || !f.named.is_empty() || f.bare || f.vague {
                    let mut over = std::mem::take(&mut self.open[i]);
                    self.name(&mut over);
                    over.text.clear();
                    self.open[i] = over;
                }
            }
            if !f.pictures {
                return;
            }
        }
        let Some(over) = self.open.last_mut() else { return };
        if f.name.eq_ignore_ascii_case("figcaption") {
            step(self.open.len());
            if let Some(fig) = self.open.iter_mut().rev().find(|f| f.name.eq_ignore_ascii_case("figure")) {
                fig.caption = Some(clean(&said, LABEL * 2));
            }
        } else if f.pictures {
            // Its words are about its own pictures.
            over.text.clear();
        } else if over.text.len() < LABEL * 4 {
            let block = one_of(f.name, BLOCKS);
            if block && !over.text.ends_with('\n') {
                over.text.push('\n');
            } else {
                over.text.push(' ');
            }
            over.text.push_str(start(&f.text, LABEL * 4));
            if block {
                over.text.push('\n');
            }
        }
    }

    /// Reports keep their pictures as data. The name each one has there is all that is known of it.
    fn script(&mut self, code: &'a str) {
        const MARK: &str = "data:image/";
        let (mut from, mut last) = (0, 0);
        while let Some(i) = code[from..].find(MARK) {
            let at = from + i;
            let end = code[at..].bytes().position(|b| matches!(b, b'"' | b'\'' | b'`' | b')') || b.is_ascii_whitespace()).map_or(code.len(), |e| at + e);
            step(i + MARK.len() + (end - at) + (at - last));
            // Each object is a part of its own: a "before" of one is not that of another.
            self.part += (last == 0 || code[last..at].contains(['{', '}'])) as usize;
            let data = inside(&code[at..end]).0.filter(|_| self.room > 0);
            self.room -= data.is_some() as usize;
            self.page.odd += data.is_none() as u32;
            if self.page.shots.len() < NAMED {
                let names = key(&code[..at]).into_iter().collect();
                self.page.shots.push(Shot { data, names, over: String::new(), heading: String::new(), part: self.part, code: true });
            } else {
                self.page.cut = true;
            }
            from = end.max(at + MARK.len());
            last = from;
        }
        step(code.len() - from);
        self.part += (last > 0) as usize;
    }
}

/// The name a value has in code that ends right where the value starts: `"before-en": "`.
fn key(code: &str) -> Option<String> {
    let mut from = code.len().saturating_sub(100);
    while !code.is_char_boundary(from) {
        from += 1;
    }
    let near = code[from..].strip_suffix(['"', '\'', '`'])?.trim_end().strip_suffix(':')?.trim_end();
    let name = match near.strip_suffix(['"', '\'']) {
        Some(n) => &n[n.rfind(['"', '\''])? + 1..],
        None => &near[near.rfind(|c: char| !c.is_alphanumeric() && c != '_' && c != '$').map_or(0, |i| i + near[i..].chars().next().map_or(1, char::len_utf8))..],
    };
    // These say that it is a picture, not of what.
    const PLAIN: &[&str] = &["src", "href", "url", "data", "img", "image", "png", "uri", "content"];
    Some(clean(name, LABEL)).filter(|n| !n.is_empty() && !PLAIN.contains(&n.to_lowercase().as_str()))
}

/// Reads an HTML page.
pub fn html(body: &str) -> Page<'_> {
    let mut r = Reader { page: Page::default(), open: vec![Frame::default()], heading: String::new(), part: 0, room: PICTURES };
    for p in (Pieces { rest: body, raw: None }) {
        match p {
            Piece::Text(t) => r.text(t),
            Piece::Open { name, attrs, alone } => r.start(name, attrs, alone),
            Piece::Close(name) => r.close(name),
            Piece::Script(code) => r.script(code),
        }
    }
    while !r.open.is_empty() {
        r.end();
    }
    let mut page = r.page;
    for s in &mut page.shots {
        // The lines of a table are not a name.
        s.names.iter_mut().for_each(|n| *n = n.trim_matches(['|', ' ']).to_owned());
        s.names.retain(|n| n.chars().any(char::is_alphanumeric));
    }
    page.words = page.words.lines().map(|l| clean(l, 400)).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    page
}

/// Writes Markdown as the little HTML that matters here: headings, pictures and lines.
pub fn markdown(body: &str) -> String {
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    // What is written around each line could make far more of a hostile text than there was.
    let most = body.len() * 2 + (1 << 20);
    let mut out = String::with_capacity(body.len() + body.len() / 8);
    let mut fence = None;
    for line in body.lines() {
        step(line.len().max(1));
        let l = line.trim_start();
        if l.is_empty() {
            continue;
        }
        if out.len() > most {
            break;
        }
        let mark = ["```", "~~~"].into_iter().find(|m| l.starts_with(m));
        if mark.is_some() && (fence.is_none() || fence == mark) {
            fence = if fence.is_some() { None } else { mark };
            continue;
        }
        if fence.is_some() {
            out.push_str("<p>");
            out.push_str(&safe(start(line, WORDS)));
            out.push_str("</p>\n");
            continue;
        }
        let level = l.bytes().take_while(|b| *b == b'#').count();
        let head = (1..=6).contains(&level) && l[level..].starts_with([' ', '\t']);
        out.push_str(if head { "<h2>" } else { "<div>" });
        let mut rest = if head { l[level..].trim() } else { line };
        while let Some(i) = rest.find("![").filter(|_| out.len() <= most) {
            step(i + 2);
            let after = &rest[i + 2..];
            // A description this long is not one, and looking further would take forever on a hostile line.
            let near = start(after, LABEL * 8);
            let mut deep = 1;
            let mut scanned = 0;
            let end = near.bytes().inspect(|_| scanned += 1).position(|b| {
                deep += (b == b'[') as i32 - (b == b']') as i32;
                deep == 0
            });
            step(scanned);
            let Some(alt) = end else {
                out.push_str(&rest[..i + 2]);
                rest = after;
                continue;
            };
            let Some(src) = after[alt + 1..].strip_prefix('(') else {
                // Its address is somewhere else in the text. It isn't looked up, but it has its place.
                out.push_str(&rest[..i]);
                out.push_str(&format!("<img alt=\"{}\" src=\"#\">", safe(&near[..alt])));
                rest = &after[alt + 1..];
                if rest.starts_with('[') {
                    let near_ref = start(rest, LABEL * 8);
                    let end = near_ref.find(']');
                    step(end.map_or(near_ref.len(), |e| e + 1));
                    if let Some(end) = end {
                        rest = &rest[end + 1..];
                    }
                }
                continue;
            };
            let end = src.find(')');
            step(end.map_or(src.len(), |e| e + 1));
            let Some(end) = end else { break };
            out.push_str(&rest[..i]);
            let link = src[..end].trim().trim_start_matches('<');
            let link = &link[..link.find([' ', '>']).unwrap_or(link.len())];
            // A picture has none of these signs in it, and any other address is never used.
            let link = if link.contains(['&', '<', '"']) { safe(start(link, WORDS)) } else { link.to_owned() };
            out.push_str(&format!("<img alt=\"{}\" src=\"{link}\">", safe(&near[..alt])));
            rest = &src[end + 1..];
        }
        out.push_str(rest);
        out.push_str(if head { "</h2>\n" } else { "</div>\n" });
    }
    out
}
