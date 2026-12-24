//! `twoup setup`: writes the instructions for agents in a project, in the file they read.
//!
//! The text goes between two marks, so running it again changes that part and nothing else, and it can
//! be taken out leaving the file as it was. Nothing is written before it is shown and accepted.

use crate::cli::GUIDE;
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const START: &str = "<!-- twoup:start - written by `twoup setup`, which replaces this part when run again -->";
/// The start mark is known by its beginning, so its explanation can change.
const OPEN: &str = "<!-- twoup:start";
const END: &str = "<!-- twoup:end -->";
/// The heading of the text that `twoup guide` prints, for those who pasted it by hand.
const HEADING: &str = "## Show visual changes in Twoup";
/// The texts of `twoup guide` that were handed out before, for those who pasted them. When `GUIDE`
/// changes after a release, the released one is added here.
const OLDER: [&str; 2] = [include_str!("guides/0.1.0.md"), include_str!("guides/before-0.2.0.md")];
const FILES: [&str; 3] = ["AGENTS.md", "CLAUDE.md", ".claude/CLAUDE.md"];
/// Temporary name of a file being written.
const PART: &str = "twoup-part";

#[derive(Default)]
struct Asked {
    undo: bool,
    yes: bool,
    file: Option<String>,
    folder: Option<PathBuf>,
}

/// What will be done to one file.
#[derive(Debug, PartialEq)]
struct Change {
    path: PathBuf,
    was: Option<String>,
    /// Nothing takes the file away: it only had what Twoup wrote.
    now: Option<String>,
}

/// Runs it from the folder `at`. `ask` shows a text and says whether the person accepted it, or
/// nothing if there is nobody to ask. Returns the exit code and the last thing to say.
pub fn run(args: &[String], at: &Path, ask: &mut dyn FnMut(&str) -> Option<bool>) -> Result<(i32, String), String> {
    let asked = parse(args)?;
    let at = asked.folder.as_ref().map_or_else(|| at.to_owned(), |f| at.join(f));
    let root = project(&at)?;
    let files = match &asked.file {
        Some(f) => vec![(f.clone(), !asked.undo)],
        // Whichever has them: the files may not be the ones there were when they were written.
        None if asked.undo => FILES.map(|f| (f.to_owned(), false)).into(),
        None => choose(&root),
    };
    let (mut changes, mut done, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
    for (f, put) in &files {
        match plan(&root, f, *put, &mut done) {
            Ok(c) => changes.extend(c),
            // One that is only looked at to clean it must not stop what can be done.
            Err(e) if !put && asked.file.is_none() => skipped.push(e),
            Err(e) => return Err(e),
        }
    }
    let place = place(&root);
    // They may still be in one of those, so it can't say there is nothing.
    if asked.undo && changes.is_empty() && !skipped.is_empty() {
        return Err(skipped.join("\ntwoup: "));
    }
    let skipped: String = skipped.iter().map(|e| format!("\nLeft alone: {e}.")).collect();
    if changes.is_empty() {
        let names = |put| files.iter().filter(|f| f.1 == put).map(|f| plain(&f.0)).collect::<Vec<_>>();
        return Ok((0, if asked.undo {
            let more = if asked.file.is_none() { " If they are in another file, name it with --file." } else { "" };
            format!("Nothing to take out: no instructions from twoup setup in {} of {place}.{more}", names(false).join(" or "))
        } else {
            format!("Already connected: {} in {place} is up to date.", names(true).join(" and "))
        } + &skipped));
    }
    let shown = changes.iter().map(|c| show(&root, c)).collect::<Vec<_>>().join("\n\n") + &skipped.replacen('\n', "\n\n", 1);
    if asked.yes {
        ask(&shown);
    } else {
        match ask(&format!("{shown}\n\nWrite this? [y/N] ")) {
            Some(true) => {}
            Some(false) => return Ok((2, "Nothing was written.".into())),
            None => return Ok((2, format!("{shown}\n\nNothing was written yet. Run it again with --yes to write it."))),
        }
    }
    let mut wrote: Vec<String> = Vec::new();
    for c in &changes {
        let name = inside(&root, &c.path);
        write(c).map_err(|e| match &wrote[..] {
            [] => format!("{name}: {e}"),
            some => format!("{name}: {e}\n{} was already changed", some.join(" and ")),
        })?;
        wrote.push(name);
    }
    let changed = wrote.join(" and ");
    Ok((0, if asked.undo {
        format!("Disconnected. Changed {changed}.")
    } else {
        format!("Connected. Changed {changed}. Agents read it when they start, so restart one that is open.\nCommit it to share it with your team, or take it out with twoup setup --undo.")
    } + &skipped))
}

/// What to change in a file, to put the instructions in or to take them out. `done` has the files that
/// were already looked at, since two names can be the same one.
fn plan(root: &Path, f: &str, put: bool, done: &mut Vec<PathBuf>) -> Result<Option<Change>, String> {
    let path = target(root, f)?;
    if done.contains(&path) {
        return Ok(None);
    }
    done.push(path.clone());
    let f = plain(f);
    let was = match fs::read(&path) {
        Ok(v) => Some(String::from_utf8(v).map_err(|_| format!("{f} is not text in UTF-8, so it was left alone"))?),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(format!("can't read {f}: {e}")),
    };
    let now = if put { put_in(was.as_deref()).map(Some) } else { was.as_deref().map_or(Ok(None), take_out) };
    let mut now = now.map_err(|e| format!("{f} {e}"))?;
    if now.is_none() && was.is_some() && linked(root, &path) {
        now = Some(String::new());
    }
    Ok((now != was).then_some(Change { path, was, now }))
}

fn parse(args: &[String]) -> Result<Asked, String> {
    let mut out = Asked::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--undo" => out.undo = true,
            "--yes" | "-y" => out.yes = true,
            "--file" => {
                let f = it.next().ok_or("--file needs a name")?;
                if f.is_empty() || f.contains(['/', '\\']) || f == "." || f == ".." {
                    return Err("--file takes the name of a file in the project, such as CLAUDE.md".into());
                }
                out.file = Some(f.clone());
            }
            _ if a.starts_with('-') => return Err(format!("unknown option {a}; see twoup help")),
            _ if out.folder.is_some() => return Err("setup takes one folder".into()),
            _ => out.folder = Some(a.into()),
        }
    }
    Ok(out)
}

/// Text from the project as it can be shown: a file must not be able to move the cursor, erase what is
/// above it or turn it around.
fn plain(s: &str) -> String {
    s.chars().flat_map(|c| {
        let odd = c.is_control() && c != '\t' || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
        let (one, code) = if odd { (None, Some(c.escape_default())) } else { (Some(c), None) };
        one.into_iter().chain(code.into_iter().flatten())
    }).collect()
}

fn place(p: &Path) -> String {
    plain(&p.display().to_string())
}

fn inside(root: &Path, p: &Path) -> String {
    place(p.strip_prefix(root).unwrap_or(p))
}

/// Asks git about the folder `at`, whatever repository a hook or a script is working on.
fn git(at: &Path) -> Command {
    let mut c = Command::new("git");
    for v in ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        c.env_remove(v);
    }
    c.env("LC_ALL", "C").arg("-C").arg(at).args(["rev-parse", "--show-toplevel"]).stdin(Stdio::null());
    c
}

/// The top of the project `at` is in.
fn project(at: &Path) -> Result<PathBuf, String> {
    let at = at.canonicalize().map_err(|e| format!("can't open {}: {e}", place(at)))?;
    if !at.is_dir() {
        return Err(format!("{} is not a folder", place(&at)));
    }
    let out = git(&at).output().map_err(|e| format!("can't run git, which says where the project is: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(match why.lines().next() {
            Some(l) if !l.contains("not a git repository") => format!("git can't tell which project {} is in: {}", place(&at), plain(l)),
            _ => format!("{} is not in a git repository. Go to your project first, or name its folder", place(&at)),
        });
    }
    let top = String::from_utf8(out.stdout).map_err(|_| "the folder of the project has a name that is not UTF-8")?;
    PathBuf::from(top.trim_end_matches(['\n', '\r'])).canonicalize().map_err(|e| format!("can't open the project: {e}"))
}

/// The files agents read here, and whether they get the instructions or lose them. Those that already
/// are there, or a new one most agents know.
fn choose(root: &Path) -> Vec<(String, bool)> {
    let [agents, claudes @ ..] = FILES;
    let claude = claudes.into_iter().find(|f| root.join(f).exists());
    let put = |f: &str| (f.to_owned(), true);
    match (root.join(agents).exists(), claude) {
        (_, None) => vec![put(agents)],
        (false, Some(claude)) => vec![put(claude)],
        (true, Some(claude)) => {
            // Claude's file often is the other one, or brings it in.
            let same = root.join(agents).canonicalize().ok() == root.join(claude).canonicalize().ok();
            if same {
                vec![put(agents)]
            } else if fs::read_to_string(root.join(claude)).is_ok_and(|s| brings(&s, claude)) {
                // It would read them twice if it still had its own.
                vec![put(agents), (claude.into(), false)]
            } else {
                vec![put(agents), put(claude)]
            }
        }
    }
}

/// Whether Claude's file imports the one of all agents, which it can do anywhere in a line.
fn brings(s: &str, file: &str) -> bool {
    let names: &[&str] = if file.contains('/') { &["@../AGENTS.md"] } else { &["@AGENTS.md", "@./AGENTS.md"] };
    paragraphs(s).iter().any(|p| uncoded(p).split_whitespace().any(|w| names.contains(&w.trim_end_matches(['.', ',', ';', ':', ')']))))
}

/// The lines of `prose` that go together. Code between backticks can go on in the next line, but not
/// past an empty line, a block of code, a heading or an item of a list.
fn paragraphs(s: &str) -> Vec<String> {
    let item = |w: &str| matches!(w, "-" | "*" | "+") || w.strip_suffix(['.', ')']).is_some_and(|n| n.parse::<u32>().is_ok());
    let mut out: Vec<String> = Vec::new();
    // Where the next line starts if it goes with this one.
    let mut next = None;
    for (at, line) in prose(s) {
        let first = line.split_whitespace().next().unwrap_or("");
        let heading = first.starts_with('#');
        match out.last_mut() {
            Some(p) if next == Some(at) && !heading && !item(first) => p.push_str(line),
            _ => out.push(line.into()),
        }
        next = (!first.is_empty() && !heading).then_some(at + line.len());
    }
    out
}

/// A paragraph without what is between backticks, where Claude imports nothing.
fn uncoded(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = rest.find('`') {
        // After a backslash it is only text. Two of them are a backslash.
        if (at - rest[..at].trim_end_matches('\\').len()) % 2 == 1 {
            out += &rest[..=at];
            rest = &rest[at + 1..];
            continue;
        }
        let run = |s: &str| s.len() - s.trim_start_matches('`').len();
        let many = run(&rest[at..]);
        out += &rest[..at];
        rest = &rest[at + many..];
        // It ends at as many backticks as it started with. Without them they are only text.
        let (mut end, mut to) = (None, 0);
        while let Some(next) = rest[to..].find('`') {
            let n = run(&rest[to + next..]);
            to += next + n;
            if n == many {
                end = Some(to);
                break;
            }
        }
        rest = &rest[end.unwrap_or(0)..];
        out.push('`');
    }
    out + rest
}

/// Whether another of the files is a link to this one, which would be left pointing at nothing.
fn linked(root: &Path, path: &Path) -> bool {
    FILES.iter().map(|f| root.join(f)).any(|f| f.is_symlink() && f.canonicalize().is_ok_and(|r| r == path))
}

/// Where a file really is. A link that leaves the project could be the instructions of all of them.
fn target(root: &Path, file: &str) -> Result<PathBuf, String> {
    let path = root.join(file);
    if path.symlink_metadata().is_err() {
        return Ok(path);
    }
    let real = path.canonicalize().map_err(|_| format!("{} is a link to something that isn't there", plain(file)))?;
    if !real.starts_with(root) {
        return Err(format!("{} is a link to {}, outside this project, so it was left alone", plain(file), place(&real)));
    }
    if !real.is_file() {
        return Err(format!("{} is not a file", plain(file)));
    }
    Ok(real)
}

/// The lines that are not in a block of code, with where each one starts. An example of the marks or of
/// the instructions is not Twoup's.
fn prose(s: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    // What opened the block, and how many times.
    let mut code: Option<(char, usize)> = None;
    let mut hidden = Vec::new();
    let mut at = 0;
    for line in s.split_inclusive('\n') {
        let text = line.trim();
        let mark = text.chars().next().filter(|c| matches!(c, '`' | '~'));
        let many = mark.map_or(0, |m| text.chars().take_while(|c| *c == m).count());
        match code {
            Some((m, n)) => {
                hidden.push((at, line));
                if mark == Some(m) && many >= n && text.len() == many {
                    code = None;
                    hidden.clear();
                }
            }
            None => match mark {
                Some(m) if many >= 3 && !(m == '`' && text[many..].contains('`')) => code = Some((m, many)),
                _ => out.push((at, line)),
            },
        }
        at += line.len();
    }
    // One that never ends is taken as text, or what is written after it would never be found again.
    if code.is_some() {
        out.append(&mut hidden);
    }
    out
}

/// Where Twoup's part starts and ends, without the end of its last line.
fn part(s: &str) -> Result<Option<(usize, usize)>, String> {
    let (mut from, mut to) = (Vec::new(), Vec::new());
    for (at, line) in prose(s) {
        if line.starts_with(OPEN) {
            from.push(at);
        } else if line.starts_with(END) {
            to.push(at + END.len());
        }
    }
    match (&from[..], &to[..]) {
        ([], []) => Ok(None),
        (&[a], &[b]) if a < b => Ok(Some((a, b))),
        _ => Err(format!("has the marks of twoup setup out of place. Leave one \"{OPEN} ...\" and one \"{END}\" after it, or take them all out")),
    }
}

/// The text as this one ends its lines.
fn like(s: &str, text: &str) -> String {
    if s.contains("\r\n") { text.replace('\n', "\r\n") } else { text.into() }
}

fn bare(line: &str) -> &str {
    let l = line.strip_suffix('\n').unwrap_or(line);
    l.strip_suffix('\r').unwrap_or(l)
}

/// Where the text of `twoup guide`, of this version or an older one, was pasted, however its lines end. Without the end of the last one.
fn copies(s: &str) -> Vec<(usize, usize)> {
    let starts = prose(s).into_iter().filter(|(_, l)| bare(l) == HEADING);
    let copy = |a: usize, guide: &str| {
        let (mut b, mut lines) = (a, s[a..].split_inclusive('\n'));
        let mut end = a;
        for g in guide.lines() {
            let l = lines.next().filter(|l| bare(l) == g)?;
            end = b + g.len();
            b += l.len();
        }
        Some((a, end))
    };
    starts.filter_map(|(a, _)| [GUIDE].iter().chain(&OLDER).find_map(|g| copy(a, g))).collect()
}

/// Without the end of a line it starts with.
fn past(s: &str) -> &str {
    s.strip_prefix("\r\n").or_else(|| s.strip_prefix('\n')).unwrap_or(s)
}

fn put_in(s: Option<&str>) -> Result<String, String> {
    let text = format!("{START}\n{GUIDE}\n{END}");
    let Some(s) = s else { return Ok(text + "\n") };
    let mine = part(s)?;
    // Added with `>>` where the last line had no end.
    if let Some((_, b)) = mine.filter(|m| s[m.1..].starts_with(HEADING)) {
        return put_in(Some(&format!("{}{}{}", &s[..b], like(s, "\n"), &s[b..])));
    }
    let outside = |a: usize| mine.is_none_or(|(from, to)| a < from || a >= to);
    let pasted: Vec<_> = copies(s).into_iter().filter(|c| outside(c.0)).collect();
    if prose(s).iter().any(|&(at, l)| l.trim_end() == HEADING && outside(at) && !pasted.iter().any(|c| c.0 == at)) {
        return Err(format!("already has a section \"{}\" that is not the one of this version. Take that section out and run this again", &HEADING[3..]));
    }
    // It takes the place of its part, or of the first one pasted by hand. The other ones go.
    let Some((a, b)) = mine.or(pasted.first().copied()) else {
        // It ends as the file did, which is how taking it out knows how to leave it.
        return Ok(match s {
            "" => text,
            _ if s.ends_with('\n') => format!("{s}{0}{1}{0}", like(s, "\n"), like(s, &text)),
            _ => format!("{s}{0}{0}{1}", like(s, "\n"), like(s, &text)),
        });
    };
    let block = like(s[a..].split_inclusive('\n').next().unwrap_or_default(), &text);
    let without = |from: usize, to: usize| {
        let (mut out, mut at) = (String::new(), from);
        for &(x, y) in pasted.iter().filter(|c| c.0 >= from && c.1 <= to) {
            out += &s[at..x];
            at = to - past(&s[y..to]).len();
        }
        out + &s[at..to]
    };
    Ok(format!("{}{block}{}", without(0, a), without(b, s.len())))
}

/// Nothing if the file only had what Twoup wrote when it made it.
fn take_out(s: &str) -> Result<Option<String>, String> {
    let Some((a, b)) = part(s)? else { return Ok(Some(s.into())) };
    let less = |s: &str| s.strip_suffix("\r\n").or_else(|| s.strip_suffix('\n')).unwrap_or(s).len();
    let (before, after) = (&s[..a], past(&s[b..]));
    // The empty line put before it, and the end of the line above if the file had none.
    let mut to = less(before);
    if !before[..to].ends_with('\n') {
        // Pasted right under other text: there was no empty line.
        to = before.len();
    } else if s.len() == b {
        // After an empty line ended by LF alone, a CR above was already in the file.
        to = if before.ends_with("\r\n") { less(&before[..to]) } else { to - 1 };
    }
    let left = format!("{}{after}", &before[..to]);
    // One that was there and empty got no end of line, so it is left empty.
    Ok((!left.is_empty() || s.len() == b).then_some(left))
}

/// What will change, line by line.
fn show(root: &Path, c: &Change) -> String {
    let (name, root) = (inside(root, &c.path), place(root));
    let (was, now) = (c.was.as_deref().unwrap_or_default(), c.now.as_deref().unwrap_or_default());
    let (old, new): (Vec<&str>, Vec<&str>) = (was.split_terminator('\n').collect(), now.split_terminator('\n').collect());
    let top = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let end = old[top..].iter().rev().zip(new[top..].iter().rev()).take_while(|(a, b)| a == b).count();
    let title = match (&c.was, &c.now) {
        (None, _) => format!("New file {name}, in {root}:"),
        (_, None) => format!("Delete {name}, which has nothing else, in {root}:"),
        _ => format!("Change {name}, from line {}, in {root}:", top + 1),
    };
    let mut lines = Vec::new();
    compare(&old[top..old.len() - end], &new[top..new.len() - end], &mut lines);
    // How a line ends is only shown where some end in another way.
    let returns = lines.iter().filter(|(_, l)| l.ends_with('\r')).count();
    let mixed = returns > 0 && returns < lines.len();
    let mut out = vec![title, String::new()];
    out.extend(lines.iter().map(|(sign, l)| match plain(if mixed { l } else { l.strip_suffix('\r').unwrap_or(l) }) {
        l if l.is_empty() => sign.trim_end().into(),
        l => format!("{sign}{l}"),
    }));
    out.join("\n")
}

/// The lines that go and the ones that come, among those that stay.
fn compare<'a>(old: &[&'a str], new: &[&'a str], out: &mut Vec<(&'static str, &'a str)>) {
    // Comparing takes memory for each pair of lines. Too many are shown as all gone and all new.
    if old.len().saturating_mul(new.len()) > 4_000_000 {
        out.extend(old.iter().map(|l| ("- ", *l)));
        out.extend(new.iter().map(|l| ("+ ", *l)));
        return;
    }
    // How many lines are the same from each pair on.
    let mut same = vec![vec![0u32; new.len() + 1]; old.len() + 1];
    for (i, a) in old.iter().enumerate().rev() {
        for (j, b) in new.iter().enumerate().rev() {
            same[i][j] = if a == b { same[i + 1][j + 1] + 1 } else { same[i + 1][j].max(same[i][j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            out.push(("  ", old[i]));
            (i, j) = (i + 1, j + 1);
        } else if j == new.len() || i < old.len() && same[i + 1][j] >= same[i][j + 1] {
            out.push(("- ", old[i]));
            i += 1;
        } else {
            out.push(("+ ", new[j]));
            j += 1;
        }
    }
}

/// Writes it whole or not at all, unless somebody else changed the file while it was shown.
fn write(c: &Change) -> Result<(), String> {
    same(c)?;
    // Replacing it would work, but whoever made it read-only didn't want it changed.
    if c.was.is_some() && fs::metadata(&c.path).is_ok_and(|m| m.permissions().readonly()) {
        return Err("it is read-only, so it was left alone".into());
    }
    let Some(now) = &c.now else { return fs::remove_file(&c.path).map_err(|e| e.to_string()) };
    let part = c.path.with_extension(format!("{PART}-{}", std::process::id()));
    let mode = if c.was.is_some() { 0o600 } else { 0o666 };
    // One that was already there is not Twoup's to remove.
    let mut f = fs::File::options().write(true).create_new(true).mode(mode).open(&part).map_err(|e| e.to_string())?;
    let mut fill = || {
        f.write_all(now.as_bytes())?;
        if c.was.is_some() {
            f.set_permissions(fs::metadata(&c.path)?.permissions())?;
        }
        f.sync_all()
    };
    // Reaching the disk takes a while, so it is looked at again right before.
    let done = fill().map_err(|e| e.to_string()).and_then(|()| same(c)).and_then(|()| fs::rename(&part, &c.path).map_err(|e| e.to_string()));
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}

/// Whether the file still is what was shown.
fn same(c: &Change) -> Result<(), String> {
    let there = match fs::read(&c.path) {
        Ok(v) => Some(v),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    if there.as_deref() != c.was.as_deref().map(str::as_bytes) {
        return Err("it changed meanwhile, so it was left alone. Run this again".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
