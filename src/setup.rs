//! `twoup setup`: writes the instructions for agents in a project, in the file they read.
//!
//! The text goes between two marks, so running it again changes that part and nothing else, and it can
//! be taken out leaving the file as it was. Nothing is written before it is shown and accepted.

use crate::cli::GUIDE;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const START: &str = "<!-- twoup:start - written by `twoup setup`, which replaces this part when run again -->";
/// The start mark is known by its beginning, so its explanation can change.
const OPEN: &str = "<!-- twoup:start";
const END: &str = "<!-- twoup:end -->";
/// The heading of the text that `twoup guide` prints, for those who pasted it by hand.
const HEADING: &str = "## Show visual changes in Twoup";
const FILES: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];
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
        Some(f) => vec![f.clone()],
        None => choose(&root),
    };
    let mut changes = Vec::new();
    for f in &files {
        let path = target(&root, f)?;
        let was = match fs::read(&path) {
            Ok(v) => Some(String::from_utf8(v).map_err(|_| format!("{f} is not text in UTF-8, so it was left alone"))?),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(format!("can't read {f}: {e}")),
        };
        let now = if asked.undo { was.as_deref().map(take_out).transpose() } else { put_in(was.as_deref().unwrap_or_default()).map(Some) };
        let now = now.map_err(|e| format!("{f} {e}"))?.filter(|s| !s.is_empty());
        if now != was {
            changes.push(Change { path, was, now });
        }
    }
    let names = files.join(" and ");
    if changes.is_empty() {
        return Ok((0, if asked.undo { format!("Nothing to take out: {} has no instructions from twoup setup.", root.display()) } else { format!("Already connected: {names} in {} is up to date.", root.display()) }));
    }
    let shown = changes.iter().map(|c| show(&root, c)).collect::<Vec<_>>().join("\n\n");
    if asked.yes {
        ask(&shown);
    } else {
        match ask(&format!("{shown}\n\nWrite this? [y/N] ")) {
            Some(true) => {}
            Some(false) => return Ok((2, "Nothing was written.".into())),
            None => return Ok((2, format!("{shown}\n\nNothing was written yet. Run it again with --yes to write it."))),
        }
    }
    for c in &changes {
        write(c).map_err(|e| format!("{}: {e}", c.path.display()))?;
    }
    let changed = changes.iter().map(|c| c.path.strip_prefix(&root).unwrap_or(&c.path).display().to_string()).collect::<Vec<_>>().join(" and ");
    Ok((0, if asked.undo {
        format!("Disconnected. Changed {changed}.")
    } else {
        format!("Connected. Changed {changed}. Agents read it when they start, so restart one that is open.\nCommit it to share it with your team, or take it out with twoup setup --undo.")
    }))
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

/// The top of the project `at` is in.
fn project(at: &Path) -> Result<PathBuf, String> {
    let at = at.canonicalize().map_err(|e| format!("can't open {}: {e}", at.display()))?;
    if !at.is_dir() {
        return Err(format!("{} is not a folder", at.display()));
    }
    let git = Command::new("git").arg("-C").arg(&at).args(["rev-parse", "--show-toplevel"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
    let top = git.ok().filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok());
    match top.map(|t| PathBuf::from(t.trim_end_matches(['\n', '\r']))).and_then(|t| t.canonicalize().ok()) {
        Some(top) => Ok(top),
        None => Err(format!("{} is not in a git repository. Go to your project first, or name its folder", at.display())),
    }
}

/// The files agents read here. Those that already are there, or a new one most of them know.
fn choose(root: &Path) -> Vec<String> {
    let there: Vec<&str> = FILES.into_iter().filter(|f| root.join(f).exists()).collect();
    let [agents, claude] = FILES;
    match there[..] {
        [] => vec![agents.into()],
        [one] => vec![one.into()],
        _ => {
            // Claude's file often is the other one, or brings it in.
            let same = root.join(agents).canonicalize().ok() == root.join(claude).canonicalize().ok();
            let brings = fs::read_to_string(root.join(claude)).is_ok_and(|s| s.lines().any(|l| matches!(l.trim(), "@AGENTS.md" | "@./AGENTS.md")));
            if same || brings { vec![agents.into()] } else { vec![agents.into(), claude.into()] }
        }
    }
}

/// Where a file really is. A link that leaves the project could be the instructions of all of them.
fn target(root: &Path, file: &str) -> Result<PathBuf, String> {
    let path = root.join(file);
    let Ok(meta) = path.symlink_metadata() else { return Ok(path) };
    let real = path.canonicalize().map_err(|_| format!("{file} is a link to something that isn't there"))?;
    if meta.is_symlink() && !real.starts_with(root) {
        return Err(format!("{file} is a link to {}, outside this project, so it was left alone", real.display()));
    }
    if !real.is_file() {
        return Err(format!("{file} is not a file"));
    }
    Ok(real)
}

/// Where Twoup's part starts and ends, without the end of its last line.
fn part(s: &str) -> Result<Option<(usize, usize)>, String> {
    let (mut from, mut to, mut at) = (Vec::new(), Vec::new(), 0);
    for line in s.split_inclusive('\n') {
        let text = line.trim_end();
        if text.starts_with(OPEN) {
            from.push(at);
        } else if text.starts_with(END) {
            to.push(at + END.len());
        }
        at += line.len();
    }
    match (&from[..], &to[..]) {
        ([], []) => Ok(None),
        (&[a], &[b]) if a < b => Ok(Some((a, b))),
        _ => Err(format!("has the marks of twoup setup out of place. Leave one \"{OPEN} ...\" and one \"{END}\" after it, or take them all out")),
    }
}

/// The text as this file ends its lines.
fn like(s: &str, text: &str) -> String {
    if s.contains("\r\n") { text.replace('\n', "\r\n") } else { text.into() }
}

fn put_in(s: &str) -> Result<String, String> {
    let block = like(s, &format!("{START}\n{GUIDE}\n{END}"));
    if let Some((a, b)) = part(s)? {
        return Ok(format!("{}{block}{}", &s[..a], &s[b..]));
    }
    // Pasted by hand, from `twoup guide`.
    let pasted = like(s, GUIDE);
    if let Some(a) = s.find(&pasted) {
        let rest = &s[a + pasted.len()..];
        if rest.is_empty() || rest.starts_with(['\n', '\r']) {
            return Ok(format!("{}{block}{rest}", &s[..a]));
        }
    }
    if s.lines().any(|l| l.trim_end() == HEADING) {
        return Err(format!("already has a section \"{}\" that was changed by hand. Take that section out and run this again", &HEADING[3..]));
    }
    // It ends as the file did, which is how taking it out knows how to leave it.
    Ok(match s {
        "" => block + "\n",
        _ if s.ends_with('\n') => format!("{s}{0}{block}{0}", like(s, "\n")),
        _ => format!("{s}{0}{0}{block}", like(s, "\n")),
    })
}

fn take_out(s: &str) -> Result<String, String> {
    let Some((a, b)) = part(s)? else { return Ok(s.into()) };
    let less = |s: &str| s.strip_suffix("\r\n").or_else(|| s.strip_suffix('\n')).unwrap_or(s).len();
    let (before, mut after) = (&s[..a], &s[b..]);
    after = after.strip_prefix("\r\n").or_else(|| after.strip_prefix('\n')).unwrap_or(after);
    // The empty line put before it, and the end of the line above if the file had none.
    let mut to = less(before);
    if !before[..to].ends_with('\n') {
        // Pasted right under other text: there was no empty line.
        to = before.len();
    } else if s.len() == b {
        to = less(&before[..to]);
    }
    Ok(format!("{}{after}", &before[..to]))
}

/// What will change, line by line.
fn show(root: &Path, c: &Change) -> String {
    let name = c.path.strip_prefix(root).unwrap_or(&c.path).display();
    let (was, now) = (c.was.as_deref().unwrap_or_default(), c.now.as_deref().unwrap_or_default());
    let (old, new): (Vec<&str>, Vec<&str>) = (was.lines().collect(), now.lines().collect());
    let top = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let end = old[top..].iter().rev().zip(new[top..].iter().rev()).take_while(|(a, b)| a == b).count();
    let title = match (&c.was, &c.now) {
        (None, _) => format!("New file {name}, in {}:", root.display()),
        (_, None) => format!("Delete {name}, which has nothing else, in {}:", root.display()),
        _ => format!("Change {name}, from line {}, in {}:", top + 1, root.display()),
    };
    let mut out = vec![title, String::new()];
    compare(&old[top..old.len() - end], &new[top..new.len() - end], &mut out);
    out.iter().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n")
}

/// The lines that go and the ones that come, among those that stay.
fn compare(old: &[&str], new: &[&str], out: &mut Vec<String>) {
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
            out.push(format!("  {}", old[i]));
            (i, j) = (i + 1, j + 1);
        } else if j == new.len() || i < old.len() && same[i + 1][j] >= same[i][j + 1] {
            out.push(format!("- {}", old[i]));
            i += 1;
        } else {
            out.push(format!("+ {}", new[j]));
            j += 1;
        }
    }
}

/// Writes it whole or not at all, unless somebody else changed the file while it was shown.
fn write(c: &Change) -> Result<(), String> {
    let there = match fs::read(&c.path) {
        Ok(v) => Some(v),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    if there.as_deref() != c.was.as_deref().map(str::as_bytes) {
        return Err("it changed meanwhile, so it was left alone. Run this again".into());
    }
    let Some(now) = &c.now else { return fs::remove_file(&c.path).map_err(|e| e.to_string()) };
    let part = c.path.with_extension(format!("{PART}-{}", std::process::id()));
    let done = (|| {
        let mut f = fs::File::options().write(true).create_new(true).open(&part)?;
        f.write_all(now.as_bytes())?;
        if c.was.is_some() {
            f.set_permissions(fs::metadata(&c.path)?.permissions())?;
        }
        f.sync_all()?;
        fs::rename(&part, &c.path)
    })();
    done.map_err(|e| {
        let _ = fs::remove_file(&part);
        e.to_string()
    })
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
