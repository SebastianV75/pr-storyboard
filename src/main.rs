//! Twoup: review pull requests written by agents from their evidence.

#![forbid(unsafe_code)]

mod capture;
mod cli;
mod data;
mod evidence;
mod github;
mod inbox;
mod shoot;
mod theme;
mod ui;
mod view;

use data::{Capture, Evidence, PRS, Pr, Spot, Status};
use github::{Line, Look, News, Pull, Trouble};
use inbox::{Decision, Story, Verdict};
use rune::tok::motion;
use rune::{App as RuneApp, AppSpec, Image, ImageCache, ImageLimits, Key, KeyEvent, SurfaceFit, TextEdit, Tx, WakeKey, Waker};
use rune_kit::Kit;
use rune_kit::diff::{Annotation, DiffMode, DiffState, FileDiff, LineRef, Side};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, UNIX_EPOCH};

/// How much larger than fitted a capture can be seen.
const ZOOMS: [f32; 7] = [1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];
/// Seconds the notice with Undo stays up, and how long it waits again if it was in use.
const NOTICE: f64 = 10.0;
const NOTICE_AGAIN: f64 = 4.0;
const NOTICE_WAKE: WakeKey = WakeKey::new(1);
const AGE_WAKE: WakeKey = WakeKey::new(2);
/// The least seconds between two refreshes of the ages, however many stories there are.
const AGE_REST: u64 = 30;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Only(Status),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListEntry {
    Group(Status),
    Pr(usize),
}

#[derive(Default)]
pub struct ListCache {
    fingerprint: u64,
    valid: bool,
    entries: Vec<ListEntry>,
    /// Which PR of the list each entry is, from 1. Headings are none.
    positions: Rc<[Option<usize>]>,
}

/// What is known from GitHub besides the pull requests themselves.
#[derive(Default)]
pub struct Github {
    line: Option<Line>,
    /// Another window is being used.
    aside: bool,
    /// How the window was looked at when the background was last told.
    look: Look,
    /// It is being read for the first time.
    pub connecting: bool,
    /// The list as it was read last, without its PRs: those are in the window.
    pub inbox: Option<github::Inbox>,
    /// Why the last read failed.
    pub trouble: Option<Trouble>,
    /// What only an open PR needs, for each one opened. The code is in `App::diffs`.
    pub details: HashMap<usize, Details>,
    /// Rows whose PR is no longer open there.
    closed: HashSet<usize>,
    /// Goes up with every change, for what is drawn from here.
    pub version: u32,
}

#[derive(Default)]
pub struct Details {
    /// The commit the code shown is from. Nothing until it is read.
    pub head: Option<String>,
    pub checks: Vec<github::Check>,
    /// The commit the checks are about.
    pub checked: String,
    pub notes: Vec<github::Note>,
    pub trouble: Option<Trouble>,
}

pub struct App {
    /// The samples, then what agents sent and what is on GitHub, in the order it came. A PR keeps
    /// its place, so an index is good for as long as the window is open.
    pub prs: Vec<&'static Pr>,
    pub stories: Vec<Story>,
    /// Where each story is in `prs`.
    places: Vec<usize>,
    pub github: Github,
    /// The samples are in the list. They leave it once there are real PRs.
    pub samples: bool,
    /// The folder shared with agents.
    pub root: PathBuf,
    arrivals: Option<Receiver<Vec<Story>>>,
    /// The folder has been read once.
    loaded: bool,
    images: ImageCache,
    /// The open PR's captures, before and after. Letting go of one frees it.
    pub shots: [Option<Image>; 2],
    /// The same captures with all their pixels, once they are looked at up close.
    pub sharp: [Option<Image>; 2],
    /// The captures wait for the first frame, which tells the scale to decode them at.
    shots_wait: bool,
    /// Something that went wrong, said once.
    pub problem: Option<String>,
    /// The open PR changed while it was being read.
    pub news: Option<String>,
    /// The changed part `n` went to last, on a capture nobody has judged.
    pub spot: Option<usize>,
    pub status: Vec<Status>,
    /// What was asked of the agent, per PR.
    pub asked: Vec<Vec<String>>,
    pub filter: Filter,
    pub repo: Option<&'static str>,
    pub sel: usize,
    pub tab: usize,
    /// The finding pointed at, in the list and on the evidence.
    pub focus: usize,
    /// Where the before/after divider sits, 0 to 1.
    pub split: f32,
    pub side_by_side: bool,
    /// How much larger than fitted the capture is drawn.
    pub zoom: f32,
    /// The point of the capture in the middle of its frame, 0 to 1 each way. Before and after share it.
    pub at: [f32; 2],
    /// Where `at` was when a drag began, or nothing if the drag moves the divider.
    pub grab: Option<[f32; 2]>,
    /// The room the last frame had for captures: width, and height when zoomed in.
    pub room: Cell<[f32; 2]>,
    /// How far down the capture the middle of the window is, 0 to 1.
    pub seen: Cell<f32>,
    /// The mark under the pointer, whose label shows whole.
    pub lit: Option<usize>,
    pub hover: Option<usize>,
    pub diffs: Vec<DiffState>,
    pub composing: bool,
    pub include: Vec<bool>,
    pub note: TextEdit,
    /// Requests left unfinished or just sent, per PR: what was ticked and what was written.
    drafts: HashMap<usize, (Vec<bool>, String)>,
    /// Merge was pressed on a PR that still has findings.
    pub confirming: bool,
    pub undo: Option<(usize, Status, String)>,
    /// The notice that offers it is up. `z` works after it goes.
    pub notice: bool,
    /// When the notice goes. Unset until `poll` sees it.
    notice_due: Option<f64>,
    /// The pointer is on the notice.
    pub held: bool,
    /// When an age in the list next reads differently, in seconds since 1970. 0 finds out.
    age_due: u64,
    /// `None` follows the system.
    pub dark: Option<bool>,
    /// Where choices are kept. Unset outside the real window, so pictures and tests leave no trace.
    prefs: Option<PathBuf>,
    /// `None` shows it when the window is wide enough.
    pub sidebar: Option<bool>,
    /// Whether the last frame drew the sidebar, so a toggle always changes what is on screen.
    pub sidebar_shown: Cell<bool>,
    /// The window has room for the sidebar. Without it, the sidebar opens over the list.
    pub wide: Cell<bool>,
    /// The list is scrolled to its start.
    pub list_top: Cell<bool>,
    /// Came in while the window was open and hasn't been opened yet.
    pub arrived: HashSet<usize>,
    /// Last observed window scale factor, used to decode captures at display resolution. Zero
    /// until the first frame.
    pub scale: Cell<f32>,
    pub list_cache: RefCell<ListCache>,
    pub kits: [Kit; 2],
}

impl App {
    fn new() -> App {
        let mut s = App {
            prs: PRS.iter().collect(),
            stories: Vec::new(),
            places: Vec::new(),
            github: Github::default(),
            samples: true,
            root: inbox::root(),
            arrivals: None,
            loaded: false,
            images: ImageCache::new(Arc::new(|| {})).with_default_limits(image_limits()),
            shots: [None, None],
            sharp: [None, None],
            shots_wait: false,
            problem: None,
            news: None,
            spot: None,
            status: PRS.iter().map(sample_status).collect(),
            asked: PRS.iter().map(|p| p.working_on.iter().map(|w| w.to_string()).collect()).collect(),
            filter: Filter::All,
            repo: None,
            sel: 0,
            tab: 0,
            focus: 0,
            split: 0.5,
            side_by_side: false,
            zoom: 1.0,
            at: [0.5, 0.5],
            grab: None,
            room: Cell::new([1040.0, 640.0]),
            seen: Cell::new(0.5),
            lit: None,
            hover: None,
            diffs: PRS.iter().map(diff_of).collect(),
            composing: false,
            include: Vec::new(),
            note: TextEdit::new(""),
            drafts: HashMap::new(),
            confirming: false,
            undo: None,
            notice: false,
            notice_due: None,
            held: false,
            age_due: 0,
            dark: None,
            prefs: None,
            sidebar: None,
            sidebar_shown: Cell::new(true),
            wide: Cell::new(true),
            list_top: Cell::new(true),
            arrived: HashSet::new(),
            scale: Cell::new(0.0),
            list_cache: RefCell::new(ListCache::default()),
            kits: [theme::kit(false), theme::kit(true)],
        };
        s.open(0);
        s
    }

    pub fn pr(&self) -> &'static Pr {
        self.prs[self.sel]
    }

    pub fn evidence(&self) -> Evidence {
        self.pr().evidence[self.tab]
    }

    /// Fast fingerprint of the list's inputs so cached entries stay exact even if tests mutate `status`.
    pub fn list_fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut mix = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x100000001b3);
        };
        let status_tag = |st: Status| match st {
            Status::New => 1u64,
            Status::Decision => 2,
            Status::Ready => 3,
            Status::Agent => 4,
            Status::Merged => 5,
        };
        mix(match self.filter {
            Filter::All => 0,
            Filter::Only(st) => status_tag(st),
        });
        if let Some(r) = self.repo {
            mix(r.len() as u64);
            for &b in r.as_bytes() {
                mix(b as u64);
            }
        } else {
            mix(0xff);
        }
        mix(self.prs.len() as u64);
        for (&st, &p) in self.status.iter().zip(&self.prs) {
            mix(status_tag(st));
            mix(p.uid() as u64);
        }
        h
    }

    pub fn ensure_list_cache(&self) -> (u64, usize) {
        let fp = self.list_fingerprint();
        let mut cache = self.list_cache.borrow_mut();
        if !cache.valid || cache.fingerprint != fp {
            cache.entries.clear();
            let mut group = None;
            for g in [Status::New, Status::Decision, Status::Ready, Status::Agent] {
                if self.filter != Filter::All && self.filter != Filter::Only(g) {
                    continue;
                }
                for i in 0..self.prs.len() {
                    if self.status[i] != g || !self.repo.is_none_or(|r| self.prs[i].repo == r) {
                        continue;
                    }
                    if self.filter == Filter::All && group != Some(g) {
                        cache.entries.push(ListEntry::Group(g));
                        group = Some(g);
                    }
                    cache.entries.push(ListEntry::Pr(i));
                }
            }
            let mut n = 0;
            cache.positions = cache
                .entries
                .iter()
                .map(|e| {
                    matches!(e, ListEntry::Pr(_)).then(|| {
                        n += 1;
                        n
                    })
                })
                .collect();
            cache.fingerprint = fp;
            cache.valid = true;
        }
        (fp, cache.entries.len())
    }

    pub fn list_positions(&self) -> Rc<[Option<usize>]> {
        self.list_cache.borrow().positions.clone()
    }

    pub fn list_entry(&self, idx: usize) -> ListEntry {
        self.list_cache.borrow().entries[idx]
    }

    pub fn list_entry_key(&self, idx: usize) -> String {
        match self.list_entry(idx) {
            ListEntry::Group(st) => format!("group-{}", group_label(st)),
            ListEntry::Pr(i) => format!("pr-{}", self.prs[i].key()),
        }
    }

    /// The PRs in view, grouped the way the list shows them.
    pub fn visible(&self) -> Vec<usize> {
        self.ensure_list_cache();
        self.list_cache
            .borrow()
            .entries
            .iter()
            .filter_map(|&e| match e {
                ListEntry::Pr(i) => Some(i),
                ListEntry::Group(_) => None,
            })
            .collect()
    }

    /// Whether the open PR is in the list. It isn't when the view is empty.
    pub fn listed(&self) -> bool {
        self.ensure_list_cache();
        self.list_cache.borrow().entries.contains(&ListEntry::Pr(self.sel))
    }

    pub fn count(&self, st: Option<Status>) -> usize {
        self.count_in(st, None)
    }

    /// How many PRs a view would list.
    pub fn count_in(&self, st: Option<Status>, repo: Option<&str>) -> usize {
        let open = self.status.iter().zip(&self.prs).filter(|(s, _)| **s != Status::Merged && st.is_none_or(|w| w == **s));
        open.filter(|(_, p)| repo.is_none_or(|r| p.repo == r)).count()
    }

    /// Repositories with something open, and the one picked even if it has nothing left.
    pub fn repos(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        for (p, &st) in self.prs.iter().zip(&self.status) {
            if (st != Status::Merged || self.repo == Some(p.repo)) && !v.contains(&p.repo) {
                v.push(p.repo);
            }
        }
        v
    }

    /// Takes in what the shared folder holds now. Returns whether anything changed.
    pub fn receive(&mut self, now: Vec<Story>) -> bool {
        let mut changed = false;
        for i in 0..self.stories.len() {
            let old = &self.stories[i];
            let at = self.places[i];
            if old.revision > 0 && !now.iter().any(|n| (n.pr, &n.repo) == (old.pr, &old.repo)) {
                // Its folder is gone. Revision 0 lets it come back later.
                self.stories[i].revision = 0;
                match self.on_github(at) {
                    Some(g) => self.place(at, Some(g)),
                    None => self.status[at] = Status::Merged,
                }
                self.undo.take_if(|u| u.0 == at);
                changed = true;
            }
        }
        for n in now {
            let known = self.stories.iter().position(|o| (o.pr, &o.repo) == (n.pr, &n.repo));
            if known.is_some_and(|i| self.stories[i] == n) {
                continue;
            }
            changed = true;
            let kind = Some(self.evidence().name());
            let row = known.map(|i| self.places[i]).or_else(|| self.row_named(&n.repo, n.pr));
            let on_github = row.and_then(|at| self.on_github(at));
            let pr = n.to_pr(&self.root);
            let pr: &'static Pr = Box::leak(Box::new(if let Some(g) = on_github { g.dress(pr) } else { pr }));
            let decision = n.decision(&self.root);
            let status = standing(Some(decision.as_ref()), on_github);
            let asked = decision.map(|d| d.requests).unwrap_or_default();
            if let Some(at) = row {
                if self.status[at] == Status::Agent {
                    // That request was answered.
                    self.drafts.remove(&at);
                }
                let revision = n.revision;
                if let Some(i) = known {
                    self.stories[i] = n;
                } else {
                    self.stories.push(n);
                    self.places.push(at);
                }
                self.prs[at] = pr;
                self.status[at] = status;
                self.asked[at] = asked;
                self.undo.take_if(|u| u.0 == at);
                if self.sel != at {
                    self.arrived.insert(at);
                }
                if self.sel == at {
                    // A note being written stays, and so does the kind of evidence being read.
                    self.load_shots();
                    let kind = kind.filter(|_| status == Status::New);
                    self.show(pr.evidence.iter().position(|e| Some(e.name()) == kind).unwrap_or(0));
                    self.news = kind.map(|_| if known.is_some() { format!("Updated just now to revision {revision}") } else { format!("{} sent its evidence", pr.agent) });
                }
            } else {
                self.arrived.insert(self.prs.len());
                self.stories.push(n);
                self.places.push(self.prs.len());
                self.add(pr, status, asked);
            }
        }
        if changed {
            self.age_due = 0;
            self.settle_selection();
        }
        changed
    }

    fn add(&mut self, pr: &'static Pr, status: Status, asked: Vec<String>) {
        self.prs.push(pr);
        self.status.push(status);
        self.asked.push(asked);
        self.diffs.push(diff_of(pr));
    }

    /// The story the row shows, if an agent sent one and its folder is still there.
    pub fn story(&self, at: usize) -> Option<&Story> {
        self.places.iter().zip(&self.stories).find(|(p, s)| **p == at && s.revision > 0).map(|(_, s)| s)
    }

    /// The row's pull request, if it is open on GitHub.
    pub fn on_github(&self, at: usize) -> Option<&'static Pull> {
        self.prs[at].github.filter(|_| !self.github.closed.contains(&at))
    }

    /// Twoup reads GitHub and doesn't write to it yet, so this one can only be decided there. An
    /// agent's story still takes an answer: that one stays on this machine.
    pub fn read_only(&self) -> bool {
        self.on_github(self.sel).is_some() && (self.story(self.sel).is_none() || self.status[self.sel] != Status::New)
    }

    /// The row on GitHub an agent's story belongs to. Nothing if two could be meant.
    fn row_named(&self, repo: &str, number: u32) -> Option<usize> {
        let mut rows = (0..self.prs.len()).filter(|&at| self.on_github(at).is_some_and(|g| g.named(repo, number)));
        rows.next().filter(|&at| rows.next().is_none() && self.story(at).is_none())
    }

    /// Draws a row again from what is known now: its story, and `g` if it is open on GitHub.
    fn place(&mut self, at: usize, g: Option<&Pull>) {
        let story = self.story(at);
        let pr = match (story, g) {
            (Some(s), Some(g)) => g.dress(s.to_pr(&self.root)),
            (Some(s), None) => s.to_pr(&self.root),
            (None, Some(g)) => g.dress(g.blank()),
            // Closed there, and nobody here has it: only its row stays, out of the list.
            (None, None) => {
                self.status[at] = Status::Merged;
                self.github.closed.insert(at);
                return;
            }
        };
        let decision = story.map(|s| s.decision(&self.root));
        self.status[at] = standing(decision.as_ref().map(Option::as_ref), g);
        let was = (self.prs[at].repo, self.on_github(at).map(|g| &g.head_sha));
        self.prs[at] = Box::leak(Box::new(pr));
        self.github.closed.remove(&at);
        if self.repo == Some(was.0) && was.0 != self.prs[at].repo && !self.prs.iter().any(|p| p.repo == was.0) {
            // The same repository, now by its whole name.
            self.repo = Some(self.prs[at].repo);
        }
        if self.sel == at {
            if self.tab >= self.prs[at].evidence.len() {
                self.show(0);
            }
            if was.1.is_some() && g.is_some() && g.map(|g| &g.head_sha) != was.1 {
                self.news = Some(format!("New commits on #{}", self.prs[at].id));
            }
        }
    }

    /// Asks for the open PR's code, checks and comments. Only what changed since is read.
    fn want(&self) {
        if let (Some(g), Some(line)) = (self.on_github(self.sel), &self.github.line) {
            let _ = line.want.send(g.clone());
        }
    }

    /// Tells the background how the window is looked at, so it only reads GitHub for someone.
    pub fn look(&mut self, visible: bool, aside: bool) {
        let look = match (visible, aside) {
            (false, _) => Look::Away,
            (true, true) => Look::Aside,
            (true, false) => Look::Here,
        };
        self.github.aside = aside;
        if std::mem::replace(&mut self.github.look, look) != look {
            self.say_look();
        }
    }

    fn say_look(&self) {
        if let Some(line) = &self.github.line {
            let _ = line.look.send(self.github.look);
        }
    }

    /// The samples leave the list, or come back if there is nothing real to show.
    fn show_samples(&mut self, on: bool) {
        if std::mem::replace(&mut self.samples, on) == on {
            return;
        }
        for (i, p) in PRS.iter().enumerate() {
            self.status[i] = if on { sample_status(p) } else { Status::Merged };
        }
        self.undo.take_if(|u| u.0 < PRS.len());
    }

    /// Takes in what came from GitHub. Returns whether anything on screen changed.
    pub fn hear(&mut self, news: News) -> bool {
        self.github.version += 1;
        match news {
            News::Trouble(t) => {
                self.github.connecting = false;
                self.github.trouble = Some(t);
                if self.github.inbox.is_none() {
                    self.show_samples(true);
                    self.settle_selection();
                }
            }
            News::Inbox(i) => self.take_inbox(i),
            News::Pull { pull, detail, trouble } => {
                let Some(at) = (0..self.prs.len()).find(|&at| self.on_github(at).is_some_and(|g| g.same(&pull))) else { return false };
                let d = self.github.details.entry(at).or_default();
                let same = d.trouble == trouble && detail.is_none();
                d.trouble = trouble;
                if let Some(new) = detail {
                    (d.checks, d.checked, d.notes) = (new.checks, new.checked, new.notes);
                    d.head = Some(new.head).filter(|h| !h.is_empty());
                    // Setting the same code again would scroll it back to the start.
                    if self.diffs[at].files() != new.files {
                        self.diffs[at] = diff_with(new.files);
                    }
                }
                return !same;
            }
        }
        true
    }

    fn take_inbox(&mut self, mut now: github::Inbox) {
        let first = self.github.inbox.is_none();
        self.github.connecting = false;
        self.github.trouble = None;
        let read = (self.sel, self.listed());
        self.show_samples(false);
        for at in PRS.len()..self.prs.len() {
            if self.on_github(at).is_some_and(|g| !now.pulls.iter().any(|n| n.same(g))) {
                self.github.details.remove(&at);
                self.place(at, None);
            }
        }
        let pulls = std::mem::take(&mut now.pulls);
        for p in &pulls {
            let of = |s: &App, closed: bool| (0..s.prs.len()).find(|&at| s.prs[at].github.is_some_and(|g| g.same(p)) && s.github.closed.contains(&at) == closed);
            let told = |s: &App| {
                // One that leaves the owner out could be about two of these.
                let row = (PRS.len()..s.prs.len()).find(|&at| s.on_github(at).is_none() && s.story(at).is_some_and(|t| p.named(&t.repo, t.pr)))?;
                let t = s.story(row)?;
                (pulls.iter().filter(|o| o.named(&t.repo, t.pr)).count() == 1).then_some(row)
            };
            if let Some(at) = of(self, false).or_else(|| told(self)).or_else(|| of(self, true)) {
                if self.on_github(at) != Some(p) {
                    self.place(at, Some(p));
                }
                continue;
            }
            if !first {
                self.arrived.insert(self.prs.len());
            }
            let pr = Box::leak(Box::new(p.dress(p.blank())));
            self.add(pr, standing(None, Some(p)), Vec::new());
        }
        self.github.inbox = Some(now);
        self.age_due = 0;
        self.settle_selection();
        self.want();
        if read.1 && read.0 != self.sel && !first && read.0 >= PRS.len() {
            self.news = Some(format!("#{} left your GitHub list", self.prs[read.0].id));
        }
    }

    /// What the window says about GitHub under the list, when there is something to say.
    pub fn github_note(&self) -> Option<String> {
        let g = &self.github;
        let read = g.inbox.as_ref();
        if let Some(t) = &g.trouble {
            let old = read.map(|i| format!(". Read {}", view::ago(&data::age(i.read))));
            return Some(t.say() + &old.unwrap_or_default());
        }
        let i = read?;
        i.refused.as_ref().map(|r| format!("GitHub left some out: {r}")).or_else(|| (i.more > 0).then(|| format!("{} more on GitHub", i.more)))
    }

    /// Writes the answer where the agent reads it. Samples have nowhere to write it.
    fn record(&mut self, i: usize, answer: Option<(Verdict, Vec<String>)>) -> bool {
        let Some(story) = self.story(i) else { return true };
        let done = story.decide(&self.root, answer);
        self.problem = done.as_ref().err().map(|e| format!("Your answer was not saved: {e}"));
        done.is_ok()
    }

    pub fn open(&mut self, i: usize) {
        self.put_away();
        self.sel = i;
        self.arrived.remove(&i);
        (self.problem, self.news) = (None, None);
        self.load_shots();
        self.focus = 0;
        self.show(0);
        self.confirming = false;
        self.want();
        self.say_look();
    }

    /// Closes the composer and keeps what was in it, for when it opens again on this PR.
    pub fn put_away(&mut self) {
        if std::mem::take(&mut self.composing) {
            self.drafts.insert(self.sel, (std::mem::take(&mut self.include), self.note.text.to_string()));
        }
    }

    fn load_shots(&mut self) {
        // Drop the previous PR's handles first so their buffers are free before decoding the next.
        (self.shots, self.sharp) = ([None, None], [None, None]);
        let shots = self.captures();
        // Guessing it would decode a big capture at up to four times the pixels it shows.
        self.shots_wait = shots.is_some() && self.scale.get() == 0.0;
        if self.shots_wait {
            return;
        }
        let scale = self.scale.get().clamp(1.0, 4.0);
        // Captures never render wider than 1320 pt or taller than this.
        let tall = shots.map_or(0.0, |s| capture::tallest(Capture::Shots(s)));
        let load = |(path, _): &(PathBuf, [u32; 2])| self.images.file_resized(path, [1320.0, tall], scale, SurfaceFit::Fit);
        self.shots = shots.map_or([None, None], |s| [s.before.as_ref().map(load), Some(load(&s.after))]);
    }

    fn captures(&self) -> Option<&'static data::Shots> {
        self.pr().evidence.iter().find_map(|e| match e {
            Evidence::Interface(Capture::Shots(s)) => Some(*s),
            _ => None,
        })
    }

    /// Decodes the captures at their own size, for looking up close. Fitted ones show until then.
    fn load_sharp(&mut self) {
        /// A side the decoder and every graphics card take, and 96 MB.
        const SIDE: f32 = 8192.0;
        const PIXELS: f32 = 24e6;
        if self.sharp[1].is_some() {
            return;
        }
        let Some(s) = self.captures() else { return };
        let load = |(path, [w, h]): &(PathBuf, [u32; 2])| {
            let (w, h) = ((*w).max(1) as f32, (*h).max(1) as f32);
            let less = (SIDE / w.max(h)).min((PIXELS / (w * h)).sqrt()).min(1.0);
            self.images.file_resized(path, [w * less, h * less], 1.0, SurfaceFit::Fit)
        };
        self.sharp = [s.before.as_ref().map(load), Some(load(&s.after))];
    }

    /// The capture on screen, if there is one to look closer at.
    pub fn zoomable(&self) -> Option<Capture> {
        match self.evidence() {
            Evidence::Interface(c) if self.listed() && !self.broken(1) => Some(c),
            _ => None,
        }
    }

    /// How the capture on screen is laid out.
    pub fn fit(&self, c: Capture) -> evidence::Fit {
        evidence::Fit::new(c, self.room.get(), self.zoom, self.side_by_side && capture::has_before(c))
    }

    /// The next zoom in (1) or out (-1), if there is one.
    pub fn next_zoom(&self, by: i32) -> Option<f32> {
        let most = evidence::most_zoom(self.zoomable()?, self.room.get()[0]);
        if by > 0 { ZOOMS.into_iter().find(|&z| z > self.zoom && z <= most) } else { ZOOMS.into_iter().rev().find(|&z| z < self.zoom) }
    }

    /// Looks closer (1), from further away (-1) or at the whole capture (0). Returns whether it could.
    pub fn zoom(&mut self, by: i32) -> bool {
        let Some(c) = self.zoomable() else { return false };
        let to = if by == 0 { Some(1.0) } else { self.next_zoom(by) };
        let Some(to) = to.filter(|&z| z != self.zoom) else { return false };
        if self.zoom == 1.0 {
            self.at = self.of_interest(c);
            self.load_sharp();
        }
        self.zoom = to;
        true
    }

    /// Where looking closer starts: the part pointed at if it is in view, or the middle of the view.
    fn of_interest(&self, c: Capture) -> [f32; 2] {
        let marks = capture::marks(c);
        let m = marks.iter().enumerate().find(|(i, m)| marks.len() == 1 || self.spot == Some(*i) || m.spot == Spot::Finding(self.focus));
        let (_, h) = capture::size(c);
        let shown = self.fit(c).h;
        m.map(|(_, m)| middle(c, m.rect)).filter(|at| (at[1] - self.seen.get()).abs() * shown <= 320.0 && h > 0.0).unwrap_or([0.5, self.seen.get()])
    }

    /// Moves the capture under its frame, by a part of what the frame shows.
    pub fn pan(&mut self, by: [f32; 2]) {
        let Some(c) = self.zoomable() else { return };
        let f = self.fit(c);
        self.at = f.held([self.at[0] + by[0] * f.vw / f.w, self.at[1] + by[1] * f.vh / f.h]);
    }

    /// Brings `rect` of the capture into its frame and out from under the "before" side.
    fn uncover(&mut self, c: Capture, rect: [f32; 4]) {
        if self.zoom > 1.0 {
            self.at = self.fit(c).held(middle(c, rect));
        }
        let f = self.fit(c);
        let x = (rect[0] / capture::size(c).0 * f.w - f.offset(self.at)[0]) / f.vw;
        self.split = self.split.min((x - 0.04).max(0.0));
    }

    /// The open PR's capture, before (0) or after (1), could not be read.
    pub fn broken(&self, side: usize) -> bool {
        self.shots[side].as_ref().is_some_and(|i| i.error().is_some())
    }

    pub fn show(&mut self, tab: usize) {
        self.tab = tab;
        self.hover = None;
        self.spot = None;
        self.lit = None;
        self.split = 0.5;
        (self.zoom, self.at, self.grab) = (1.0, [0.5, 0.5], None);
        if let Evidence::Interface(c @ Capture::Shots(_)) = self.evidence() {
            // Every change starts uncovered; dragging right brings the old page back over it.
            let first = capture::marks(c).iter().map(|m| m.rect[0]).fold(f32::MAX, f32::min);
            self.split = self.split.min((first / capture::size(c).0 - 0.03).max(0.0));
        }
        self.side_by_side = match self.evidence() {
            Evidence::Interface(Capture::DatePicker) => true,
            // Portrait captures fit next to each other.
            Evidence::Interface(c) => capture::size(c).0 < capture::size(c).1,
            _ => false,
        };
    }

    /// Points at a finding, opening the evidence that shows it.
    pub fn point(&mut self, f: usize) {
        let at = self.pr().findings[f].evidence;
        if at != self.tab {
            self.show(at);
        }
        self.focus = f;
        // Uncover the spot if the "before" side is over it.
        if let Evidence::Interface(c) = self.evidence()
            && let Some(m) = capture::marks(c).iter().find(|m| m.spot == Spot::Finding(f))
        {
            self.uncover(c, m.rect);
        }
    }

    /// Uncovers the next part that changed, on a PR without findings. Returns which one.
    pub fn next_change(&mut self) -> Option<usize> {
        let c = self.pr().evidence.iter().position(|e| matches!(e, Evidence::Interface(Capture::Shots(_))))?;
        let Evidence::Interface(shots) = self.pr().evidence[c] else { return None };
        let marks = capture::marks(shots);
        if marks.is_empty() {
            return None;
        }
        let last = self.spot;
        if c != self.tab {
            self.show(c);
        }
        let at = last.map_or(0, |i| (i + 1) % marks.len());
        self.spot = Some(at);
        self.uncover(shots, marks[at].rect);
        Some(at)
    }

    pub fn step(&mut self, by: i32) {
        let v = self.visible();
        let Some(at) = v.iter().position(|&i| i == self.sel) else {
            if let Some(&first) = v.first() {
                self.open(first);
            }
            return;
        };
        let to = (at as i32 + by).clamp(0, v.len() as i32 - 1) as usize;
        if to != at {
            self.open(v[to]);
        }
    }

    pub fn set_filter(&mut self, f: Filter) {
        self.filter = f;
        self.settle_selection();
    }

    /// Keeps the open PR if the list still has it, and opens the first one if not.
    pub fn settle_selection(&mut self) {
        let v = self.visible();
        if v.contains(&self.sel) {
            return;
        }
        if let Some(&first) = v.first() {
            self.open(first);
        } else {
            self.put_away();
            self.confirming = false;
        }
    }

    fn leave_with(&mut self, to: Status, said: String) {
        let at = self.visible().iter().position(|&i| i == self.sel).unwrap_or(0);
        self.undo = Some((self.sel, self.status[self.sel], said));
        (self.notice, self.notice_due, self.held) = (true, None, false);
        self.status[self.sel] = to;
        self.put_away();
        self.confirming = false;
        // Whatever took its place in the list is next.
        let v = self.visible();
        if !v.contains(&self.sel)
            && let Some(&next) = v.get(at).or(v.last())
        {
            self.open(next);
        }
    }

    /// Says why nothing happens, if nothing can.
    fn refuse(&mut self) -> bool {
        let no = self.read_only();
        if no {
            self.news = Some("Twoup only reads GitHub for now. Press O to decide it there".into());
        }
        no
    }

    pub fn merge(&mut self) {
        if !self.listed() || !matches!(self.status[self.sel], Status::New | Status::Decision | Status::Ready) || self.refuse() {
            return;
        }
        if self.status[self.sel] == Status::Decision && !self.confirming {
            self.confirming = true;
            self.put_away();
            return;
        }
        if self.record(self.sel, Some((Verdict::Approved, Vec::new()))) {
            let did = if self.status[self.sel] == Status::New { "Approved" } else { "Merged" };
            let g = self.on_github(self.sel);
            let only = if g.is_some() { " here, not on GitHub" } else { "" };
            self.leave_with(approved(g), format!("{did} #{}{only}", self.pr().id));
        }
    }

    pub fn compose(&mut self, tx: &mut Tx) {
        if !self.listed() || !matches!(self.status[self.sel], Status::New | Status::Decision | Status::Ready) || self.refuse() {
            return;
        }
        if !self.composing {
            self.composing = true;
            self.confirming = false;
            let (include, note) = self.drafts.remove(&self.sel).unwrap_or_default();
            let n = self.pr().findings.len();
            self.include = if include.len() == n { include } else { vec![true; n] };
            self.note = TextEdit::new(note);
        }
        tx.focus_when_shown_in("note", "input", true);
    }

    pub fn can_send(&self) -> bool {
        self.include.iter().any(|&b| b) || !self.note.text.trim().is_empty()
    }

    pub fn send(&mut self) {
        if !self.composing || !self.can_send() {
            return;
        }
        let pr = self.pr();
        let mut said: Vec<String> =
            pr.findings.iter().zip(&self.include).filter(|(_, on)| **on).map(|(f, _)| f.request.to_owned()).collect();
        let note = self.note.text.trim().to_owned();
        if !note.is_empty() {
            said.push(note);
        }
        if !self.record(self.sel, Some((Verdict::Changes, said.clone()))) {
            return;
        }
        self.asked[self.sel] = said;
        let to = if pr.added.is_some() { "Ready for" } else { "Sent to" };
        self.leave_with(Status::Agent, format!("{to} {}", pr.agent));
    }

    pub fn undo(&mut self) {
        if let Some((i, st, said)) = self.undo.take() {
            if !self.record(i, None) {
                self.undo = Some((i, st, said));
                return;
            }
            if self.status[i] == Status::Agent {
                self.asked[i].clear();
            }
            self.status[i] = st;
            self.age_due = 0;
            if !self.visible().contains(&i) {
                self.filter = Filter::All;
                self.repo = None;
            }
            self.open(i);
        }
    }

    pub fn toggle_sidebar(&mut self) {
        let show = !self.sidebar_shown.get();
        // Back to what fits the window by itself, so resizing decides again.
        self.sidebar = (show != self.wide.get()).then_some(show);
    }

    fn flip(&mut self) {
        if matches!(self.evidence(), Evidence::Interface(c) if capture::has_before(c)) {
            self.side_by_side = false;
            self.split = if self.split < 0.5 { 1.0 } else { 0.0 };
        }
    }
}

/// The middle of a part of the capture, 0 to 1 each way.
fn middle(c: Capture, [x, y, w, h]: [f32; 4]) -> [f32; 2] {
    let (cw, ch) = capture::size(c);
    [((x + w / 2.0) / cw).clamp(0.0, 1.0), ((y + h / 2.0) / ch).clamp(0.0, 1.0)]
}

/// Full page captures pass the 8192 pixels a side the decoder takes by default. They are read row by
/// row into the size they are shown at, so the memory they end up taking is the same.
fn image_limits() -> ImageLimits {
    ImageLimits::default().with_gpu_only(true).with_max_source_side(32_768).with_max_source_pixels(1 << 28)
}

fn sample_status(p: &Pr) -> Status {
    match (p.working_on, p.findings.is_empty()) {
        (Some(_), _) => Status::Agent,
        (_, true) => Status::Ready,
        _ => Status::Decision,
    }
}

/// Where a PR belongs: by the answer to its story if it has one (`Some(None)` while it waits for
/// it), and by what GitHub says if not.
fn standing(story: Option<Option<&Decision>>, g: Option<&Pull>) -> Status {
    match (story, g) {
        (Some(None), _) => Status::New,
        (Some(Some(d)), _) if d.verdict == Verdict::Changes => Status::Agent,
        (Some(_), g) => approved(g),
        (None, Some(g)) if !g.mine => Status::New,
        (None, g) => approved(g),
    }
}

/// Where a PR goes after its evidence was approved. Yours is still open and has to be merged.
fn approved(g: Option<&Pull>) -> Status {
    match g.filter(|g| g.mine) {
        Some(g) if g.green() => Status::Ready,
        Some(_) => Status::Decision,
        None => Status::Merged,
    }
}

fn diff_with(files: Vec<FileDiff>) -> DiffState {
    let mut d = DiffState::new(files);
    d.set_mode(DiffMode::Unified);
    d
}

fn diff_of(p: &Pr) -> DiffState {
    let files = p
        .code
        .iter()
        .map(|(path, old, new)| {
            if old.is_empty() { FileDiff::between(None, Some((*path).into()), "", new) } else { FileDiff::from_texts(*path, old, new) }
        })
        .collect();
    let mut d = diff_with(files);
    d.set_annotations(p.notes.iter().map(|&(f, line, i)| Annotation::new(f, LineRef::new(Side::New, line), i.to_string())).collect());
    d
}

pub fn group_label(st: Status) -> &'static str {
    match st {
        Status::New => "To review",
        Status::Decision => "Needs your decision",
        Status::Ready => "Ready to merge",
        _ => "With the agent",
    }
}

fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        let notice = s.notice && s.undo.is_some();
        let had = s.composing || s.confirming || notice || s.problem.is_some();
        let had = had || s.news.is_some();
        view::leave_toast(s, tx);
        (s.problem, s.news) = (None, None);
        if s.composing || s.confirming {
            view::cancel(s, tx);
        } else {
            s.notice = false;
        }
        return had;
    }
    if s.composing && ev.key == Key::Enter && ev.mods.cmd {
        view::send_it(s, tx);
        return true;
    }
    if tx.text_focused() || ev.is_command_chord() || ev.mods.logo {
        return false;
    }
    if let Key::Text(k) = &ev.key {
        // Option on macOS and AltGr elsewhere type text, so they are not command chords. They are
        // needed for "[" on some keyboards, but a letter with them is not one of the shortcuts.
        if ev.mods.alt && k.chars().all(char::is_alphanumeric) {
            return false;
        }
        let k = k.to_lowercase();
        // One press, one answer: holding a key down must not decide the PRs that follow. And a
        // stray letter must not decide while a request is being written.
        if tx.key_repeat() && !matches!(k.as_str(), "j" | "k" | "+" | "=" | "-") || s.composing && matches!(k.as_str(), "a" | "m" | "z") {
            return true;
        }
    }
    if ev.mods.shift && s.zoom > 1.0 {
        let by = match ev.key {
            Key::Left => [-0.2, 0.0],
            Key::Right => [0.2, 0.0],
            Key::Up => [0.0, -0.2],
            Key::Down => [0.0, 0.2],
            _ => [0.0, 0.0],
        };
        if by != [0.0, 0.0] {
            view::pan(s, by, tx);
            return true;
        }
    }
    tx.motion(motion::SNAPPY);
    match &ev.key {
        Key::Down => view::walk(s, 1, tx),
        Key::Up => view::walk(s, -1, tx),
        Key::Text(k) => match k.to_lowercase().as_str() {
            "j" => view::walk(s, 1, tx),
            "k" => view::walk(s, -1, tx),
            "b" => s.flip(),
            "s" => s.side_by_side = !s.side_by_side,
            "+" | "=" => view::zoom(s, 1, tx),
            "-" => view::zoom(s, -1, tx),
            "0" => view::zoom(s, 0, tx),
            "a" if s.status[s.sel] == Status::New => view::merge(s, tx),
            "m" if s.status[s.sel] != Status::New => view::merge(s, tx),
            "r" => view::compose(s, tx),
            "o" if s.listed() && s.on_github(s.sel).is_some() => view::open_there(s, tx),
            "z" => view::undo(s, tx),
            "[" => view::toggle_sidebar(s, tx),
            "n" => {
                let n = s.pr().findings.len();
                if n > 0 && s.listed() {
                    view::point(s, (s.focus + 1) % n, tx);
                } else if n == 0 {
                    view::next_change(s, tx);
                }
            }
            d @ ("1" | "2" | "3") => {
                let i = d.parse::<usize>().unwrap_or(1) - 1;
                if i < s.pr().evidence.len() {
                    s.show(i);
                }
            }
            _ => return false,
        },
        _ => return false,
    }
    true
}

/// Starts watching the shared folder off the UI thread so frame 1 does no disk I/O.
fn setup(s: &mut App, wake: Waker) {
    s.images = ImageCache::new(wake.clone()).with_default_limits(image_limits());
    s.prefs = Some(s.root.clone());
    s.dark = inbox::theme(&s.root).or(s.dark);
    if !github::off() {
        // Until it is known whether there is anything real to show, no samples to take away again.
        s.github.connecting = github::find().is_some();
        s.show_samples(!s.github.connecting);
        s.github.line = Some(github::watch(&s.root, github::find, wake.clone()));
    }
    let (tx, rx) = channel();
    s.arrivals = Some(rx);
    inbox::watch(s.root.clone(), move |v| {
        let sent = tx.send(v).is_ok();
        wake();
        sent
    });
}

fn poll(s: &mut App, clock: f64, tx: &mut Tx) -> bool {
    s.look(tx.window_visible(), s.github.aside);
    let late = s.shots_wait && s.scale.get() > 0.0;
    if late {
        s.load_shots();
    }
    let arrived = take_arrivals(s, tx) | take_news(s, tx);
    if s.shots_wait {
        tx.wake_after(Duration::ZERO);
    }
    let closed = close_notice(s, clock, tx);
    // Last, so a story that just came in is counted.
    let aged = refresh_ages(s, tx);
    late || arrived || closed || aged
}

/// Takes the notice with Undo away once it has been up long enough, unless it is in use.
fn close_notice(s: &mut App, clock: f64, tx: &mut Tx) -> bool {
    if !s.notice {
        return false;
    }
    if s.undo.is_none() {
        s.notice = false;
        return false;
    }
    let due = *s.notice_due.get_or_insert(clock + NOTICE);
    if clock < due {
        tx.wake_at_key(NOTICE_WAKE, due);
        return false;
    }
    if s.held || tx.focus_within("toast") {
        s.notice_due = Some(clock + NOTICE_AGAIN);
        tx.wake_at_key(NOTICE_WAKE, clock + NOTICE_AGAIN);
        return false;
    }
    s.notice = false;
    tx.animated();
    true
}

/// Draws the ages again when one of them reads differently, and sleeps until the next one does.
fn refresh_ages(s: &mut App, tx: &mut Tx) -> bool {
    let now = inbox::now();
    if now < s.age_due {
        return false;
    }
    let first = s.age_due == 0;
    let stories = s.stories.iter().filter(|p| p.revision > 0).map(|p| p.added);
    let open = (0..s.prs.len()).filter(|&at| s.status[at] != Status::Merged).filter_map(|at| s.on_github(at)).map(|g| g.opened);
    let next = stories.chain(open).map(|added| data::next_age(now.saturating_sub(added))).min();
    let Some(next) = next else {
        s.age_due = u64::MAX;
        tx.cancel_wake(AGE_WAKE);
        return false;
    };
    s.age_due = now + next.max(AGE_REST);
    tx.wake_at_wall_time_key(AGE_WAKE, UNIX_EPOCH + Duration::from_secs(s.age_due));
    !first
}

/// What came from GitHub since the last frame.
fn take_news(s: &mut App, tx: &mut Tx) -> bool {
    let news: Vec<News> = s.github.line.iter().flat_map(|l| l.news.try_iter()).collect();
    let first = s.github.inbox.is_none();
    let rows = s.list_fingerprint();
    let changed = news.into_iter().fold(false, |c, n| s.hear(n) | c);
    if changed && first {
        tx.instant();
    } else if changed && rows != s.list_fingerprint() {
        tx.animated();
        tx.motion(motion::SETTLE);
        if s.list_top.get() {
            tx.keep_on_screen("list-rows");
        }
    }
    changed
}

/// What the watcher found since the last frame.
fn take_arrivals(s: &mut App, tx: &mut Tx) -> bool {
    let Some(v) = s.arrivals.as_ref().and_then(|r| r.try_iter().last()) else { return false };
    // Only what was already waiting at launch opens by itself. Later arrivals wait in the list.
    let fresh = !std::mem::replace(&mut s.loaded, true) && s.stories.is_empty();
    let changed = s.receive(v);
    if fresh
        && s.count(Some(Status::New)) > 0
        && let Some(&first) = s.visible().first()
    {
        tx.instant();
        s.open(first);
    } else if changed && !fresh {
        // Nobody pressed anything, so the list has to show what it did.
        tx.animated();
        tx.motion(motion::SETTLE);
        // At the start the rows open a gap for it. Further down, what is being read stays put.
        if s.list_top.get() {
            tx.keep_on_screen("list-rows");
        }
    }
    changed
}

/// For pictures: opens a story without waiting for the folder to be read.
fn story(s: &mut App, n: usize) {
    s.scale.set(2.0);
    s.receive(inbox::load_all(&s.root));
    if PRS.len() + n < s.prs.len() {
        s.open(PRS.len() + n);
        for i in s.shots.iter().flatten() {
            let _ = i.wait();
        }
    }
}

/// For pictures: opens the nth PR of the list GitHub gave last.
fn on_github(s: &mut App, n: usize) {
    if github::off() {
        return;
    }
    for news in github::kept(&s.root.clone(), n) {
        s.hear(news);
    }
    if PRS.len() + n < s.prs.len() {
        s.open(PRS.len() + n);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = cli::run(&args) {
        std::process::exit(code);
    }
    let spec = AppSpec {
        min_size: Some((960.0, 600.0)),
        fonts: &[
            include_bytes!("../assets/fonts/InterVariable.ttf"),
            include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
        ],
        families: ("Inter", "IBM Plex Mono"),
        on_key: Some(on_key),
        setup: Some(setup),
        poll: Some(poll),
        scenes: &[
            // The nth story in the inbox folder.
            ("story-1", |s| story(s, 0)),
            ("story-2", |s| story(s, 1)),
            ("story-3", |s| story(s, 2)),
            ("story-4", |s| story(s, 3)),
            ("story-3-speed", |s| {
                story(s, 2);
                s.show(1);
            }),
            ("story-1-speed", |s| {
                story(s, 0);
                s.show(1);
            }),
            // The nth PR on GitHub, as the window kept it.
            ("github-1", |s| on_github(s, 0)),
            ("github-2", |s| on_github(s, 1)),
            ("github-3", |s| on_github(s, 2)),
            ("empty-view", |s| {
                s.repo = Some("harbor-web");
                s.set_filter(Filter::Only(Status::New));
            }),
            ("sides", |s| s.side_by_side = true),
            ("zoom", |s| {
                s.zoom(1);
                s.zoom(1);
            }),
            ("zoom-sides", |s| {
                s.side_by_side = true;
                s.zoom(1);
                s.zoom(1);
            }),
            ("story-1-zoom", |s| {
                story(s, 0);
                s.zoom(1);
                s.zoom(1);
                for i in s.sharp.iter().flatten() {
                    let _ = i.wait();
                }
            }),
            ("code", |s| s.show(1)),
            ("sessions", |s| s.open(1)),
            ("webhooks", |s| s.open(2)),
            ("missing", |s| s.open(3)),
            ("speed", |s| s.open(4)),
            ("picker", |s| s.open(5)),
            ("agent", |s| s.open(6)),
            ("bundle", |s| {
                s.open(6);
                s.point(1);
            }),
            ("compose", |s| {
                s.composing = true;
                s.include = vec![true, false];
            }),
            ("confirm", |s| s.merge()),
            ("merged", |s| {
                s.open(4);
                s.merge();
            }),
        ],
        ..AppSpec::new("Twoup", (1440.0, 900.0), App::new, view::view)
    };
    // Same id as the launcher entry, so Linux desktops show its icon for the window.
    rune::set_app_id("dev.sebasval.twoup");
    RuneApp::new(spec).run();
}

#[cfg(test)]
mod perf_tests;
#[cfg(test)]
mod tests;
