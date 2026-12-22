//! PR Storyboard: review pull requests written by agents from their evidence.

#![forbid(unsafe_code)]

mod capture;
mod cli;
mod data;
mod evidence;
mod inbox;
mod shoot;
mod theme;
mod ui;
mod view;

use data::{Capture, Evidence, PRS, Pr, Spot, Status};
use inbox::{Story, Verdict};
use rune::tok::motion;
use rune::{
    App as RuneApp, AppSpec, Image, ImageCache, ImageLimits, Key, KeyEvent, SurfaceFit, TextEdit,
    Tx, WakeKey, Waker,
};
use rune_kit::Kit;
use rune_kit::diff::{Annotation, DiffMode, DiffState, FileDiff, LineRef, Side};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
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
}

pub struct App {
    /// The samples, then the stories agents sent.
    pub prs: Vec<&'static Pr>,
    pub stories: Vec<Story>,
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
    /// Last observed window scale factor, used to decode captures at display resolution.
    pub scale: Cell<f32>,
    pub list_cache: RefCell<ListCache>,
    pub kits: [Kit; 2],
}

impl App {
    fn new() -> App {
        let status = PRS
            .iter()
            .map(|p| match (p.working_on, p.findings.is_empty()) {
                (Some(_), _) => Status::Agent,
                (_, true) => Status::Ready,
                _ => Status::Decision,
            })
            .collect();
        let mut s = App {
            prs: PRS.iter().collect(),
            stories: Vec::new(),
            root: inbox::root(),
            arrivals: None,
            loaded: false,
            images: ImageCache::new(Arc::new(|| {})).with_default_limits(image_limits()),
            shots: [None, None],
            sharp: [None, None],
            problem: None,
            news: None,
            spot: None,
            status,
            asked: PRS
                .iter()
                .map(|p| p.working_on.iter().map(|w| w.to_string()).collect())
                .collect(),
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
            scale: Cell::new(2.0),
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
            cache.fingerprint = fp;
            cache.valid = true;
        }
        (fp, cache.entries.len())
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
        self.list_cache
            .borrow()
            .entries
            .contains(&ListEntry::Pr(self.sel))
    }

    pub fn count(&self, st: Option<Status>) -> usize {
        self.count_in(st, None)
    }

    /// How many PRs a view would list.
    pub fn count_in(&self, st: Option<Status>, repo: Option<&str>) -> usize {
        let open = self
            .status
            .iter()
            .zip(&self.prs)
            .filter(|(s, _)| **s != Status::Merged && st.is_none_or(|w| w == **s));
        open.filter(|(_, p)| repo.is_none_or(|r| p.repo == r))
            .count()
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
            let at = PRS.len() + i;
            if old.revision > 0 && !now.iter().any(|n| (n.pr, &n.repo) == (old.pr, &old.repo)) {
                // Its folder is gone. Revision 0 lets it come back later.
                self.stories[i].revision = 0;
                self.status[at] = Status::Merged;
                self.undo.take_if(|u| u.0 == at);
                changed = true;
            }
        }
        for n in now {
            let known = self
                .stories
                .iter()
                .position(|o| (o.pr, &o.repo) == (n.pr, &n.repo));
            if known.is_some_and(|i| self.stories[i] == n) {
                continue;
            }
            changed = true;
            let pr = n.to_pr(&self.root);
            let kind = Some(self.evidence().name());
            let (status, asked) = match n.decision(&self.root) {
                None => (Status::New, Vec::new()),
                Some(d) if d.verdict == Verdict::Approved => (Status::Merged, Vec::new()),
                Some(d) => (Status::Agent, d.requests),
            };
            if let Some(i) = known {
                let at = PRS.len() + i;
                if self.status[at] == Status::Agent {
                    // That request was answered.
                    self.drafts.remove(&at);
                }
                let revision = n.revision;
                self.stories[i] = n;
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
                    self.show(
                        pr.evidence
                            .iter()
                            .position(|e| Some(e.name()) == kind)
                            .unwrap_or(0),
                    );
                    self.news = kind.map(|_| format!("Updated just now to revision {revision}"));
                }
            } else {
                self.arrived.insert(self.prs.len());
                self.stories.push(n);
                self.prs.push(pr);
                self.status.push(status);
                self.asked.push(asked);
                self.diffs.push(diff_of(pr));
            }
        }
        if changed {
            self.age_due = 0;
            self.settle_selection();
        }
        changed
    }

    /// Writes the answer where the agent reads it. Samples have nowhere to write it.
    fn record(&mut self, i: usize, answer: Option<(Verdict, Vec<String>)>) -> bool {
        let Some(story) = i.checked_sub(PRS.len()).map(|n| &self.stories[n]) else {
            return true;
        };
        let done = story.decide(&self.root, answer);
        self.problem = done
            .as_ref()
            .err()
            .map(|e| format!("Your answer was not saved: {e}"));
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
    }

    /// Closes the composer and keeps what was in it, for when it opens again on this PR.
    pub fn put_away(&mut self) {
        if std::mem::take(&mut self.composing) {
            self.drafts.insert(
                self.sel,
                (
                    std::mem::take(&mut self.include),
                    self.note.text.to_string(),
                ),
            );
        }
    }

    fn load_shots(&mut self) {
        // Drop the previous PR's handles first so their buffers are free before decoding the next.
        (self.shots, self.sharp) = ([None, None], [None, None]);
        let shots = self.captures();
        let scale = self.scale.get().clamp(1.0, 4.0);
        // Captures never render wider than 1320 pt or taller than this.
        let tall = shots.map_or(0.0, |s| capture::tallest(Capture::Shots(s)));
        let load = |(path, _): &(PathBuf, [u32; 2])| {
            self.images
                .file_resized(path, [1320.0, tall], scale, SurfaceFit::Fit)
        };
        self.shots = shots.map_or([None, None], |s| {
            [s.before.as_ref().map(load), Some(load(&s.after))]
        });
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
            self.images
                .file_resized(path, [w * less, h * less], 1.0, SurfaceFit::Fit)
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
        evidence::Fit::new(
            c,
            self.room.get(),
            self.zoom,
            self.side_by_side && capture::has_before(c),
        )
    }

    /// The next zoom in (1) or out (-1), if there is one.
    pub fn next_zoom(&self, by: i32) -> Option<f32> {
        let most = evidence::most_zoom(self.zoomable()?, self.room.get()[0]);
        if by > 0 {
            ZOOMS.into_iter().find(|&z| z > self.zoom && z <= most)
        } else {
            ZOOMS.into_iter().rev().find(|&z| z < self.zoom)
        }
    }

    /// Looks closer (1), from further away (-1) or at the whole capture (0). Returns whether it could.
    pub fn zoom(&mut self, by: i32) -> bool {
        let Some(c) = self.zoomable() else {
            return false;
        };
        let to = if by == 0 {
            Some(1.0)
        } else {
            self.next_zoom(by)
        };
        let Some(to) = to.filter(|&z| z != self.zoom) else {
            return false;
        };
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
        let m = marks.iter().enumerate().find(|(i, m)| {
            marks.len() == 1 || self.spot == Some(*i) || m.spot == Spot::Finding(self.focus)
        });
        let (_, h) = capture::size(c);
        let shown = self.fit(c).h;
        m.map(|(_, m)| middle(c, m.rect))
            .filter(|at| (at[1] - self.seen.get()).abs() * shown <= 320.0 && h > 0.0)
            .unwrap_or([0.5, self.seen.get()])
    }

    /// Moves the capture under its frame, by a part of what the frame shows.
    pub fn pan(&mut self, by: [f32; 2]) {
        let Some(c) = self.zoomable() else { return };
        let f = self.fit(c);
        self.at = f.held([
            self.at[0] + by[0] * f.vw / f.w,
            self.at[1] + by[1] * f.vh / f.h,
        ]);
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
        self.shots[side]
            .as_ref()
            .is_some_and(|i| i.error().is_some())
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
            let first = capture::marks(c)
                .iter()
                .map(|m| m.rect[0])
                .fold(f32::MAX, f32::min);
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
            && let Some(m) = capture::marks(c)
                .iter()
                .find(|m| m.spot == Spot::Finding(f))
        {
            self.uncover(c, m.rect);
        }
    }

    /// Uncovers the next part that changed, on a PR without findings. Returns which one.
    pub fn next_change(&mut self) -> Option<usize> {
        let c = self
            .pr()
            .evidence
            .iter()
            .position(|e| matches!(e, Evidence::Interface(Capture::Shots(_))))?;
        let Evidence::Interface(shots) = self.pr().evidence[c] else {
            return None;
        };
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
        let at = self
            .visible()
            .iter()
            .position(|&i| i == self.sel)
            .unwrap_or(0);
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

    pub fn merge(&mut self) {
        if !self.listed()
            || !matches!(
                self.status[self.sel],
                Status::New | Status::Decision | Status::Ready
            )
        {
            return;
        }
        if self.status[self.sel] == Status::Decision && !self.confirming {
            self.confirming = true;
            self.put_away();
            return;
        }
        if self.record(self.sel, Some((Verdict::Approved, Vec::new()))) {
            let did = if self.status[self.sel] == Status::New {
                "Approved"
            } else {
                "Merged"
            };
            self.leave_with(Status::Merged, format!("{did} #{}", self.pr().id));
        }
    }

    pub fn compose(&mut self, tx: &mut Tx) {
        if !self.listed()
            || !matches!(
                self.status[self.sel],
                Status::New | Status::Decision | Status::Ready
            )
        {
            return;
        }
        if !self.composing {
            self.composing = true;
            self.confirming = false;
            let (include, note) = self.drafts.remove(&self.sel).unwrap_or_default();
            let n = self.pr().findings.len();
            self.include = if include.len() == n {
                include
            } else {
                vec![true; n]
            };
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
        let mut said: Vec<String> = pr
            .findings
            .iter()
            .zip(&self.include)
            .filter(|(_, on)| **on)
            .map(|(f, _)| f.request.to_owned())
            .collect();
        let note = self.note.text.trim().to_owned();
        if !note.is_empty() {
            said.push(note);
        }
        if !self.record(self.sel, Some((Verdict::Changes, said.clone()))) {
            return;
        }
        self.asked[self.sel] = said;
        let to = if pr.added.is_some() {
            "Ready for"
        } else {
            "Sent to"
        };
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
    [
        ((x + w / 2.0) / cw).clamp(0.0, 1.0),
        ((y + h / 2.0) / ch).clamp(0.0, 1.0),
    ]
}

/// Full page captures pass the 8192 pixels a side the decoder takes by default. They are read row by
/// row into the size they are shown at, so the memory they end up taking is the same.
fn image_limits() -> ImageLimits {
    ImageLimits::default()
        .with_gpu_only(true)
        .with_max_source_side(32_768)
        .with_max_source_pixels(1 << 28)
}

fn diff_of(p: &Pr) -> DiffState {
    let files = p
        .code
        .iter()
        .map(|(path, old, new)| {
            if old.is_empty() {
                FileDiff::between(None, Some((*path).into()), "", new)
            } else {
                FileDiff::from_texts(*path, old, new)
            }
        })
        .collect();
    let mut d = DiffState::new(files);
    d.set_mode(DiffMode::Unified);
    d.set_annotations(
        p.notes
            .iter()
            .map(|&(f, line, i)| Annotation::new(f, LineRef::new(Side::New, line), i.to_string()))
            .collect(),
    );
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
        let k = k.to_lowercase();
        // One press, one answer: holding a key down must not decide the PRs that follow. And a
        // stray letter must not decide while a request is being written.
        if tx.key_repeat() && !matches!(k.as_str(), "j" | "k" | "+" | "=" | "-")
            || s.composing && matches!(k.as_str(), "a" | "m" | "z")
        {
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
    let (tx, rx) = channel();
    s.arrivals = Some(rx);
    inbox::watch(s.root.clone(), move |v| {
        let sent = tx.send(v).is_ok();
        wake();
        sent
    });
}

fn poll(s: &mut App, clock: f64, tx: &mut Tx) -> bool {
    let arrived = take_arrivals(s, tx);
    let closed = close_notice(s, clock, tx);
    // Last, so a story that just came in is counted.
    let aged = refresh_ages(s, tx);
    arrived || closed || aged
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
    let next = s
        .stories
        .iter()
        .filter(|p| p.revision > 0)
        .map(|p| data::next_age(now.saturating_sub(p.added)))
        .min();
    let Some(next) = next else {
        s.age_due = u64::MAX;
        tx.cancel_wake(AGE_WAKE);
        return false;
    };
    s.age_due = now + next.max(AGE_REST);
    tx.wake_at_wall_time_key(AGE_WAKE, UNIX_EPOCH + Duration::from_secs(s.age_due));
    !first
}

fn take_arrivals(s: &mut App, tx: &mut Tx) -> bool {
    let Some(v) = s.arrivals.as_ref().and_then(|r| r.try_iter().last()) else {
        return false;
    };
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
    s.receive(inbox::load_all(&s.root));
    if PRS.len() + n < s.prs.len() {
        s.open(PRS.len() + n);
        for i in s.shots.iter().flatten() {
            let _ = i.wait();
        }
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
        ..AppSpec::new("PR Storyboard", (1440.0, 900.0), App::new, view::view)
    };
    RuneApp::new(spec).run();
}

#[cfg(test)]
mod perf_tests;
#[cfg(test)]
mod tests;
