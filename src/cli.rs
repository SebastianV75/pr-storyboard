//! What agents run: `add` puts a PR in the inbox with its captures, `reply` reads the answer.

use crate::github;
use crate::inbox::{self, Decision, Number, Region, Shot, Story, Verdict};
use crate::{link, service, setup, shoot, wake};
use std::{env, fs};
use std::io::{self, ErrorKind, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

const HELP: &str = "\
Twoup shows a person what a pull request changed, before and after.

twoup                 Open the window
twoup add             Put a PR in the inbox, or a new revision of it
twoup reply           Read what the person decided
twoup setup           Connect a project: write the instructions for agents in it
twoup guide           Print those instructions, to put them somewhere yourself
twoup --version       Which version this is

add
  --repo NAME --pr NUMBER --title TEXT
  --ask TEXT                  The person's request, in their own words
  --agent NAME                Who made the PR
  --after SOURCE              A PNG, an HTML file, or an http(s) address
  --before SOURCE             The same page before the change; leave it out for a new page
  --size 1280x800             Window size for HTML and addresses
  --mark X,Y,W,H,LABEL        A part to point at, in page pixels; repeatable.
                              Without marks, the parts that changed are found by comparing.
  --metric NAME,BEFORE,AFTER,UNIT   A measured number where lower is better; repeatable
  --metric-up NAME,BEFORE,AFTER,UNIT
                              The same, where higher is better

reply
  --repo NAME --pr NUMBER
  --wait SECONDS              Wait for an answer up to this long

setup
  [FOLDER]                    The project; without it, the one you are in
  --file NAME                 Where to write, or to undo, instead of the files it finds
  --yes                       Write it without asking
  --undo                      Take the instructions out again

setup shows what it will write and asks first. Running it again updates its part and nothing else.

reply prints \"waiting\", \"approved\", \"merged\", or \"changes\" followed by one request per line. A
request that takes several lines goes on with two spaces in front. It also prints what was decided
about a pull request on GitHub that nobody sent evidence for.
Exit codes: 0 done or answered, 2 still waiting or, for setup, nothing was written, 1 error.";

pub const GUIDE: &str = "\
## Show visual changes in Twoup

When you open or update a pull request that changes what people see, or that changes performance:

1. Capture the same page, state and window size before and after your change. Pass a page address,
   an HTML file or a PNG. For \"before\", capture it before you edit, or run the base branch in
   another worktree. A page behind a login needs a PNG you took yourself.
2. Send it, with the person's request in their own words:
   twoup add --repo REPO --pr NUMBER --title TITLE --ask REQUEST --agent YOUR_NAME \\
     --before BEFORE --after AFTER --mark X,Y,W,H,LABEL --metric NAME,BEFORE,AFTER,UNIT
   Mark what changed in a few words. Send only numbers you measured.
3. If it says the captures look the same, one of them is wrong: fix it and send it again.
4. Read the answer with: twoup reply --repo REPO --pr NUMBER --wait 600
   \"merged\" means the person merged it on GitHub from Twoup. \"approved\" does not merge anything:
   the pull request is still open. After \"changes\", make them and
   run add again, which sends a new revision. While it says \"waiting\", nobody has decided.
   This also works for a pull request on GitHub you sent nothing for: the request lasts until the
   window reads your push from GitHub, a minute or more later. Don't make the same changes twice.";

/// Runs a command if the arguments name one. `None` means the window should open.
pub fn run(args: &[String]) -> Option<i32> {
    let done = match args.first()?.as_str() {
        "add" => add(&args[1..], &inbox::root()).map(|s| (0, s)),
        "reply" => return Some(hand_over(&args[1..], &inbox::root(), &mut io::stdout().lock()).unwrap_or_else(failed)),
        "setup" => env::current_dir().map_err(|e| format!("can't tell which folder this is: {e}")).and_then(|at| setup::run(&args[1..], &at, &mut ask)),
        "guide" => Ok((0, GUIDE.into())),
        // What windows run, not people. They print nothing of their own.
        "serve" => return Some(quiet(service::run(&inbox::root()).map_err(|e| format!("can't serve the inbox: {e}")))),
        "connect" => return Some(quiet(link::connect(&inbox::root()))),
        "help" | "--help" | "-h" => Ok((0, HELP.into())),
        "version" | "--version" | "-V" => Ok((0, format!("twoup {}", env!("CARGO_PKG_VERSION")))),
        // A mistyped command must not open a window and leave an agent waiting on it.
        word if !word.starts_with('-') => Err(format!("unknown command {word}; see twoup help")),
        _ => return None,
    };
    Some(done.and_then(|(code, said)| say(&mut io::stdout().lock(), &said).map(|_| code)).unwrap_or_else(failed))
}

fn failed(e: String) -> i32 {
    eprintln!("twoup: {e}");
    1
}

/// Shows a text and waits for a yes. With nobody at the terminal there is no answer.
fn ask(shown: &str) -> Option<bool> {
    let (mut out, input) = (io::stdout(), io::stdin());
    let question = shown.ends_with("[y/N] ");
    if question && !(input.is_terminal() && out.is_terminal()) {
        return None;
    }
    let shown = if question { shown.to_owned() } else { format!("{shown}\n\n") };
    out.write_all(shown.as_bytes()).and_then(|()| out.flush()).ok()?;
    if !question {
        return None;
    }
    let mut said = String::new();
    input.read_line(&mut said).ok()?;
    Some(matches!(said.trim().to_lowercase().as_str(), "y" | "yes"))
}

fn quiet(done: Result<(), String>) -> i32 {
    done.map_or_else(failed, |()| 0)
}

/// Prints the answer. Only once it is out has the agent got it, and needn't be told.
pub fn hand_over(args: &[String], root: &Path, out: &mut impl Write) -> Result<i32, String> {
    let (code, said, read) = read_reply(args, root)?;
    if say(out, &said)?
        && let Some((dir, d)) = read
    {
        wake::heard(&dir, &d);
    }
    Ok(code)
}

/// Prints a line, and says if it got there. Whoever reads it may stop early, as `head` does, and that is
/// not a failure.
fn say(out: &mut impl Write, said: &str) -> Result<bool, String> {
    match writeln!(out, "{said}").and_then(|()| out.flush()) {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => Err(format!("can't print the answer: {e}")),
        done => Ok(done.is_ok()),
    }
}

/// `--name value` pairs, in order.
fn pairs<'a>(args: &'a [String], known: &[&str]) -> Result<Vec<(&'a str, &'a str)>, String> {
    let mut out = Vec::new();
    for pair in args.chunks(2) {
        let name = pair[0].strip_prefix("--").filter(|n| known.contains(n)).ok_or_else(|| format!("unknown option {}; see twoup help", pair[0]))?;
        out.push((name, pair.get(1).ok_or_else(|| format!("--{name} needs a value"))?.as_str()));
    }
    Ok(out)
}

fn one<'a>(p: &[(&str, &'a str)], name: &str) -> Option<&'a str> {
    p.iter().rev().find(|(n, _)| *n == name).map(|(_, v)| v.trim()).filter(|v| !v.is_empty())
}

fn need<'a>(p: &[(&str, &'a str)], name: &str) -> Result<&'a str, String> {
    one(p, name).ok_or_else(|| format!("--{name} is missing"))
}

fn pr_number(p: &[(&str, &str)]) -> Result<u32, String> {
    need(p, "pr")?.trim_start_matches('#').parse().map_err(|_| "--pr takes a number".into())
}

pub fn add(args: &[String], root: &Path) -> Result<String, String> {
    let p = pairs(args, &["repo", "pr", "title", "ask", "agent", "after", "before", "size", "mark", "metric", "metric-up"])?;
    let (repo, pr, title) = (need(&p, "repo")?, pr_number(&p)?, need(&p, "title")?);
    let size = match one(&p, "size") {
        None => [1280, 800],
        Some(s) => s
            .split_once('x')
            .and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))
            .filter(|s: &[u32; 2]| s.iter().all(|v| (200..=4000).contains(v)))
            .ok_or("--size takes WIDTHxHEIGHT, from 200 to 4000 each")?,
    };
    let mut regions = Vec::new();
    for (_, v) in p.iter().filter(|(n, _)| *n == "mark") {
        regions.push(mark(v).ok_or_else(|| format!("--mark takes X,Y,W,H,LABEL, not {v}"))?);
    }
    let mut metrics = Vec::new();
    for (n, v) in p.iter().filter(|(n, _)| n.starts_with("metric")) {
        let m = metric(v).ok_or_else(|| format!("--{n} takes NAME,BEFORE,AFTER,UNIT, not {v}"))?;
        metrics.push(Number { up: *n == "metric-up", ..m });
    }
    let (before, after) = (one(&p, "before"), one(&p, "after"));
    if after.is_none() && (before.is_some() || metrics.is_empty()) {
        return Err("--after is missing".into());
    }

    let dir = inbox::folder(root, repo, pr);
    fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    let old = Story::load(root, repo, pr);
    let revision = old.as_ref().map_or(1, |s| s.revision + 1);
    // New names each time, so the window never shows a file while it is being replaced.
    let take = |from: Option<&str>, side: &str| -> Result<Option<(Shot, shoot::Pixels, f32)>, String> {
        let Some(from) = from else { return Ok(None) };
        let file = format!("{side}-{revision}.png");
        let to = dir.join(&file);
        match shoot::capture(from, &to, size).and_then(|scale| Ok((shoot::open(&to)?, scale))) {
            Ok((px, scale)) => Ok(Some((Shot { file, size: px.size }, px, scale))),
            Err(e) => {
                let _ = fs::remove_file(&to);
                Err(e)
            }
        }
    };
    let (b, a) = thread::scope(|s| {
        let b = s.spawn(|| take(before, "before"));
        let a = take(after, "after");
        (b.join().unwrap_or_else(|_| Err("the capture failed".into())), a)
    });
    let (b, a) = (b?, a?);

    let named = !regions.is_empty();
    if let Some((shot, px, scale)) = &a {
        if named {
            let [w, h] = shot.size.map(|v| v as f32);
            for r in &mut regions {
                r.rect = r.rect.map(|v| v * scale);
                let [x, y, rw, rh] = r.rect;
                if x + rw > w || y + rh > h {
                    return Err(format!("the mark \"{}\" is outside the {}x{} capture", r.label, w / scale, h / scale));
                }
            }
        } else if let Some((_, old, _)) = &b {
            regions = shoot::changed(old, px, *scale).into_iter().map(|rect| Region { rect, label: "Changed".into() }).collect();
        }
    }
    let found = regions.len();
    let compared = !named && b.is_some();
    let story = Story {
        repo: repo.into(),
        pr,
        title: title.into(),
        ask: one(&p, "ask").unwrap_or_default().into(),
        agent: one(&p, "agent").unwrap_or("An agent").into(),
        revision,
        added: inbox::now(),
        before: b.map(|b| b.0),
        after: a.map(|a| a.0),
        regions,
        named,
        metrics,
    };
    story.save(root).map_err(|e| format!("can't save the story: {e}"))?;
    // The window may still be showing the last revision, but not the one before it.
    for side in ["before", "after"] {
        let _ = fs::remove_file(dir.join(format!("{side}-{}.png", revision.saturating_sub(2))));
    }
    // It only helps to find the agent again, so sending doesn't fail for it.
    let _ = env::current_dir().and_then(|at| wake::learn(root, repo, &at));
    let mut said = format!("Added {repo} #{pr}, revision {revision}.");
    if compared {
        said += &match found {
            0 => " Before and after look the same: check that both captures show the change.".to_owned(),
            1 => " 1 part changed.".to_owned(),
            n => format!(" {n} parts changed."),
        };
    }
    Ok(said)
}

fn mark(v: &str) -> Option<Region> {
    let mut it = v.splitn(5, ',');
    let mut n = || it.next()?.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0);
    let rect = [n()?, n()?, n()?, n()?];
    let label = it.next()?.trim();
    (rect[2] > 0.0 && rect[3] > 0.0 && !label.is_empty()).then(|| Region { rect, label: label.into() })
}

fn metric(v: &str) -> Option<Number> {
    let mut it = v.rsplitn(4, ',');
    let unit = it.next()?.trim().to_owned();
    let mut n = || it.next()?.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0);
    let (after, before) = (n()?, n()?);
    let name = it.next()?.trim();
    (!name.is_empty()).then(|| Number { name: name.into(), before, after, unit, up: false })
}

/// The answer that counts now, if there is one.
pub fn answer(root: &Path, repo: &str, pr: u32) -> Result<Option<Decision>, String> {
    // A person can also ask for a fix on a pull request nobody sent evidence for.
    if let Some(s) = Story::load(root, repo, pr) {
        return Ok(s.decision(root));
    }
    let asked = inbox::asked(root, repo, pr);
    // By its whole name: another repository could be called the same.
    let whole = asked.as_ref().and_then(|d| d.repo.as_deref()).unwrap_or(repo);
    let now = github::head(root, whole, pr);
    if asked.is_none() && !matches!(now, Ok(Some(_))) {
        return Err(format!("{repo} #{pr} is not in the inbox"));
    }
    // A push answers a request, and one that is closed asks for nothing.
    Ok(asked.filter(|d| d.merged || now.as_ref().map_or(true, |head| *head == d.head)))
}

#[cfg(test)]
pub fn reply(args: &[String], root: &Path) -> Result<(i32, String), String> {
    read_reply(args, root).map(|(code, said, _)| (code, said))
}

/// The answer in words, and which one it is.
type Reply = (i32, String, Option<(PathBuf, Decision)>);

fn read_reply(args: &[String], root: &Path) -> Result<Reply, String> {
    let p = pairs(args, &["repo", "pr", "wait"])?;
    let (repo, pr) = (need(&p, "repo")?, pr_number(&p)?);
    let wait = one(&p, "wait").map_or(Ok(0), |s| s.parse().map_err(|_| "--wait takes seconds"))?;
    // Nobody waits longer than a year, and a larger number would overflow the clock.
    let end = Instant::now() + Duration::from_secs(u64::min(wait, 31_536_000));
    loop {
        if let Some(d) = answer(root, repo, pr)? {
            let said = match d.verdict {
                _ if d.merged => "merged".into(),
                Verdict::Approved => "approved".into(),
                Verdict::Changes => format!("changes\n{}", d.requests.iter().map(|r| r.replace('\n', "\n  ")).collect::<Vec<_>>().join("\n")),
            };
            return Ok((0, said, Some((inbox::folder(root, d.repo.as_deref().unwrap_or(repo), pr), d))));
        }
        if Instant::now() >= end {
            return Ok((2, "waiting".into(), None));
        }
        thread::sleep(Duration::from_millis(300));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Out(Option<ErrorKind>, Vec<u8>);

    impl Write for Out {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            if let Some(e) = self.0 {
                return Err(e.into());
            }
            self.1.extend(b);
            Ok(b.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_reader_that_leaves_early_is_not_a_failure() {
        assert_eq!(say(&mut Out(Some(ErrorKind::BrokenPipe), Vec::new()), HELP), Ok(false));
        // A full disk is: an agent must not take an empty file for an answer.
        assert!(say(&mut Out(Some(ErrorKind::StorageFull), Vec::new()), HELP).is_err());
        let mut out = Out(None, Vec::new());
        assert_eq!((say(&mut out, "approved"), out.1.as_slice()), (Ok(true), &b"approved\n"[..]));
    }

    #[test]
    fn asking_for_the_version_never_opens_the_window() {
        for word in ["--version", "-V", "version", "--help", "-h", "help", "guide"] {
            assert_eq!(run(&[word.into()]), Some(0), "{word}");
        }
        // What the framework takes still reaches it.
        assert_eq!(run(&["--list-scenes".into()]), None);
    }
}
