//! What the words next to a picture say about it. A side is only taken from words that can't mean
//! anything else: "After: the list" is one, and "Recovered after a reload" is not.

#[derive(Debug, PartialEq, Eq)]
pub enum Say {
    Nothing,
    /// One side of a change (`true` is after), and the rest of the words, to find the other side.
    Side(bool, String),
    /// Both words are in it: it is about a picture that already holds the two.
    Both,
}

const BEFORE: &[&str] = &["before", "antes"];
const AFTER: &[&str] = &["after", "después", "despues"];
/// What can follow the word without changing what it says.
const TAILS: &[&str] = &["the change", "this change", "the changes", "these changes", "this pr", "this pull request", "el cambio", "del cambio", "de este cambio", "de este pr"];

pub fn say(words: &str) -> Say {
    let low = words.to_lowercase();
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    let find = |all: &[&str]| {
        all.iter().flat_map(|w| low.match_indices(w)).find(|(i, w)| edge(low[..*i].chars().next_back()) && edge(low[i + w.len()..].chars().next())).map(|(i, w)| (i, i + w.len()))
    };
    let (new, (from, to)) = match (find(BEFORE), find(AFTER)) {
        (Some(_), Some(_)) => return Say::Both,
        (Some(at), None) => (false, at),
        (None, Some(at)) => (true, at),
        (None, None) => return Say::Nothing,
    };
    let sign = |c: char| c.is_ascii_punctuation() || "–—·•→".contains(c);
    let bare = |s: &str| {
        let out = s.trim_matches(|c: char| c.is_whitespace() || sign(c));
        // "Quotes (phone)" keeps the one that closes.
        let end = out.as_ptr() as usize - s.as_ptr() as usize + out.len();
        if out.matches('(').count() > out.matches(')').count() && s[end..].starts_with(')') { &s[end - out.len()..=end] } else { out }.to_owned()
    };
    let (head, tail) = (low[..from].trim(), low[to..].trim());
    let rest = if bare(head).is_empty() && (bare(tail).is_empty() || TAILS.contains(&bare(tail).as_str())) {
        String::new()
    } else if bare(head).is_empty() && tail.starts_with(sign) {
        bare(tail)
    } else if bare(tail).is_empty() && head.ends_with(sign) {
        bare(head)
    } else if head.ends_with([',', '(', '·', '—', '–', ':']) && tail.starts_with(['(', ')', ',', '·', '—', '–', ':']) {
        // "Home, before (phone)"
        format!("{} {}", bare(head), bare(tail))
    } else {
        return Say::Nothing;
    };
    Say::Side(new, rest)
}

/// A name without the side at its start or its end: "Quote detail before" is about the quote detail.
/// Only for pictures whose side is already known.
pub fn plain(name: &str) -> &str {
    let mut name = name.trim();
    for w in BEFORE.iter().chain(AFTER) {
        let cut = name.len().saturating_sub(w.len());
        if name.get(cut..).is_some_and(|e| e.eq_ignore_ascii_case(w)) && name[..cut].ends_with(' ') {
            name = name[..cut].trim_end();
        }
        if name.get(..w.len()).is_some_and(|e| e.eq_ignore_ascii_case(w)) && name[w.len()..].starts_with(' ') {
            name = name[w.len()..].trim_start();
        }
    }
    name
}

/// What can't be seen, and could hide or reorder the words around it.
pub fn hidden(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

/// Somebody else's words on one line, without what could hide or reorder them.
pub fn clean(s: &str, most: usize) -> String {
    let fine: String = s.chars().filter(|&c| !hidden(c)).map(|c| if c.is_control() { ' ' } else { c }).collect();
    let mut out = String::with_capacity(fine.len());
    for w in fine.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    let out = out.trim_matches(['*', '_', '`', ' ']);
    match out.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", out[..at].trim_end()),
        None => out.into(),
    }
}
