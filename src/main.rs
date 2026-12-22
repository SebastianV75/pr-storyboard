//! Twoup: review pull requests written by agents from their evidence.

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
use rune::{App as RuneApp, AppSpec, Image, ImageCache, ImageLimits, Key, KeyEvent, SurfaceFit, TextEdit, Tx, Waker};
use rune_kit::Kit;
use rune_kit::diff::{Annotation, DiffMode, DiffState, FileDiff, LineRef, Side};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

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
    /// The captures wait for the first frame, which tells the scale to decode them at.
    shots_wait: bool,
    /// Something that went wrong, said once.
    pub problem: Option<String>,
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
    pub hover: Option<usize>,
    pub diffs: Vec<DiffState>,
    pub composing: bool,
    pub include: Vec<bool>,
    pub note: TextEdit,
    /// Merge was pressed on a PR that still has findings.
    pub confirming: bool,
    pub undo: Option<(usize, Status, String)>,
    /// `None` follows the system.
    pub dark: Option<bool>,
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
            images: ImageCache::new(Arc::new(|| {})).with_default_limits(ImageLimits::default().with_gpu_only(true)),
            shots: [None, None],
            shots_wait: false,
            problem: None,
            status,
            asked: PRS.iter().map(|p| p.working_on.iter().map(|w| w.to_string()).collect()).collect(),
            filter: Filter::All,
            repo: None,
            sel: 0,
            tab: 0,
            focus: 0,
            split: 0.5,
            side_by_side: false,
            hover: None,
            diffs: PRS.iter().map(diff_of).collect(),
            composing: false,
            include: Vec::new(),
            note: TextEdit::new(""),
            confirming: false,
            undo: None,
            dark: None,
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

    pub fn count(&self, st: Option<Status>) -> usize {
        self.status.iter().filter(|&&s| s != Status::Merged && st.is_none_or(|w| w == s)).count()
    }

    pub fn repos(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        for p in &self.prs {
            if !v.contains(&p.repo) {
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
            let known = self.stories.iter().position(|o| (o.pr, &o.repo) == (n.pr, &n.repo));
            if known.is_some_and(|i| self.stories[i] == n) {
                continue;
            }
            changed = true;
            let pr = n.to_pr(&self.root);
            let (status, asked) = match n.decision(&self.root) {
                None => (Status::New, Vec::new()),
                Some(d) if d.verdict == Verdict::Approved => (Status::Merged, Vec::new()),
                Some(d) => (Status::Agent, d.requests),
            };
            if let Some(i) = known {
                let at = PRS.len() + i;
                self.stories[i] = n;
                self.prs[at] = pr;
                self.status[at] = status;
                self.asked[at] = asked;
                self.undo.take_if(|u| u.0 == at);
                if self.sel != at {
                    self.arrived.insert(at);
                }
                if self.sel == at {
                    // A note being written stays.
                    self.load_shots();
                    self.show(0);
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
            self.settle_selection();
        }
        changed
    }

    /// Writes the answer where the agent reads it. Samples have nowhere to write it.
    fn record(&mut self, i: usize, answer: Option<(Verdict, Vec<String>)>) -> bool {
        let Some(story) = i.checked_sub(PRS.len()).map(|n| &self.stories[n]) else { return true };
        let done = story.decide(&self.root, answer);
        self.problem = done.as_ref().err().map(|e| format!("Your answer was not saved: {e}"));
        done.is_ok()
    }

    pub fn open(&mut self, i: usize) {
        self.sel = i;
        self.arrived.remove(&i);
        self.load_shots();
        self.focus = 0;
        self.show(0);
        self.composing = false;
        self.confirming = false;
    }

    fn load_shots(&mut self) {
        // Drop the previous PR's handles first so their buffers are free before decoding the next.
        self.shots = [None, None];
        let shots = self.pr().evidence.iter().find_map(|e| match e {
            Evidence::Interface(Capture::Shots(s)) => Some(*s),
            _ => None,
        });
        // Guessing it would decode a big capture at up to four times the pixels it shows.
        self.shots_wait = shots.is_some() && self.scale.get() == 0.0;
        if self.shots_wait {
            return;
        }
        let scale = self.scale.get().clamp(1.0, 4.0);
        // Captures never render wider than 1320 pt or taller than 640 pt (`evidence::compare`).
        let load = |(path, _): &(PathBuf, [u32; 2])| self.images.file_resized(path, [1320.0, 640.0], scale, SurfaceFit::Fit);
        self.shots = shots.map_or([None, None], |s| [s.before.as_ref().map(load), Some(load(&s.after))]);
    }

    pub fn show(&mut self, tab: usize) {
        self.tab = tab;
        self.hover = None;
        self.split = 0.5;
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
            self.split = self.split.min((m.rect[0] / capture::size(c).0 - 0.04).max(0.0));
        }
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
        if !v.contains(&self.sel)
            && let Some(&first) = v.first()
        {
            self.open(first);
        }
    }

    fn leave_with(&mut self, to: Status, said: String) {
        let at = self.visible().iter().position(|&i| i == self.sel).unwrap_or(0);
        self.undo = Some((self.sel, self.status[self.sel], said));
        self.status[self.sel] = to;
        self.composing = false;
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
        if !matches!(self.status[self.sel], Status::New | Status::Decision | Status::Ready) {
            return;
        }
        if self.status[self.sel] == Status::Decision && !self.confirming {
            self.confirming = true;
            self.composing = false;
            return;
        }
        if self.record(self.sel, Some((Verdict::Approved, Vec::new()))) {
            let did = if self.status[self.sel] == Status::New { "Approved" } else { "Merged" };
            self.leave_with(Status::Merged, format!("{did} #{}", self.pr().id));
        }
    }

    pub fn compose(&mut self, tx: &mut Tx) {
        if !matches!(self.status[self.sel], Status::New | Status::Decision | Status::Ready) {
            return;
        }
        self.composing = true;
        self.confirming = false;
        self.include = vec![true; self.pr().findings.len()];
        self.note = TextEdit::new("");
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

fn diff_of(p: &Pr) -> DiffState {
    let files = p
        .code
        .iter()
        .map(|(path, old, new)| {
            if old.is_empty() { FileDiff::between(None, Some((*path).into()), "", new) } else { FileDiff::from_texts(*path, old, new) }
        })
        .collect();
    let mut d = DiffState::new(files);
    d.set_mode(DiffMode::Unified);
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
        let had = s.composing || s.confirming || s.undo.is_some() || s.problem.is_some();
        s.problem = None;
        if s.composing || s.confirming {
            view::cancel(s, tx);
        } else {
            s.undo = None;
        }
        return had;
    }
    if tx.text_focused() {
        return false;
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
            "a" if s.status[s.sel] == Status::New => view::merge(s, tx),
            "m" if s.status[s.sel] != Status::New => view::merge(s, tx),
            "r" => view::compose(s, tx),
            "z" => view::undo(s, tx),
            "[" => view::toggle_sidebar(s, tx),
            "n" => {
                let n = s.pr().findings.len();
                if n > 0 {
                    view::point(s, (s.focus + 1) % n, tx);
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
    s.images = ImageCache::new(wake.clone()).with_default_limits(ImageLimits::default().with_gpu_only(true));
    let (tx, rx) = channel();
    s.arrivals = Some(rx);
    inbox::watch(s.root.clone(), move |v| {
        let sent = tx.send(v).is_ok();
        wake();
        sent
    });
}

fn poll(s: &mut App, _: f64, tx: &mut Tx) -> bool {
    let late = s.shots_wait && s.scale.get() > 0.0;
    if late {
        s.load_shots();
    }
    let changed = take_in(s, tx);
    if s.shots_wait {
        tx.wake_after(std::time::Duration::ZERO);
    }
    late || changed
}

/// What the watcher found since the last frame.
fn take_in(s: &mut App, tx: &mut Tx) -> bool {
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
            ("sides", |s| s.side_by_side = true),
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
