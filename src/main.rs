//! PR Storyboard: review pull requests written by agents from their evidence.

#![forbid(unsafe_code)]

mod capture;
mod data;
mod evidence;
mod theme;
mod ui;
mod view;

use data::{Capture, Evidence, PRS, Pr, Status};
use rune::tok::motion;
use rune::{App as RuneApp, AppSpec, Key, KeyEvent, TextEdit, Tx};
use rune_kit::Kit;
use rune_kit::diff::{Annotation, DiffMode, DiffState, FileDiff, LineRef, Side};
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Only(Status),
}

pub struct App {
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
            kits: [theme::kit(false), theme::kit(true)],
        };
        s.open(0);
        s
    }

    pub fn pr(&self) -> &'static Pr {
        &PRS[self.sel]
    }

    pub fn evidence(&self) -> Evidence {
        self.pr().evidence[self.tab]
    }

    /// The PRs in view, grouped the way the list shows them.
    pub fn visible(&self) -> Vec<usize> {
        [Status::Decision, Status::Ready, Status::Agent]
            .into_iter()
            .filter(|g| self.filter == Filter::All || self.filter == Filter::Only(*g))
            .flat_map(|g| (0..PRS.len()).filter(move |&i| self.status[i] == g))
            .filter(|&i| self.repo.is_none_or(|r| PRS[i].repo == r))
            .collect()
    }

    pub fn count(&self, st: Option<Status>) -> usize {
        self.status.iter().filter(|&&s| s != Status::Merged && st.is_none_or(|w| w == s)).count()
    }

    pub fn open(&mut self, i: usize) {
        self.sel = i;
        self.focus = 0;
        self.show(0);
        self.composing = false;
        self.confirming = false;
    }

    pub fn show(&mut self, tab: usize) {
        self.tab = tab;
        self.hover = None;
        self.split = 0.5;
        self.side_by_side = matches!(self.evidence(), Evidence::Interface(Capture::DatePicker));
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
            && let Some(m) = capture::marks(c).iter().find(|m| m.finding == Some(f))
        {
            self.split = self.split.min((m.rect[0] / capture::W - 0.04).max(0.0));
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
        if !matches!(self.status[self.sel], Status::Decision | Status::Ready) {
            return;
        }
        if self.status[self.sel] == Status::Decision && !self.confirming {
            self.confirming = true;
            self.composing = false;
            return;
        }
        self.leave_with(Status::Merged, format!("Merged #{}", self.pr().id));
    }

    pub fn compose(&mut self, tx: &mut Tx) {
        if !matches!(self.status[self.sel], Status::Decision | Status::Ready) {
            return;
        }
        self.composing = true;
        self.confirming = false;
        self.include = vec![true; self.pr().findings.len()];
        self.note = TextEdit::new("");
        tx.focus_when_shown_in("note", "input", false);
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
        self.asked[self.sel] = said;
        self.leave_with(Status::Agent, format!("Sent to {}", pr.agent));
    }

    pub fn undo(&mut self) {
        if let Some((i, st, _)) = self.undo.take() {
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
        self.sidebar = Some(!self.sidebar_shown.get());
    }

    fn flip(&mut self) {
        if matches!(self.evidence(), Evidence::Interface(_)) {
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

fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        let had = s.composing || s.confirming || s.undo.is_some();
        if s.composing || s.confirming {
            s.composing = false;
            s.confirming = false;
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
            "m" => s.merge(),
            "r" => view::compose(s, tx),
            "z" => s.undo(),
            "[" => {
                view::swap(tx);
                s.toggle_sidebar();
            }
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

fn main() {
    let spec = AppSpec {
        min_size: Some((960.0, 600.0)),
        fonts: &[
            include_bytes!("../assets/fonts/InterVariable.ttf"),
            include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
            include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf"),
        ],
        families: ("Inter", "IBM Plex Mono"),
        on_key: Some(on_key),
        scenes: &[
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
        ..AppSpec::new("PR Storyboard", (1440.0, 900.0), App::new, view::view)
    };
    RuneApp::new(spec).run();
}

#[cfg(test)]
mod tests;
