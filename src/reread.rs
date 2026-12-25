//! A second pass over the code of a pull request: what is in it now that wasn't when it was last
//! looked at. The two are compared by the lines each one changes, so a branch that was rebased or
//! brought up to date shows nothing it already had. Nothing here asks GitHub.

use crate::github::{Pull, private};
use crate::inbox::{keep, read};
use rune_kit::diff::{DiffOptions, FileDiff, FileStatus, LineKind, Side, parse};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::io;
use std::path::{Path, PathBuf};

/// Lines shown around each new one.
const AROUND: usize = 3;

/// The code of a pull request as someone saw it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Code {
    repo: String,
    number: u32,
    /// The commit it was at.
    pub head: String,
    /// There were no more files than the ones here.
    whole: bool,
    /// The lines each file changes, as [`changed`] writes them. Empty if GitHub gave none, which
    /// is what it does with binary and very large files.
    files: HashMap<String, String>,
}

/// What is new in the code since then.
pub struct New {
    pub added: usize,
    pub removed: usize,
    /// Lines that were changed then and aren't now.
    pub gone: usize,
    /// Only the parts with something new.
    pub files: Vec<FileDiff>,
}

/// What a file changes, one line each, with its sign.
fn changed(f: &FileDiff) -> String {
    let mut all = String::new();
    for l in f.hunks.iter().flat_map(|h| &h.lines).filter(|l| l.kind != LineKind::Context) {
        all.push(if l.kind == LineKind::Added { '+' } else { '-' });
        // Any of these would make the comparison see another number of lines, or a binary file.
        all.extend(l.text.chars().map(|c| if matches!(c, '\r' | '\n' | '\0') { ' ' } else { c }));
        all.push('\n');
    }
    all
}

impl Code {
    pub fn new(p: &Pull, head: &str, files: &[FileDiff]) -> Code {
        Code {
            repo: p.repo.clone(),
            number: p.number,
            head: head.into(),
            whole: p.files as usize <= files.len(),
            files: files.iter().map(|f| (f.path().to_owned(), changed(f))).collect(),
        }
    }

    fn file(root: &Path, p: &Pull) -> PathBuf {
        p.file(&root.join("github")).with_extension("code")
    }

    pub fn load(root: &Path, p: &Pull) -> Option<Code> {
        read(&Self::file(root, p)).filter(|c: &Code| (c.number, &c.repo) == (p.number, &p.repo))
    }

    pub fn save(&self, root: &Path, p: &Pull) -> io::Result<()> {
        let at = Self::file(root, p);
        let (Some(dir), Some(name)) = (at.parent(), at.file_name().and_then(|n| n.to_str())) else { return Ok(()) };
        private(dir)?;
        keep(dir, name, self)
    }

    /// What `now` has that this doesn't. Nothing if either one is missing files: what isn't here
    /// can't be told from what is new.
    pub fn to(&self, now: &Code, files: &[FileDiff]) -> Option<New> {
        if !self.whole || !now.whole {
            return None;
        }
        let mut new = New { added: 0, removed: 0, gone: 0, files: Vec::new() };
        for (path, was) in &self.files {
            if !now.files.contains_key(path) {
                new.gone += was.lines().count();
            }
        }
        for f in files {
            let is = now.files.get(f.path()).map_or("", String::as_str);
            let was = self.files.get(f.path()).map(String::as_str);
            let shown = match was {
                // There is no telling what is new in it, so it stays in sight.
                _ if is.is_empty() => f.clone(),
                None | Some("") => {
                    new.added += f.additions();
                    new.removed += f.deletions();
                    f.clone()
                }
                Some(was) => {
                    let d = FileDiff::from_texts_with("", was, is, DiffOptions::new().context(0));
                    new.gone += d.deletions();
                    let fresh: HashSet<usize> = d.hunks.iter().flat_map(|h| &h.lines).filter(|l| l.kind == LineKind::Added).filter_map(|l| Some(l.new? as usize - 1)).collect();
                    if fresh.is_empty() {
                        continue;
                    }
                    let (shown, added, removed) = only(f, &fresh);
                    new.added += added;
                    new.removed += removed;
                    shown
                }
            };
            new.files.push(shown);
        }
        Some(new)
    }
}

/// The parts of `f` around its `fresh` changed lines, counted from 0, and how many of those are
/// added and removed. The rest of what it changes was seen, so it is drawn as the code around
/// them: the lines numbered as old are those of this file without what is new.
fn only(f: &FileDiff, fresh: &HashSet<usize>) -> (FileDiff, usize, usize) {
    let (mut added, mut removed, mut nth) = (0, 0, 0);
    let mut patch = String::from("diff --git a/x b/x\n--- a/x\n+++ b/x\n");
    for h in &f.hunks {
        // Each line with its sign, and where both sides are when it comes.
        let mut lines: Vec<(char, &str, bool, usize, usize)> = Vec::new();
        let mut at = h.first(Side::New) as usize;
        for l in &h.lines {
            let new = l.kind != LineKind::Context && fresh.contains(&nth);
            nth += usize::from(l.kind != LineKind::Context);
            let sign = match l.kind {
                LineKind::Removed if !new => continue,
                LineKind::Removed => '-',
                LineKind::Added if new => '+',
                _ => ' ',
            };
            lines.push((sign, &l.text, l.no_newline, (at + removed).saturating_sub(added), at));
            added += usize::from(sign == '+');
            removed += usize::from(sign == '-');
            at += usize::from(sign != '-');
        }
        let near = |i: usize| lines[i.saturating_sub(AROUND)..(i + AROUND + 1).min(lines.len())].iter().any(|l| l.0 != ' ');
        let mut i = 0;
        while i < lines.len() {
            let from = i;
            while i < lines.len() && near(i) {
                i += 1;
            }
            let part = &lines[from..i];
            let Some(&(.., old, new)) = part.first() else {
                i += 1;
                continue;
            };
            let (olds, news) = (part.iter().filter(|l| l.0 != '+').count(), part.iter().filter(|l| l.0 != '-').count());
            // A side without lines is said to start at the one before.
            let start = |n: usize, count: usize| if count == 0 { n.saturating_sub(1) } else { n };
            let section = if from == 0 { h.section.as_str() } else { "" };
            let _ = writeln!(patch, "@@ -{},{olds} +{},{news} @@ {section}", start(old, olds), start(new, news));
            for (sign, text, ends, ..) in part {
                let _ = writeln!(patch, "{sign}{text}");
                if *ends {
                    patch.push_str("\\ No newline at end of file\n");
                }
            }
        }
    }
    let mut shown = f.clone();
    shown.hunks = parse(&patch).into_iter().next().map(|p| p.hunks).unwrap_or_default();
    if shown.status == FileStatus::Added {
        // It was there the last time.
        (shown.status, shown.old_path) = (FileStatus::Modified, shown.new_path.clone());
    }
    (shown, added, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diff(path: &str, old: &str, new: &str) -> FileDiff {
        // Without the whole texts, as they come from GitHub.
        FileDiff::from_texts(path, old, new).into_patch_only()
    }

    fn code(files: &[FileDiff]) -> Code {
        Code { repo: String::new(), number: 1, head: String::new(), whole: true, files: files.iter().map(|f| (f.path().to_owned(), changed(f))).collect() }
    }

    fn compare(was: &[FileDiff], is: &[FileDiff]) -> New {
        code(was).to(&code(is), is).unwrap()
    }

    fn numbers(n: u32, change: impl Fn(u32) -> Option<String>) -> String {
        (1..=n).filter_map(|i| change(i).or_else(|| Some(format!("{i}")))).filter(|l| l != "-").map(|l| l + "\n").collect()
    }

    #[test]
    fn only_what_is_new_is_left_and_the_rest_is_around_it() {
        let base = numbers(60, |_| None);
        let first = numbers(60, |i| (i == 10).then(|| "ten".into()));
        let second = numbers(60, |i| match i {
            10 => Some("ten".into()),
            12 => Some("-".into()),
            40 => Some("40\nforty and a half".into()),
            _ => None,
        });
        let n = compare(&[diff("a", &base, &first)], &[diff("a", &base, &second)]);
        assert_eq!((n.added, n.removed, n.gone), (1, 1, 0));
        let h = &n.files[0].hunks;
        assert_eq!(h.len(), 2);
        // The same it would say between the code that was seen and the code there is.
        let real = FileDiff::from_texts("a", &first, &second);
        for (h, real) in h.iter().zip(&real.hunks) {
            assert_eq!((h.old_start, h.old_count, h.new_start, h.new_count), (real.old_start, real.old_count, real.new_start, real.new_count));
            assert_eq!(h.lines, real.lines);
        }
    }

    #[test]
    fn a_base_that_moved_brings_nothing_new() {
        let base = numbers(60, |_| None);
        let change = |i| (i == 30).then(|| "thirty".to_owned());
        let moved = |s: &str| format!("more\nabove\n{s}");
        let n = compare(&[diff("a", &base, &numbers(60, change))], &[diff("a", &moved(&base), &moved(&numbers(60, change)))]);
        assert_eq!((n.added, n.removed, n.gone, n.files.len()), (0, 0, 0, 0));
    }

    #[test]
    fn files_that_came_and_went_count_whole() {
        let n = compare(&[diff("a", "1\n", "2\n"), diff("b", "", "x\ny\n")], &[diff("a", "1\n", "2\n"), diff("c", "", "z\n")]);
        assert_eq!((n.added, n.removed, n.gone), (1, 0, 2));
        assert_eq!(n.files.iter().map(FileDiff::path).collect::<Vec<_>>(), ["c"]);
    }

    #[test]
    fn what_cannot_be_told_is_not_said() {
        let (some, none) = (diff("a", "1\n", "2\n"), diff("a", "", ""));
        // GitHub gave no lines for it this time: it stays in sight and counts for nothing.
        let n = compare(std::slice::from_ref(&some), std::slice::from_ref(&none));
        assert_eq!((n.added, n.removed, n.gone, n.files.len()), (0, 0, 0, 1));
        // There are more files than were read.
        let cut = Code { whole: false, ..code(std::slice::from_ref(&some)) };
        assert!(code(&[]).to(&cut, std::slice::from_ref(&some)).is_none() && cut.to(&code(&[]), &[]).is_none());
    }

    #[test]
    fn odd_characters_and_a_missing_last_break_do_not_move_the_lines() {
        let n = compare(&[diff("a", "", "x\u{c}y\r\nb\n")], &[diff("a", "", "x\u{c}y\r\nb\nc")]);
        assert_eq!((n.added, n.removed, n.gone), (1, 0, 0));
        let last = n.files[0].hunks[0].lines.last().unwrap();
        assert_eq!((last.text.as_str(), last.no_newline), ("c", true));
    }
}
