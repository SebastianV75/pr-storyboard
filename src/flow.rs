//! What has to be decided about a pull request, and why: the group it is in, what there is to say
//! about it, and the one step that is offered first. Facts only. Nothing here reads or writes.

use crate::data::{Evidence, Pr};
use crate::github::{Ci, Fits, Pull, Review};
use serde::{Deserialize, Serialize};

/// How long one that was merged or closed on GitHub stays in sight, in seconds.
pub const ENDED: u64 = 86_400;

/// How long "Later" puts a pull request away for, in seconds.
pub const LATER: u64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Decide,
    /// Someone or something else goes first: the agent, the checks, its author, or tomorrow.
    Waiting,
}

/// How a pull request looks at a glance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Something is wrong with it.
    Problem,
    /// Everything that is known says it can go.
    Good,
    Plain,
    Waiting,
}

/// The step offered first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Say yes: on GitHub to somebody else's, or only to the agent if yours can't go in yet.
    Approve,
    /// Yours goes in, on GitHub.
    Merge,
    Request,
    /// The same, with what is wrong already written.
    Fix,
    /// Decide it on GitHub.
    Open,
    /// Give the request to the agent by hand.
    Copy,
    /// The decision is about to be sent. Take it back.
    Undo,
    /// It was put away. Bring it back.
    Resume,
}

/// Where GitHub alone puts an open pull request. A draft isn't ready to be judged, whatever else is
/// wrong with it; a conflict or a failure needs someone even while other checks run.
pub fn group(g: &Pull) -> Group {
    match g {
        _ if g.draft => Group::Waiting,
        _ if broken(g) => Group::Decide,
        _ if g.ci == Ci::Running => Group::Waiting,
        _ => Group::Decide,
    }
}

/// It can't go in as it is.
pub fn broken(g: &Pull) -> bool {
    g.fits == Fits::Conflicts || g.ci == Ci::Fail
}

/// Something about it asks for a fix.
pub fn trouble(g: &Pull) -> bool {
    broken(g) || g.review == Review::Changes
}

/// What to ask for, in words the person can change before they go out.
pub fn fix(g: &Pull, failed: &[&str]) -> String {
    let mut v = Vec::new();
    if g.fits == Fits::Conflicts {
        v.push("Resolve the conflicts with the base branch.".to_owned());
    }
    if g.ci == Ci::Fail {
        v.push(if failed.is_empty() { "Fix the failing checks.".into() } else { format!("Fix the failing checks: {}.", failed.join(", ")) });
    }
    if g.review == Review::Changes {
        v.push("Make the changes requested in the review.".into());
    }
    v.join(" ")
}

/// What GitHub alone can tell that is wrong, and that it no longer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    Conflicts,
    Checks,
}

impl Fault {
    /// Only when GitHub says so: checks that run, or not knowing yet, don't count.
    pub fn gone(self, g: &Pull) -> bool {
        match self {
            Fault::Conflicts => g.fits == Fits::Yes,
            Fault::Checks => g.ci == Ci::Pass,
        }
    }
}

/// The faults a request is about, if it is in the words of [`fix`] and says nothing else. With any other
/// word nobody but the person can tell when it is done.
pub fn only(g: &Pull, failed: &[&str], requests: &[String]) -> Vec<Fault> {
    let [said] = requests else { return Vec::new() };
    let all: [&[Fault]; 3] = [&[Fault::Conflicts], &[Fault::Checks], &[Fault::Conflicts, Fault::Checks]];
    let says = |faults: &[Fault]| {
        let g = Pull {
            fits: if faults.contains(&Fault::Conflicts) { g.fits } else { Fits::Yes },
            ci: if faults.contains(&Fault::Checks) { g.ci } else { Ci::Pass },
            review: Review::None,
            ..g.clone()
        };
        // The names of the checks may have been read after the words were offered.
        *said == fix(&g, failed) || *said == fix(&g, &[])
    };
    all.into_iter().find(|f| says(f)).unwrap_or_default().to_vec()
}

/// What is known about a pull request, the most pressing first.
pub fn facts(p: &Pr, failed: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = match p.github {
        Some(g) => g.facts().into_iter().map(str::to_owned).collect(),
        None if p.checks.is_empty() => Vec::new(),
        None => vec![if p.checks.iter().all(|c| c.2) { "Checks pass" } else { "Checks fail" }.into()],
    };
    if let Some(f) = v.iter_mut().find(|f| *f == "Checks fail").filter(|_| !failed.is_empty()) {
        // Two names fit on a line. The rest are one tab away.
        let more = failed.len().saturating_sub(2);
        *f = if more > 1 { format!("Checks fail: {} and {more} more", failed[..2].join(", ")) } else { format!("Checks fail: {}", failed.join(", ")) };
    }
    match p.findings.len() {
        0 => {}
        1 => v.insert(0, "1 finding".into()),
        n => v.insert(0, format!("{n} findings")),
    }
    let captures = p.evidence.iter().any(|e| matches!(e, Evidence::Interface(_)) || matches!(e, Evidence::Artifacts(g) if !g.all.is_empty()));
    v.push(p.note.unwrap_or(if captures { "Has captures" } else { "No captures" }).into());
    v
}

/// Why the list shows it, in a line: what is wrong with it if something is, what changed if it can
/// be seen, or else how its checks went and what there is to look at.
pub fn why(p: &Pr, failed: &[&str], delicate: Option<String>) -> Vec<String> {
    let mut v = facts(p, failed);
    let mut what = v.pop().unwrap_or_default();
    let pressing: Vec<String> = v.iter().filter(|f| !matches!(f.as_str(), "Checks pass" | "No checks")).cloned().collect();
    if !pressing.is_empty() {
        return pressing;
    }
    // What an agent wrote down about it says more than the path of a file.
    let delicate = delicate.filter(|_| p.note.is_none());
    if p.evidence.iter().any(|e| matches!(e, Evidence::Interface(_)) || matches!(e, Evidence::Artifacts(g) if !g.all.is_empty())) {
        return vec![delicate.unwrap_or(what)];
    }
    if p.note.is_none() && !p.evidence.iter().any(|e| !e.on_demand()) {
        what = "Only code".into();
    }
    v.push(delicate.unwrap_or(what));
    v
}

/// "One. Two." or only "One", which reads better alone in a list.
pub fn sentence(v: &[String]) -> String {
    if let [one] = v { one.clone() } else { v.join(". ") + "." }
}

/// What a pull request was like when it was last looked at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// Missing for one that is only in the folder agents share.
    pub facts: Option<Facts>,
    /// The revision of the agent's evidence. 0 without any.
    pub revision: u32,
    /// Seconds since 1970.
    pub at: u64,
    /// It was put away until then.
    #[serde(default)]
    pub later: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    pub head: String,
    pub ci: Ci,
    pub fits: Fits,
    pub review: Review,
    pub draft: bool,
}

impl Seen {
    pub fn new(g: Option<&Pull>, revision: u32, at: u64) -> Seen {
        let facts = g.map(|g| Facts { head: g.head_sha.clone(), ci: g.ci, fits: g.fits, review: g.review, draft: g.draft });
        Seen { facts, revision, at, later: None }
    }

    fn head(&self) -> Option<&str> {
        self.facts.as_ref().map(|f| f.head.as_str())
    }

    /// Whether it is still the same work: the same commit and the same evidence.
    pub fn same_work(&self, now: &Seen) -> bool {
        self.revision == now.revision && (self.head().is_none() || now.head().is_none() || self.head() == now.head())
    }

    /// What is different `now`, the most pressing first. Nothing if it is all the same.
    pub fn since(&self, now: &Seen) -> Vec<String> {
        let mut v = Vec::new();
        if now.revision > self.revision {
            v.push(if self.revision == 0 { "New evidence".into() } else { format!("Revision {}", now.revision) });
        }
        let (Some(was), Some(is)) = (&self.facts, &now.facts) else { return v };
        let pushed = was.head != is.head;
        if pushed {
            v.push("New commits".into());
        }
        if is.fits == Fits::Conflicts && was.fits != Fits::Conflicts {
            v.push("Conflicts now".into());
        } else if is.fits == Fits::Yes && was.fits == Fits::Conflicts {
            v.push("Conflicts solved".into());
        }
        if is.ci != was.ci {
            match is.ci {
                Ci::Fail => v.push("Checks fail now".into()),
                Ci::Pass => v.push("Checks pass now".into()),
                Ci::Running if !pushed => v.push("Checks run again".into()),
                _ => {}
            }
        }
        if is.review != was.review {
            match is.review {
                Review::Changes => v.push("Changes requested".into()),
                Review::Approved => v.push("Approved".into()),
                _ => {}
            }
        }
        if is.draft != was.draft {
            v.push(if is.draft { "Back to draft" } else { "Out of draft" }.into());
        }
        v
    }
}

/// How long until something put away comes back.
pub fn back_in(secs: u64) -> String {
    match secs / 3600 {
        0 => "back within the hour".into(),
        h => format!("back in {h}h"),
    }
}
