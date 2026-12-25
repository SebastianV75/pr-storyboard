//! What is on its way to GitHub. A decision waits here a few seconds, while it can still be undone,
//! and is sent once. It lives in the window's memory only: closing the window sends nothing, and
//! nothing is sent later by opening it again. Two things are kept: the words of a request, as a draft,
//! and why a decision came back, until that is no longer true.

use crate::data::Status;
use crate::github::{Ci, Fits, Gh, Now, Pull, Review, State, Trouble, Warning};
use crate::inbox::{self, Decision, Verdict};
use crate::{App, flow};
use rune::Waker;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File, TryLockError};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use std::{io, thread};

/// How deciding works, for what could reasonably be otherwise. Change it here and nowhere else.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// One key merges when everything is green. Without it, merging always asks first.
    pub one_key: bool,
    /// What is asked for on your own pull request also goes to GitHub, as a comment. Without it, only
    /// your agent gets it, through `twoup reply`.
    pub own_requests_there: bool,
}

impl Rules {
    pub const NOW: Rules = Rules { one_key: true, own_requests_there: false };
}

/// Seconds a decision can be undone before it is sent.
pub const WAIT: f64 = 10.0;
/// Seconds it says that it arrived.
const SAID: f64 = 6.0;
/// How long one waits for another that is being sent.
const TURN: Duration = Duration::from_secs(180);
/// How many can be on their way at once. Each has its own Undo on screen.
const MOST: usize = 4;
/// The most a tick takes off the countdown. If the window stalls, the time it wasn't drawing doesn't count.
const STEP: f64 = 2.0;
/// Seconds without a tick after which nobody can have been watching the countdown.
const GAP: u64 = 30;
/// The longest the app stays, once closed, to hear whether a request that already left arrived.
const LAST: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 5 });
/// Times GitHub is asked again when it has no answer yet, and the rest between them.
const TRIES: u32 = 4;
const REST: Duration = Duration::from_millis(if cfg!(test) { 5 } else { 2000 });

/// What a person says yes with, for the open pull request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Yes {
    /// Yours goes in, on GitHub.
    Merge,
    /// Somebody else's gets your approval, on GitHub.
    Approve,
    /// The agent is told on this machine. Nothing goes to GitHub.
    Here,
    /// A sample. Nothing happens anywhere.
    Sample,
}

/// A reason to ask before merging.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Doubt {
    Fail,
    Running,
    NoChecks,
    Changes,
    /// GitHub hasn't worked out yet whether there are conflicts.
    Fits,
    Alarm,
    /// Its target branch is another one than before.
    Base,
    /// Its code or its comments are not here, so nobody can have read them.
    Unread,
}

impl Doubt {
    pub fn say(self) -> &'static str {
        match self {
            Doubt::Fail => "Checks fail",
            Doubt::Running => "Checks are running",
            Doubt::NoChecks => "No checks",
            Doubt::Changes => "Changes requested",
            Doubt::Fits => "Conflicts not known yet",
            Doubt::Alarm => "Security warning",
            Doubt::Base => "It goes into another branch now",
            Doubt::Unread => "Not all of it is here to read",
        }
    }
}

/// What GitHub says that asks for a second thought.
fn doubts(g: &Pull) -> Vec<Doubt> {
    let checks = match g.ci {
        Ci::Fail => Some(Doubt::Fail),
        Ci::Running => Some(Doubt::Running),
        Ci::None => Some(Doubt::NoChecks),
        Ci::Pass => None,
    };
    let changes = (g.review == Review::Changes).then_some(Doubt::Changes);
    checks.into_iter().chain(changes).chain((g.fits == Fits::Unknown).then_some(Doubt::Fits)).collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Act {
    Merge,
    Approve,
    Request(Vec<String>),
}

impl Act {
    fn doing(&self, n: u32) -> String {
        match self {
            Act::Merge => format!("Merging #{n} on GitHub"),
            Act::Approve => format!("Approving #{n} on GitHub"),
            Act::Request(_) => format!("Requesting changes on #{n}"),
        }
    }

    fn done(&self, n: u32) -> String {
        match self {
            Act::Merge => format!("Merged #{n} on GitHub"),
            Act::Approve => format!("Approved #{n} on GitHub"),
            Act::Request(_) => format!("Requested changes on #{n}"),
        }
    }

    fn not(&self) -> &'static str {
        match self {
            Act::Merge => "Not merged",
            Act::Approve => "Not approved",
            Act::Request(_) => "Request not sent",
        }
    }
}

/// Everything that is needed to send a decision, as it was when it was taken.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    id: u32,
    /// The pull request that was on screen. Only this commit gets the decision.
    pull: Pull,
    /// Whose list it was on.
    login: String,
    act: Act,
    /// What the person was told before confirming.
    accepted: Vec<Doubt>,
    /// The security warnings that were known when it was accepted with them.
    warned: Vec<Warning>,
    /// Why the last one came back. That one may have arrived after all.
    before: Option<Failure>,
    /// Whose folder the answer is written in once GitHub has it, and what it says.
    to: (String, u32),
    answer: Decision,
}

impl Job {
    pub fn repo(&self) -> &str {
        &self.pull.repo
    }

    pub fn number(&self) -> u32 {
        self.pull.number
    }

    pub fn act(&self) -> &Act {
        &self.act
    }

    #[cfg(test)]
    pub fn new(pull: &Pull, login: &str, act: Act) -> Job {
        let requests = if let Act::Request(r) = &act { r.clone() } else { Vec::new() };
        let verdict = if requests.is_empty() { Verdict::Approved } else { Verdict::Changes };
        let answer = Decision { revision: 0, verdict, requests, head: Some(pull.head_sha.clone()), repo: Some(pull.repo.clone()), merged: act == Act::Merge, only: Vec::new() };
        Job { id: 1, pull: pull.clone(), login: login.into(), act, accepted: Vec::new(), warned: Vec::new(), before: None, to: (pull.repo.clone(), pull.number), answer }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Waiting,
    Sending,
    Sent(String),
    Failed(Failure),
}

/// Why a decision came back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    /// "Not merged", or that nobody knows.
    pub what: Cow<'static, str>,
    pub why: String,
}

impl Failure {
    pub fn unsure(&self) -> bool {
        self.what == UNSURE
    }
}

/// Neither done nor not done: it was sent, and nobody could tell what came of it.
const UNSURE: &str = "Not confirmed";

pub struct Order {
    pub at: usize,
    job: Job,
    pub stage: Stage,
    /// Seconds until it is sent, or until it stops saying that it was.
    left: f64,
    /// The clock and the time of day at the last tick.
    seen: Option<(f64, u64)>,
}

impl Order {
    pub fn id(&self) -> u32 {
        self.job.id
    }

    /// It can still change what happens to its pull request.
    fn active(&self) -> bool {
        matches!(self.stage, Stage::Waiting | Stage::Sending)
    }

    pub fn seconds(&self) -> u32 {
        self.left.ceil().max(1.0) as u32
    }

    pub fn say(&self) -> String {
        let n = self.job.pull.number;
        match &self.stage {
            Stage::Waiting => self.job.act.doing(n),
            Stage::Sending => format!("{} now", self.job.act.doing(n)),
            Stage::Sent(said) => said.clone(),
            Stage::Failed(f) => format!("#{n}: {}. {}", f.what.to_lowercase(), f.why),
        }
    }
}

/// It is written down when one starts being sent, and only read if nobody heard the end of it.
const UNHEARD: &str = "Twoup didn't hear whether it arrived, so it may have. It checks before sending anything again.";

/// Where it is kept why decisions came back, by [`Back::key`].
const BACK: &str = "returned.json";
/// Seconds after which it is forgotten, as with what was looked at.
const OLD: u64 = 60 * 86_400;

/// Why a decision came back, for the window that opens next. There is nothing in it to send.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Back {
    /// `owner/name`.
    repo: String,
    number: u32,
    /// Whose decision it was.
    login: String,
    /// The newest commit there was when it came back.
    head: String,
    /// Seconds since 1970.
    at: u64,
    failure: Failure,
}

impl Back {
    fn key(&self) -> String {
        format!("{}#{} {}", self.repo, self.number, self.login)
    }

    fn about(&self, g: &Pull) -> bool {
        (self.number, &self.repo) == (g.number, &g.repo)
    }
}

/// How one was sent.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Done {
    id: u32,
    pub end: Result<String, Failure>,
    /// The pull request as it was last read, and whether it is still open.
    now: Option<(Pull, State)>,
    warnings: Vec<Warning>,
}

/// The window's side of [`watch`].
pub struct Line {
    send: Sender<Job>,
    done: Receiver<Done>,
}

pub struct Outbox {
    pub rules: Rules,
    /// Oldest first.
    pub orders: Vec<Order>,
    /// Why the last decision on a pull request came back, until there is another one.
    pub returned: HashMap<usize, Failure>,
    /// What this window wrote down of that, or found written.
    kept: HashMap<usize, Back>,
    /// What earlier windows wrote down and has found no row yet. Nothing until it is read.
    found: Option<Vec<Back>>,
    /// Security warnings found right before sending. They may not be among the comments here.
    warnings: HashMap<usize, Vec<Warning>>,
    /// The branch a pull request went into, for those that go into another one since.
    pub moved: HashMap<usize, String>,
    pub line: Option<Line>,
    /// The pointer is on one of them: none of them is sent meanwhile.
    pub held: bool,
    /// The countdown stands still.
    pub paused: bool,
    /// Said to whoever tries to undo what already left.
    left: Option<String>,
    next: u32,
}

impl Default for Outbox {
    fn default() -> Outbox {
        Outbox { rules: Rules::NOW, orders: Vec::new(), returned: HashMap::new(), kept: HashMap::new(), found: None, warnings: HashMap::new(), moved: HashMap::new(), line: None, held: false, paused: false, left: None, next: 0 }
    }
}

impl Outbox {
    /// What is on its way for a row.
    pub fn of(&self, at: usize) -> Option<&Order> {
        self.orders.iter().find(|o| o.at == at && o.active())
    }

    /// The one `z` takes back.
    pub fn last_waiting(&self) -> Option<u32> {
        self.orders.iter().rev().find(|o| o.stage == Stage::Waiting).map(Order::id)
    }

    /// Something is still on its way.
    pub fn busy(&self) -> bool {
        self.orders.iter().any(Order::active)
    }

    /// One came back, and only its card says so.
    pub fn failed(&self) -> bool {
        self.orders.iter().any(|o| matches!(o.stage, Stage::Failed(_)))
    }

    /// Nothing that waits is sent anymore. What came of an earlier try is still true.
    pub fn close(&mut self) {
        for o in self.orders.extract_if(.., |o| o.stage == Stage::Waiting) {
            self.returned.extend(o.job.before.map(|f| (o.at, f)));
        }
    }

    /// There is no room for another one.
    fn full(&self) -> bool {
        self.orders.iter().filter(|o| o.active()).count() >= MOST
    }

    /// What the next window has to say about a row if this one ends now.
    fn owed(&self, at: usize) -> Option<Failure> {
        match self.of(at) {
            Some(o) if o.stage == Stage::Sending => Some(Failure { what: UNSURE.into(), why: UNHEARD.into() }),
            Some(o) => o.job.before.clone(),
            None => self.returned.get(&at).cloned(),
        }
    }

    /// Moves the countdowns on. Returns whether what is on screen changed, and when to come back.
    pub fn tick(&mut self, clock: f64, time: u64, held: bool) -> (bool, Option<f64>) {
        let stood = std::mem::replace(&mut self.paused, held);
        let mut changed = stood != held && !self.orders.is_empty();
        let mut next: Option<f64> = None;
        for i in 0..self.orders.len() {
            let o = &mut self.orders[i];
            if matches!(o.stage, Stage::Sending | Stage::Failed(_)) {
                continue;
            }
            let (was, then) = o.seen.replace((clock, time)).unwrap_or((clock, time));
            if o.stage == Stage::Waiting && time.abs_diff(then) > GAP {
                // Sleeping, most likely. Waking up must not merge anything.
                self.fail(i, "The countdown was interrupted, so nothing was sent.".into());
                changed = true;
                continue;
            }
            let shown = o.seconds();
            if !held && !stood {
                o.left -= if o.stage == Stage::Waiting { (clock - was).min(STEP) } else { clock - was };
            }
            if o.left > 0.0 {
                changed |= o.stage == Stage::Waiting && o.seconds() != shown;
                let due = clock + (o.left - (o.left.ceil() - 1.0)).max(0.02);
                next = Some(next.map_or(due, |n| n.min(due)));
                continue;
            }
            changed = true;
            if o.stage == Stage::Waiting {
                let sent = self.line.as_ref().is_some_and(|l| l.send.send(o.job.clone()).is_ok());
                if sent {
                    o.stage = Stage::Sending;
                    self.left = Some(format!("#{} is already on its way to GitHub. It can't be undone here", o.job.pull.number));
                } else {
                    self.fail(i, "Twoup could not start sending it. Open it again to retry.".into());
                }
            }
        }
        self.orders.retain(|o| o.left > 0.0 || !matches!(o.stage, Stage::Sent(_)));
        (changed, next)
    }

    fn fail(&mut self, i: usize, why: String) {
        let f = not(&self.orders[i].job, why);
        self.returned.insert(self.orders[i].at, f.clone());
        self.orders[i].stage = Stage::Failed(f);
    }
}

impl App {
    /// What yes means for a row, or why it can't be said here.
    pub fn yes(&self, at: usize) -> Result<Yes, String> {
        let told = self.status[at] == crate::data::Status::New;
        let Some(g) = self.on_github(at) else { return Ok(if told { Yes::Here } else { Yes::Sample }) };
        if !g.mine {
            return Ok(Yes::Approve);
        }
        let why = if g.draft {
            "It's a draft. Mark it as ready on GitHub first"
        } else if g.fits == Fits::Conflicts {
            "It has conflicts, so it can't be merged yet. Press R to ask for a fix"
        } else if g.review == Review::Needed {
            "Someone else has to review it before it can be merged"
        } else {
            return Ok(Yes::Merge);
        };
        // The agent can still be told that its evidence is fine.
        if told && self.story(at).is_some() { Ok(Yes::Here) } else { Err(why.into()) }
    }

    /// The security warnings on a row that are known here.
    pub fn warnings(&self, at: usize) -> Vec<Warning> {
        let notes = self.github.details.get(&at).into_iter().flat_map(|d| &d.notes).filter(|n| n.alarm);
        let mut all: Vec<Warning> = notes.map(|n| Warning { who: n.who.clone(), at: n.at, said: n.said.clone() }).collect();
        all.extend(self.outbox.warnings.get(&at).cloned().unwrap_or_default());
        all
    }

    /// Reasons to think twice before merging a row, all of them.
    pub fn doubts(&self, at: usize) -> Vec<Doubt> {
        let Some(g) = self.on_github(at) else { return Vec::new() };
        let d = self.github.details.get(&at);
        let mut v = doubts(g);
        v.extend((!self.warnings(at).is_empty()).then_some(Doubt::Alarm));
        v.extend(self.outbox.moved.get(&at).is_some_and(|b| *b != g.base).then_some(Doubt::Base));
        let read = d.is_some_and(|d| d.trouble.is_none() && (g.files == 0 || d.head.as_ref() == Some(&g.head_sha)));
        v.extend((!read).then_some(Doubt::Unread));
        v
    }

    /// Puts a decision about the open pull request on its way. It can be undone until it is sent.
    /// `accepted` and `warned` are what the person was told and said yes to.
    pub fn queue(&mut self, act: Act, accepted: Vec<Doubt>, warned: Vec<Warning>) {
        let at = self.sel;
        let Some(g) = self.on_github(at) else { return };
        if self.outbox.of(at).is_some() {
            return;
        }
        if self.outbox.full() {
            self.news = Some(no_room());
            return;
        }
        let Some(login) = self.github.inbox.as_ref().map(|i| i.login.clone()) else { return };
        let story = self.story(at);
        let requests = if let Act::Request(r) = &act { r.clone() } else { Vec::new() };
        let only = crate::flow::only(g, &self.failed(at), &requests);
        let answer = Decision {
            only,
            revision: story.map_or(0, |s| s.revision),
            verdict: if requests.is_empty() { Verdict::Approved } else { Verdict::Changes },
            requests,
            head: Some(g.head_sha.clone()),
            repo: story.is_none().then(|| g.repo.clone()),
            merged: act == Act::Merge,
        };
        let to = story.map_or_else(|| (g.repo.clone(), g.number), |s| (s.repo.clone(), s.pr));
        self.outbox.next += 1;
        let job = Job { id: self.outbox.next, pull: g.clone(), login, act, warned, accepted, before: self.outbox.returned.get(&at).cloned(), to, answer };
        let request = matches!(job.act, Act::Request(_));
        if request {
            self.compare_from_now();
        }
        self.resume(at);
        self.leave(|s| {
            // `z` is for this one now, not for something decided before it.
            (s.undo, s.notice) = (None, false);
            s.outbox.returned.remove(&at);
            s.outbox.moved.remove(&at);
            // Only one card for each pull request.
            s.outbox.orders.retain(|o| o.at != at);
            s.outbox.left = None;
            // What failed is also told in its row, so the oldest cards can go.
            while s.outbox.orders.len() >= MOST
                && let Some(i) = s.outbox.orders.iter().position(|o| !o.active())
            {
                s.outbox.orders.remove(i);
            }
            s.outbox.orders.push(Order { at, job, stage: Stage::Waiting, left: WAIT, seen: None });
        });
        // Also if it is the same as one that arrived before: this one hasn't.
        if request {
            self.drafts.entry(at).and_modify(|d| d.arrived = false);
        }
        self.settle_orders();
    }

    /// Takes a decision back before it is sent. Returns whether it was in time.
    pub fn recall(&mut self, id: u32) -> bool {
        let Some(i) = self.outbox.orders.iter().position(|o| o.id() == id && o.stage == Stage::Waiting) else { return false };
        let o = self.outbox.orders.remove(i);
        self.come_back(o.at);
        let n = o.job.pull.number;
        self.news = Some(match &o.job.before {
            Some(f) if f.unsure() => format!("Undone. The earlier try for #{n} may have arrived"),
            _ => format!("Undone. Nothing about #{n} was sent to GitHub"),
        });
        self.outbox.returned.extend(o.job.before.map(|f| (o.at, f)));
        self.settle_orders();
        true
    }

    /// Why there is nothing left to take back, if something was sent.
    pub fn too_late(&self) -> Option<String> {
        self.outbox.left.clone()
    }

    /// Takes back what waits about something that is no longer what was on screen.
    pub fn check_orders(&mut self) {
        if self.confirming && self.yes(self.sel) == Ok(Yes::Merge) {
            // The question was asked without knowing about these.
            let now = self.warnings(self.sel);
            if let Some(said) = unknown(&now, &self.warned) {
                (self.confirming, self.news) = (false, Some(said));
            }
        }
        for i in 0..self.outbox.orders.len() {
            let o = &self.outbox.orders[i];
            if o.stage != Stage::Waiting {
                continue;
            }
            let revision = self.story(o.at).map_or(0, |s| s.revision);
            let why = match self.on_github(o.at) {
                None => "It's no longer in your GitHub list: it was closed, or it isn't waiting for you anymore.".into(),
                Some(g) if !g.same(&o.job.pull) => "It's no longer in your GitHub list. Another repository has one with its number.".into(),
                Some(g) if g.head_sha != o.job.pull.head_sha => PUSHED.into(),
                Some(g) if g.base != o.job.pull.base && !o.job.pull.base.is_empty() => format!("It goes into {} now, not into {}.", g.base, o.job.pull.base),
                Some(_) if revision != o.job.answer.revision => "The agent sent new evidence. Look at it first.".into(),
                Some(_) if o.job.act == Act::Merge => match unknown(&self.warnings(o.at), &o.job.warned) {
                    Some(said) => said,
                    None => continue,
                },
                _ => continue,
            };
            self.outbox.fail(i, why);
        }
        self.settle_returned();
        self.settle_orders();
    }

    /// Takes in why decisions of earlier windows came back, and lets go of what is no longer true.
    fn settle_returned(&mut self) {
        let Some((login, read, whole)) = self.github.inbox.as_ref().map(|i| (i.login.clone(), i.read, i.more == 0 && i.refused.is_none())) else { return };
        let mut found = self.outbox.found.take().unwrap_or_else(|| {
            let all = back(&self.root).into_values().filter_map(|v| serde_json::from_value::<Back>(v).ok());
            all.filter(|b| b.at >= inbox::now().saturating_sub(OLD)).collect()
        });
        let (mut wait, mut over) = (Vec::new(), Vec::new());
        // A row that this list left out, or that is another account's now, says nothing about whether it is
        // still true: it is looked for again, as if this window had just opened.
        let left: Vec<usize> = self.outbox.kept.iter().filter(|(at, b)| self.outbox.of(**at).is_none() && (b.login != login || !self.outbox.returned.contains_key(at))).map(|(at, _)| *at).collect();
        for at in left {
            self.outbox.returned.remove(&at);
            let Some(b) = self.outbox.kept.remove(&at) else { continue };
            if b.login == login && self.ended(at).is_some() { over.push(b) } else { found.push(b) }
        }
        for b in found {
            let at = (0..self.prs.len()).find(|&at| self.on_github(at).is_some_and(|g| b.about(g)));
            // The list may still be the one from before it came back.
            let late = read >= b.at;
            match at.and_then(|at| Some((at, self.on_github(at)?))) {
                _ if b.login != login => wait.push(b),
                // Another decision of this window is newer.
                Some((at, _)) if self.outbox.kept.contains_key(&at) => {}
                Some((at, _)) if matches!(self.status[at], Status::Agent | Status::Merged) => over.push(b),
                // One that may have arrived is still not known after a push.
                Some((at, g)) if b.failure.unsure() || g.head_sha == b.head => {
                    self.outbox.returned.insert(at, b.failure.clone());
                    self.outbox.kept.insert(at, b);
                }
                // It isn't open or doesn't wait for this person anymore, or it has new commits.
                Some(_) if late => over.push(b),
                None if late && whole => over.push(b),
                _ => wait.push(b),
            }
        }
        self.outbox.found = Some(wait);
        let _ = write_back(&self.root, &[], &over);
        for at in self.outbox.returned.keys().copied().collect::<Vec<_>>() {
            let gone = match self.on_github(at) {
                Some(g) => self.outbox.kept.get(&at).is_some_and(|b| !b.about(g)),
                // A review that arrives takes it out of the list, and so does a merge.
                None => self.ended(at).is_some() || whole && self.outbox.kept.get(&at).is_some_and(|b| read >= b.at),
            };
            if gone {
                self.outbox.returned.remove(&at);
            }
        }
    }

    /// Once something about the orders changed: writes down why they came back, for the window that opens
    /// next, and stops saying that there is no room if there is.
    pub fn settle_orders(&mut self) {
        if !self.outbox.full() {
            self.news.take_if(|n| *n == no_room());
        }
        let (mut new, mut over) = (Vec::new(), Vec::new());
        let rows: BTreeSet<usize> = self.outbox.returned.keys().chain(self.outbox.kept.keys()).copied().chain(self.outbox.orders.iter().map(|o| o.at)).collect();
        for at in rows {
            let was = self.outbox.kept.get(&at);
            match self.outbox.owed(at) {
                Some(f) if was.is_some_and(|b| b.failure == f) => {}
                Some(failure) => {
                    let sent = self.outbox.of(at).map(|o| &o.job.pull);
                    let (Some(g), Some(i)) = (sent.or(self.on_github(at)), &self.github.inbox) else { continue };
                    new.push((at, Back { repo: g.repo.clone(), number: g.number, login: i.login.clone(), head: g.head_sha.clone(), at: inbox::now(), failure }));
                }
                None => over.extend(was.map(|b| (at, b.clone()))),
            }
        }
        let backs = |v: &[(usize, Back)]| v.iter().map(|(_, b)| b.clone()).collect::<Vec<_>>();
        // If it can't be written this window still says it, and tries again with the next change.
        if write_back(&self.root, &backs(&new), &backs(&over)).is_ok() {
            over.iter().for_each(|(at, _)| _ = self.outbox.kept.remove(at));
            self.outbox.kept.extend(new);
        }
    }

    /// The app ends: hears how the requests that already left went, so that only the words of one that
    /// didn't arrive are kept. If GitHub takes too long they are too: sending it again looks there first.
    pub fn await_requests(&mut self) {
        let end = Instant::now() + LAST;
        while self.outbox.orders.iter().any(|o| o.stage == Stage::Sending && matches!(o.job.act, Act::Request(_))) && Instant::now() < end {
            if !self.take_sent() {
                thread::sleep(Duration::from_millis(20));
            }
        }
        for i in 0..self.outbox.orders.len() {
            if self.outbox.orders[i].stage == Stage::Sending {
                self.keep_words(i);
            }
        }
    }

    /// Nobody knows whether a request arrived. GitHub can only tell by its words, so they stay as they
    /// were sent, whatever would be offered now.
    fn keep_words(&mut self, i: usize) {
        let o = &self.outbox.orders[i];
        if matches!(o.job.act, Act::Request(_)) {
            self.drafts.entry(o.at).and_modify(|d| d.offered = false);
        }
    }

    /// Takes in how the ones that were sent went. Returns whether there was any.
    pub fn take_sent(&mut self) -> bool {
        let all: Vec<Done> = self.outbox.line.iter().flat_map(|l| l.done.try_iter()).collect();
        let any = !all.is_empty();
        for d in all {
            let Some(i) = self.outbox.orders.iter().position(|o| o.id() == d.id) else { continue };
            let (at, job) = (self.outbox.orders[i].at, self.outbox.orders[i].job.clone());
            let sent = d.end.is_ok();
            if sent && matches!(job.act, Act::Request(_)) {
                self.drafts.entry(at).and_modify(|d| d.arrived = true);
            } else if d.end.as_ref().is_err_and(Failure::unsure) {
                self.keep_words(i);
            }
            // An agent that left the owner out may have its evidence with another repository by now.
            let same = self.on_github(at).is_none_or(|g| g.same(&job.pull));
            if same && !d.warnings.is_empty() {
                self.outbox.warnings.insert(at, d.warnings);
            }
            match d.end {
                Ok(said) => {
                    self.outbox.left = Some(format!("{said}. It can't be undone here"));
                    let o = &mut self.outbox.orders[i];
                    (o.stage, o.left, o.seen) = (Stage::Sent(said), SAID, None);
                }
                Err(f) => {
                    self.outbox.left = None;
                    self.outbox.orders[i].stage = Stage::Failed(f.clone());
                    if same {
                        self.outbox.returned.insert(at, f);
                    }
                }
            }
            // Nobody else knows it sooner than who just asked.
            if let Some((p, state)) = d.now
                // What the list said meanwhile is newer.
                && self.on_github(at).is_some_and(|g| g.same(&p) && (state != State::Open || g.head_sha == job.pull.head_sha))
            {
                let back = self.outbox.returned.remove(&at);
                let open = state == State::Open;
                if !open || self.on_github(at) != Some(&p) {
                    self.place(at, Some(&p).filter(|_| open));
                }
                self.outbox.returned.extend(back.filter(|_| open).map(|f| (at, f)));
            }
            // Unless there are new commits or new evidence already, which nobody decided about.
            if sent && same && self.counts(self.story(at), self.on_github(at), &job.answer) {
                // Also when the answer could not be written: it is true on GitHub.
                self.status[at] = crate::standing(true, Some(&job.answer), self.on_github(at));
                self.asked[at] = job.answer.requests;
            } else if sent {
                // It's about something older than what is here now.
                self.forget_made(at);
            }
            self.age_due = 0;
        }
        if any {
            self.settle_orders();
            self.settle_selection();
            self.want();
            self.say_look();
        }
        any
    }
}

fn no_room() -> String {
    format!("{MOST} decisions are on their way. Wait for one to arrive")
}

/// Why decisions came back, as it was written down. Each one is read apart, so one that another version
/// wrote doesn't take the others with it.
fn back(root: &Path) -> HashMap<String, Value> {
    inbox::read(&root.join(BACK)).unwrap_or_default()
}

/// Writes down some, and takes out others unless another window wrote something newer about them.
fn write_back(root: &Path, new: &[Back], over: &[Back]) -> io::Result<()> {
    if new.is_empty() && over.is_empty() {
        return Ok(());
    }
    let _lock = inbox::lock(root, "returned.lock")?;
    let mut all = back(root);
    for b in over {
        if all.get(&b.key()).is_some_and(|v| Back::deserialize(v).is_ok_and(|there| there == *b)) {
            all.remove(&b.key());
        }
    }
    for b in new {
        all.insert(b.key(), serde_json::to_value(b)?);
    }
    let old = inbox::now().saturating_sub(OLD);
    all.retain(|_, v| v["at"].as_u64().is_none_or(|at| at >= old));
    if all.is_empty() {
        return match fs::remove_file(root.join(BACK)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    inbox::keep(root, BACK, &all)
}

const PUSHED: &str = "There are new commits since you looked. Look at them first.";

/// Sends what it is given, one at a time. `wake` is called when one is done.
pub fn watch(root: &Path, gh: impl Fn() -> Option<Gh> + Send + 'static, wake: Waker) -> Line {
    let (send, jobs) = channel::<Job>();
    let (tell, done) = channel();
    let root = root.to_owned();
    thread::spawn(move || {
        for job in jobs {
            if tell.send(carry(gh(), &root, &job)).is_err() {
                return;
            }
            wake();
        }
    });
    Line { send, done }
}

/// Sends one, and says how that went.
pub fn carry(gh: Option<Gh>, root: &Path, job: &Job) -> Done {
    let mut now = None;
    let end = match gh {
        Some(gh) => deliver(&gh, root, job, &mut now),
        None => Err(not(job, Trouble::Missing.say() + ".")),
    };
    let warnings = now.as_ref().and_then(|n| n.warnings.clone()).unwrap_or_default();
    Done { id: job.id, end, warnings, now: now.map(|n: Now| (n.pull, n.state)) }
}

/// It came back before being sent. That says nothing about one that was sent before and got lost.
fn not(job: &Job, why: String) -> Failure {
    match &job.before {
        Some(f) if f.unsure() => Failure { what: UNSURE.into(), why: format!("{why} An earlier try may have arrived.") },
        _ => plain(job, why),
    }
}

fn plain(job: &Job, why: String) -> Failure {
    Failure { what: job.act.not().into(), why }
}

/// One window at a time, from looking until the answer is written: the next one then sees that it is
/// done already. If Twoup ends halfway, the system lets go of it once `gh` has ended too.
fn lock(root: &Path) -> std::io::Result<File> {
    fs::create_dir_all(root)?;
    let f = File::options().create(true).truncate(false).read(true).write(true).open(root.join("outbox.lock"))?;
    let start = Instant::now();
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(f),
            // A `gh` that hangs without anybody to end it can't hold everything up forever.
            Err(TryLockError::WouldBlock) if start.elapsed() < TURN => thread::sleep(Duration::from_millis(20)),
            Err(TryLockError::WouldBlock) => return Err(std::io::Error::other("another one is still being sent")),
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
}

fn deliver(gh: &Gh, root: &Path, job: &Job, last: &mut Option<Now>) -> Result<String, Failure> {
    let hold = lock(root).map_err(|e| not(job, format!("Twoup could not make sure that no other window sends it too: {e}.")))?;
    let p = &job.pull;
    fn look<'a>(gh: &Gh, job: &Job, last: &'a mut Option<Now>) -> Result<&'a Now, Trouble> {
        Ok(last.insert(gh.now(&job.pull, &job.login)?))
    }
    // Once GitHub has answered, what was sent before, if anything, isn't there. But of the reviews only
    // the last one is known, so an earlier one may still be.
    let came = if job.act == Act::Merge { plain } else { not };
    for left in (0..TRIES).rev() {
        let now = look(gh, job, last).map_err(|t| not(job, explain(&t, &job.act)))?;
        if done(job, now) {
            return Ok(written(root, job));
        }
        if job.act == Act::Merge && now.state == State::Open && now.pull.fits == Fits::Unknown && left > 0 {
            // It works it out because it was asked.
            thread::sleep(REST);
            continue;
        }
        if now.login != job.login {
            // Somebody else's answer says nothing about what this person sent before.
            return Err(not(job, refusal(job, now).unwrap_or_default()));
        }
        refusal(job, now).map_or(Ok(()), |why| Err(came(job, why)))?;
        break;
    }
    let method = last.as_ref().map_or("merge", |n| n.method);
    let sent = match &job.act {
        Act::Merge => gh.merge(p, method, &hold),
        Act::Approve => gh.review(p, "APPROVE", "", &hold),
        // GitHub doesn't let anyone request changes on their own.
        Act::Request(_) => gh.review(p, if p.mine { "COMMENT" } else { "REQUEST_CHANGES" }, &body(job), &hold),
    };
    match sent {
        Ok(()) => return Ok(written(root, job)),
        Err(t @ (Trouble::Missing | Trouble::SignedOut | Trouble::Limited(_))) => return Err(came(job, explain(&t, &job.act))),
        Err(t @ Trouble::Refused(s, _)) if s != 408 => {
            // What is on screen may be old news by now.
            let _ = look(gh, job, last);
            return Err(came(job, explain(&t, &job.act)));
        }
        Err(_) => {}
    }
    // It may have arrived and only the answer got lost. Asking tells; sending again could do it twice.
    let mut open = false;
    for i in 0..TRIES {
        if i > 0 {
            thread::sleep(REST);
        }
        match look(gh, job, last) {
            Ok(now) if done(job, now) => return Ok(written(root, job)),
            Ok(_) => open = true,
            Err(_) => {}
        }
    }
    let why = if open { "GitHub gave no answer and doesn't show it. It was sent once and not again." } else { "The connection was lost while it was being sent, so it may have arrived. Twoup checks before sending anything again." };
    Err(Failure { what: UNSURE.into(), why: why.into() })
}

/// GitHub has it already: from here, from another window, or from its own page.
fn done(job: &Job, now: &Now) -> bool {
    if now.login != job.login {
        return false;
    }
    // A review stays with its commit, also when there are newer ones.
    let said = |state: &str| now.review.as_ref().is_some_and(|(s, b, at)| s == state && *at == job.pull.head_sha && (job.act == Act::Approve || b.trim() == body(job).trim()));
    match job.act {
        Act::Merge => now.state == State::Merged && now.pull.head_sha == job.pull.head_sha,
        Act::Approve => said("APPROVED"),
        Act::Request(_) => said(if job.pull.mine { "COMMENTED" } else { "CHANGES_REQUESTED" }),
    }
}

/// Names every warning that is not among the `known` ones: a yes to what this says covers them all.
fn unknown(all: &[Warning], known: &[Warning]) -> Option<String> {
    let mut new: Vec<String> = Vec::new();
    for w in all.iter().filter(|w| !known.iter().any(|k| k.is(w))) {
        let said = format!("{}: {}", w.who, w.said.trim_end_matches('.'));
        if !new.contains(&said) {
            new.push(said);
        }
    }
    match new.as_slice() {
        [] => None,
        [one] => Some(format!("There is a new security warning from {one}. Look at it first.")),
        many => Some(format!("There are {} new security warnings. From {}. Look at them first.", many.len(), many.join(". From "))),
    }
}

/// Why it must not be sent after all.
fn refusal(job: &Job, now: &Now) -> Option<String> {
    let (was, is) = (&job.pull, &now.pull);
    if now.login != job.login {
        return Some(format!("gh is signed in as {} now, not as {}.", now.login, job.login));
    }
    match now.state {
        State::Merged => return Some("It was merged on GitHub already.".into()),
        State::Closed => return Some("It was closed on GitHub.".into()),
        State::Open => {}
    }
    if is.head_sha != was.head_sha {
        return Some(PUSHED.into());
    }
    // The same commits are other changes there.
    if !was.base.is_empty() && is.base != was.base {
        return Some(format!("It goes into {} now, not into {}.", is.base, was.base));
    }
    if job.answer.solved(is) {
        return Some("GitHub says that is solved already.".into());
    }
    if job.act != Act::Merge {
        return None;
    }
    match &now.warnings {
        Some(all) => {
            if let Some(said) = unknown(all, &job.warned) {
                return Some(said);
            }
        }
        None if job.accepted.contains(&Doubt::Unread) => {}
        None => return Some("Twoup could not read its latest comments. Try again in a moment.".into()),
    }
    if is.draft {
        return Some("It's a draft now.".into());
    }
    if is.fits == Fits::Conflicts {
        return Some("It has conflicts now.".into());
    }
    if let Some(d) = doubts(is).into_iter().find(|d| !job.accepted.contains(d)) {
        return Some(match d {
            Doubt::Fits => "GitHub is still working out whether it has conflicts. Try again in a moment.".into(),
            d => format!("{} now. Merge it again if that's fine.", d.say()),
        });
    }
    if now.blocked {
        // An administrator could get past this without noticing.
        return Some(format!("The rules of {} don't let it in yet: a review or a check is missing.", if is.base.is_empty() { "the branch" } else { &is.base }));
    }
    None
}

fn body(job: &Job) -> String {
    if let Act::Request(r) = &job.act { r.join("\n\n") } else { String::new() }
}

/// Writes the answer down for the agent, now that GitHub has it.
fn written(root: &Path, job: &Job) -> String {
    let said = job.act.done(job.pull.number);
    match inbox::answer_late(&inbox::folder(root, &job.to.0, job.to.1), &job.answer) {
        Ok(()) => said,
        Err(e) => format!("{said}, but your agent can't read it: {e}"),
    }
}

/// Why GitHub said no, and what to do about it.
fn explain(t: &Trouble, act: &Act) -> String {
    let what = if *act == Act::Merge { "merge" } else { "review" };
    match t {
        Trouble::Missing => "GitHub CLI (gh) is missing.".into(),
        Trouble::SignedOut => "Run gh auth login and try again.".into(),
        Trouble::Offline => "Can't reach GitHub, so nothing was sent. Try again when you're back online.".into(),
        Trouble::Limited(until) => format!("GitHub's limit is used up. Try again in {} min.", until.saturating_sub(inbox::now()).div_ceil(60).max(1)),
        Trouble::Refused(403 | 404, w) => format!("Your GitHub login isn't allowed to {what} here: {}.", w.trim_end_matches('.')),
        Trouble::Refused(409, _) => PUSHED.into(),
        Trouble::Refused(_, w) => format!("GitHub said no: {}.", w.trim_end_matches('.')),
        Trouble::Other(w) => format!("GitHub could not be asked first, so nothing was sent: {}.", w.trim_end_matches('.')),
    }
}

/// The doubts in one question. The rest of a long list is for the label.
pub fn question(verb: &str, d: &[Doubt], n: u32) -> (String, String) {
    let all: Vec<String> = d.iter().map(|d| d.say().to_owned()).collect();
    match d {
        [] => (format!("{verb} #{n} on GitHub?"), format!("{verb} #{n} on GitHub?")),
        [one] => (format!("{}. {verb} anyway?", one.say()), format!("{}. {verb} anyway?", one.say())),
        [one, rest @ ..] => (format!("{} and {} more. {verb} anyway?", one.say(), rest.len()), format!("{} {verb} anyway?", flow::sentence(&all))),
    }
}

#[cfg(test)]
#[path = "outbox_tests.rs"]
mod tests;
