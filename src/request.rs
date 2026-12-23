//! What the person asked for in the first place: the issues linked to a pull request, in their words.
//! For Linear only the address is known, because reading it takes an account of its own.

use crate::App;
use crate::artifacts::clean;
use crate::github::{Gh, Pull, SITE, Trouble, own_name};
use crate::theme::*;
use crate::ui::*;
use crate::view::{LINES, open_page};
use rune::{El, Tx, col, row, text};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How many issues are read, and the most of each that is kept, in characters.
const ISSUES: usize = 5;
const LONG: usize = 2_000;
/// Links to Linear shown at most.
const LINKS: usize = 3;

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
    fn url(&self) -> String {
        format!("https://linear.app/{}/issue/{}", self.space, self.key)
    }
}

/// Asks GitHub which issues `p` solves, and until when to leave it alone.
pub fn read(gh: &Gh, p: &Pull) -> Result<(Request, Option<u64>), Trouble> {
    let (body, until) = gh.about(QUERY, p)?;
    Ok((parse(&body)?, until))
}

fn parse(body: &str) -> Result<Request, Trouble> {
    let v: Value = serde_json::from_str(body).map_err(|_| Trouble::Other("the linked issues could not be read".into()))?;
    // An issue that can't be seen comes with an error of its own, and the rest is still good.
    let p = &v["data"]["repository"]["pullRequest"];
    let Some(nodes) = p["closingIssuesReferences"]["nodes"].as_array() else { return Err(Trouble::Other("the linked issues could not be read".into())) };
    let issues: Vec<Issue> = nodes.iter().filter_map(issue).take(ISSUES).collect();
    let total = p["closingIssuesReferences"]["totalCount"].as_u64().unwrap_or(0) as u32;
    Ok(Request { more: total.saturating_sub(issues.len() as u32), issues, linear: linear(p["body"].as_str().unwrap_or_default()) })
}

fn issue(v: &Value) -> Option<Issue> {
    let repo = v["repository"]["nameWithOwner"].as_str().filter(|r| own_name(r))?;
    let words = v["bodyText"].as_str().unwrap_or_default();
    let mut body = words.lines().map(|l| clean(l, LONG)).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    if let Some((at, _)) = body.char_indices().nth(LONG) {
        body.truncate(at);
        body.push('…');
    }
    Some(Issue { repo: repo.into(), number: u32::try_from(v["number"].as_u64()?).ok()?, title: clean(v["title"].as_str()?, 300), body, by: clean(v["author"]["login"].as_str().unwrap_or("ghost"), 60) })
}

/// The issues of Linear a description links to.
fn linear(body: &str) -> Vec<Linear> {
    let mut out = Vec::new();
    for rest in body.split("https://linear.app/").skip(1) {
        let mut parts = rest.split('/');
        let (Some(space), Some("issue"), Some(last)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let key: String = last.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').take(24).collect();
        let fine = key.split_once('-').is_some_and(|(team, n)| !team.is_empty() && team.bytes().all(|b| b.is_ascii_alphanumeric()) && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        let space_fine = (1..=60).contains(&space.len()) && space.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let one = Linear { space: space.into(), key: key.to_uppercase() };
        if fine && space_fine && !out.contains(&one) && out.len() < LINKS {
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
    let d = s.github.details.get(&s.sel);
    let mut e = col().key("request-from").w_full().gap(10.0);
    let Some(r) = d.and_then(|d| d.request.as_ref()) else {
        // Until it is known, nothing says that there is no issue.
        let why = d.and_then(|d| d.trouble.as_ref())?;
        return Some(e.child(small(t, format!("Can't read the linked issues. {}", why.say())).key("request-trouble").role("status")));
    };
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
        e = e.child(small(t, "No issue is linked. This is what the pull request says about itself:").key("request-none"));
    }
    Some(e)
}

#[cfg(test)]
#[path = "request_tests.rs"]
mod tests;
