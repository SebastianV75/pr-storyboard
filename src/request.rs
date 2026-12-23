//! What the person asked for in the first place: the issues linked to a pull request, in their words.
//! For Linear only the address is known, because reading it takes an account of its own.

use crate::App;
use crate::artifacts::hidden;
use crate::github::{Gh, Pull, SITE, Trouble, left_out, own_name, private};
use crate::inbox::{keep, now, read as from_disk};
use crate::theme::*;
use crate::ui::*;
use crate::view::{LINES, again, open_page};
use rune::{El, Tx, Waker, col, row, text};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

/// How many issues are read, and the most of each that is kept, in characters.
const ISSUES: usize = 5;
const LONG: usize = 2_000;
/// Links to Linear shown at most.
const LINKS: usize = 3;
/// Writing in an issue doesn't count as a change of the pull request, so now and then it is asked.
const AGAIN: u64 = 600;

const QUERY: &str = "\
query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      body
      closingIssuesReferences(first: 5) {
        totalCount
        nodes { number title bodyText author { login } repository { nameWithOwner } }
      }
    }
  }
}";

/// An issue the pull request says it solves.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub repo: String,
    pub number: u32,
    pub title: String,
    pub body: String,
    pub by: String,
}

/// An issue in Linear.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Linear {
    pub space: String,
    pub key: String,
}

/// Where a pull request comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub issues: Vec<Issue>,
    /// Linked issues that are not in `issues`: too many, or in a repository that can't be seen.
    pub more: u32,
    pub linear: Vec<Linear>,
}

impl Issue {
    /// Made here from its repository and number, never taken from its words.
    fn url(&self) -> String {
        format!("{SITE}{}/issues/{}", self.repo, self.number)
    }
}

impl Linear {
    fn fine(&self) -> bool {
        let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric());
        let key = self.key.len() <= 24 && self.key.split_once('-').is_some_and(|(team, n)| plain(team) && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        key && self.space.len() <= 60 && plain(&self.space.replace('-', "a"))
    }

    fn url(&self) -> String {
        format!("https://linear.app/{}/issue/{}", self.space, self.key)
    }
}

/// What is kept on disk about where a pull request comes from.
#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    repo: String,
    number: u32,
    /// The [`Pull::updated`] it was read at, and when.
    updated: u64,
    read: u64,
    request: Request,
}

impl Kept {
    fn load(dir: &Path, p: &Pull) -> Option<Kept> {
        let mut k: Kept = from_disk(&file(dir, p)).filter(|k: &Kept| (k.number, &k.repo) == (p.number, &p.repo))?;
        // The file can be edited, and it goes into addresses.
        k.request.issues = k.request.issues.into_iter().filter_map(checked).take(ISSUES).collect();
        k.request.linear.retain(Linear::fine);
        k.request.linear.truncate(LINKS);
        Some(k)
    }

    fn old(&self, p: &Pull) -> bool {
        self.updated != p.updated || now().abs_diff(self.read) > AGAIN
    }
}

fn file(dir: &Path, p: &Pull) -> PathBuf {
    p.file(dir).with_extension("asked")
}

/// What is known about where a pull request comes from, and why it could not be read now.
pub struct Told {
    pub pull: Box<Pull>,
    pub request: Option<Request>,
    pub trouble: Option<Trouble>,
    /// It is what was kept, and it is being read again: not an answer yet.
    pub old: bool,
}

/// The window's side of [`watch`].
pub struct Line {
    /// Asks for the issues of the open pull request, if what is kept of them is out of date.
    pub want: Sender<Pull>,
    pub told: Receiver<Told>,
}

/// What is on disk, without asking anyone.
pub fn kept(root: &Path, p: &Pull) -> Told {
    Told { pull: Box::new(p.clone()), request: Kept::load(&root.join("github"), p).map(|k| k.request), trouble: None, old: false }
}

/// Reads the linked issues in the background. Apart from the code and the checks: they come with
/// another allowance of GitHub, and not being able to read them says nothing about the rest.
pub fn watch(root: &Path, gh: impl Fn() -> Option<Gh> + Send + 'static, wake: Waker) -> Line {
    let dir = root.join("github");
    let (want, wanted) = channel();
    let (tx, told) = channel();
    thread::spawn(move || {
        look(&dir, gh, &wanted, move |t| {
            let sent = tx.send(t).is_ok();
            wake();
            sent
        })
    });
    Line { want, told }
}

/// Has no clock of its own: the window asks again after each look at the list.
fn look(dir: &Path, gh: impl Fn() -> Option<Gh>, wanted: &Receiver<Pull>, tell: impl Fn(Told) -> bool) {
    /// Going down the list with `j` asks only for the one it stops at.
    const REST: Duration = Duration::from_millis(250);
    const NEVER: Duration = Duration::from_secs(86_400);
    let mut open: Option<Pull> = None;
    let (mut wait, mut paused) = (NEVER, 0);
    loop {
        match wanted.recv_timeout(wait) {
            Ok(p) => {
                let kept = Kept::load(dir, &p);
                let old = kept.as_ref().is_none_or(|k| k.old(&p));
                wait = if old { REST } else { NEVER };
                let same = open.as_ref().is_some_and(|was| was.same(&p));
                open = Some(p.clone());
                // That there were no issues then is not worth saying until it is known again. Another
                // window may have read it, so one that is good is told each time.
                if let Some(k) = kept.filter(|k| !old || !same && k.request != Request::default())
                    && !tell(Told { pull: Box::new(p), request: Some(k.request), trouble: None, old })
                {
                    return;
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => wait = NEVER,
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some(p) = &open else { continue };
        let told = match gh() {
            None => Told { pull: Box::new(p.clone()), request: None, trouble: Some(Trouble::Missing), old: false },
            Some(gh) => ask(dir, &gh, p, &mut paused),
        };
        if !tell(told) {
            return;
        }
    }
}

/// Reads and keeps where `p` comes from, unless GitHub has to be left alone until `paused`.
pub fn ask(dir: &Path, gh: &Gh, p: &Pull, paused: &mut u64) -> Told {
    let got = if *paused > now() {
        Err(Trouble::Limited(*paused))
    } else {
        gh.about(QUERY, p).and_then(|(body, until)| {
            *paused = until.unwrap_or(0);
            // The answer may say that the allowance is gone, and its headers until when.
            parse(&body).map_err(|e| if let (Trouble::Limited(_), Some(u)) = (&e, until) { Trouble::Limited(u) } else { e })
        })
    };
    let (request, trouble) = match got {
        Ok(r) => (Some(r), None),
        Err(e) => (None, Some(e)),
    };
    if let Some(Trouble::Limited(u)) = trouble {
        *paused = u;
    }
    if let Some(r) = request.as_ref().filter(|_| private(dir).is_ok()) {
        let at = file(dir, p);
        let _ = keep(dir, at.file_name().and_then(|n| n.to_str()).unwrap_or("pull.asked"), &Kept { repo: p.repo.clone(), number: p.number, updated: p.updated, read: now(), request: r.clone() });
    }
    Told { pull: Box::new(p.clone()), request, trouble, old: false }
}

fn parse(body: &str) -> Result<Request, Trouble> {
    const ODD: &str = "the linked issues could not be read";
    let v: Value = serde_json::from_str(body).map_err(|_| Trouble::Other(ODD.into()))?;
    let (p, error) = (&v["data"]["repository"]["pullRequest"], &v["errors"][0]);
    let linked = &p["closingIssuesReferences"];
    let (Some(nodes), Some(total)) = (linked["nodes"].as_array(), linked["totalCount"].as_u64()) else { return Err(left_out(error, ODD)) };
    if total == 0 && !error.is_null() {
        // Something was left out, so it is not known that there are none.
        return Err(left_out(error, ODD));
    }
    // An issue that can't be seen comes with an error of its own, and the rest is still good.
    let issues: Vec<Issue> = nodes.iter().filter_map(issue).take(ISSUES).collect();
    let total = u32::try_from(total).unwrap_or(u32::MAX);
    Ok(Request { more: total.saturating_sub(issues.len() as u32), issues, linear: linear(p["body"].as_str().unwrap_or_default()) })
}

fn issue(v: &Value) -> Option<Issue> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    checked(Issue {
        repo: text(&v["repository"]["nameWithOwner"]),
        number: u32::try_from(v["number"].as_u64()?).ok()?,
        title: v["title"].as_str()?.into(),
        body: text(&v["bodyText"]),
        by: v["author"]["login"].as_str().unwrap_or("ghost").into(),
    })
}

/// The issue with nothing in it that could deceive, or nothing if its address would be another one.
fn checked(i: Issue) -> Option<Issue> {
    let one = |s: &str, most| cut(&plain(s).split_whitespace().collect::<Vec<_>>().join(" "), most);
    own_name(&i.repo).then(|| Issue { title: one(&i.title, 300), body: cut(paragraphs(&i.body).trim_end(), LONG), by: one(&i.by, 60), ..i })
}

/// The words as they were written, without what can't be seen.
fn plain(s: &str) -> String {
    s.chars().filter(|&c| !hidden(c)).map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// Every line with its indentation, and never two empty ones in a row.
fn paragraphs(s: &str) -> String {
    let mut out = String::new();
    let mut empty = true;
    for l in s.lines() {
        let l = plain(&l.replace('\t', "    "));
        let l = l.trim_end();
        if !(l.is_empty() && empty) {
            out.push_str(l);
            out.push('\n');
        }
        empty = l.is_empty();
    }
    out
}

fn cut(s: &str, most: usize) -> String {
    match s.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.into(),
    }
}

/// The issues of Linear a description links to, where it can be read.
fn linear(body: &str) -> Vec<Linear> {
    // Templates leave comments that nobody sees.
    let mut seen = String::new();
    let mut rest = body;
    while let Some((before, after)) = rest.split_once("<!--") {
        seen.push_str(before);
        seen.push(' ');
        rest = after.split_once("-->").map_or("", |(_, after)| after);
    }
    seen.push_str(rest);
    let mut out = Vec::new();
    for rest in seen.split("https://linear.app/").skip(1) {
        let mut parts = rest.split('/');
        let (Some(space), Some("issue"), Some(last)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let key: String = last.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').take(25).collect();
        let one = Linear { space: space.into(), key: key.to_uppercase() };
        if one.fine() && !out.contains(&one) && out.len() < LINKS {
            out.push(one);
        }
    }
    out
}

fn open(t: &Theme, key: String, label: &str, said: String, url: String) -> El {
    button(t, &key, label, None, false).label(said).on_press(move |s: &mut App, tx: &mut Tx| open_page(s, &url, tx))
}

fn small(t: &Theme, s: impl Into<String>) -> El {
    text(s.into()).font(SMALL).color(t.text_2).wrap()
}

fn line(words: El) -> El {
    row().w_full().max_w(760.0).gap(12.0).items_center().child(words.grow(1.0).min_w(0.0))
}

/// The words of the only linked issue. Several are one line each.
pub fn body(s: &App) -> Option<&str> {
    match s.github.details.get(&s.sel)?.request.as_ref()?.issues.as_slice() {
        [one] => Some(&one.body),
        _ => None,
    }
}

/// What was asked for, and where it is written. `told` when an agent already sent the request here:
/// then only the way to each issue is shown.
pub fn panel(s: &App, t: &Theme, told: bool) -> Option<El> {
    let g = s.pr().github?;
    let d = s.github.details.get(&s.sel)?;
    let mut e = col().key("request-from").w_full().gap(10.0);
    let nothing = Request::default();
    // Until it is known, nothing says that there is no issue.
    let r = d.request.as_ref().filter(|r| d.unasked.is_none() || **r != nothing);
    if let Some(why) = &d.unasked {
        let said = if r.is_some() { "The linked issues may be out of date." } else { "Can't read the linked issues." };
        // The code offers the same when it can't be read either.
        let retry = (d.trouble.is_none() && !matches!(why, Trouble::Limited(_))).then(|| again(s, t, "request-again", "Try again"));
        e = e.child(line(small(t, format!("{said} {}", why.say())).key("request-trouble").role("status")).children(retry));
    }
    let Some(r) = r else { return d.unasked.is_some().then_some(e) };
    let several = !told && r.issues.len() > 1;
    if several {
        // One line each, so they don't push the evidence out of sight.
        e = e.child(small(t, format!("Asked in {} issues", r.issues.len())).role("heading").level(2));
    }
    for i in &r.issues {
        let name = if i.repo == g.repo { format!("issue #{}", i.number) } else { format!("issue {}#{}", i.repo, i.number) };
        if several {
            let by = text(format!("{}, by {}", name.trim_start_matches("issue "), i.by)).font(SMALL).color(t.text_2).truncate().max_w(220.0).min_w(0.0);
            let top = line(text(i.title.clone()).font(BODY).color(t.text).wrap().max_lines(2)).child(by);
            e = e.child(top.child(open(t, format!("open-issue-{}-{}", i.repo, i.number), "Open", format!("Open {name} on GitHub"), i.url())));
            continue;
        }
        let from = if told { format!("Linked {name}, by {}: {}", i.by, i.title) } else { format!("Asked in {name}, by {}", i.by) };
        let top = line(if told { small(t, from) } else { small(t, from).role("heading").level(2) });
        let top = top.child(open(t, format!("open-issue-{}-{}", i.repo, i.number), "Open issue", format!("Open {name} on GitHub"), i.url()));
        let words = (!told).then(|| {
            let body = (!i.body.is_empty()).then(|| text(i.body.clone()).font(BODY).color(t.text_2).wrap().max_lines(if s.whole { usize::MAX } else { LINES }));
            col().w_full().max_w(760.0).gap(4.0).child(text(i.title.clone()).font(LEAD).color(t.text).wrap().max_lines(2)).children(body)
        });
        e = e.child(col().w_full().gap(4.0).child(top).children(words));
    }
    if r.more > 0 {
        e = e.child(small(t, if r.more == 1 { "1 more linked issue can't be shown here".to_owned() } else { format!("{} more linked issues can't be shown here", r.more) }));
    }
    for l in &r.linear {
        let said = format!("{} in Linear is linked. Twoup can't read Linear, so its words aren't here", l.key);
        e = e.child(line(small(t, said)).child(open(t, format!("open-linear-{}", l.key), "Open in Linear", format!("Open {} in Linear", l.key), l.url())));
    }
    if r.issues.is_empty() && r.linear.is_empty() && r.more == 0 {
        if told {
            return None;
        }
        let rest = if g.body.is_empty() { "" } else { ". This is what the pull request says about itself:" };
        e = e.child(small(t, format!("No issue is linked on GitHub{rest}")).key("request-none"));
    }
    Some(e)
}

#[cfg(test)]
#[path = "request_tests.rs"]
mod tests;
