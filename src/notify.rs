//! Says that pull requests need the person, through the notifications of the system, while the window
//! isn't being used. It names the repository, the number and the title, and nothing else of them.
//!
//! What was in the list when the window opened, or while it was in use, is taken as seen.

use crate::data::PRS;
use crate::flow::Group;
use crate::inbox::{keep, read};
use crate::{App, Look};
use rune::{AppHandle, Tx, WakeKey, Waker};
use rune_notify::{Identity, Notification, Permission};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

const FILE: &str = "notify.json";
/// There is one at a time: the next one takes its place and counts what the last one said.
const ID: &str = "needs-you";
const WAKE: WakeKey = WakeKey::new(5);
/// Seconds to wait for others, so those that come together are said together.
const GATHER: f64 = 3.0;
/// Titles named in one that is about several.
const NAMED: usize = 3;
const TITLE: usize = 120;
/// Seconds a press waits for its PR: the list may still be on its way when the press opened the app.
const PRESS: f64 = 20.0;
/// How many times the system is asked in a row, a tenth of a second apart, before it counts as a no.
const SOON: u32 = 50;

/// The PR of the notification that was pressed.
static PRESSED: Mutex<Option<String>> = Mutex::new(None);

#[derive(Serialize, Deserialize)]
struct Choice {
    on: bool,
}

/// What the background is asked to do.
#[derive(Debug, PartialEq)]
pub enum Say {
    Post(Note),
    /// Wake the window when the wait for others is over: one that is hidden may not keep its own time.
    Later,
    /// The person is looking at the window, or nothing needs them anymore.
    Clear,
    /// They were turned off here, so another window may show them.
    Off,
    /// They were turned on, so the system may have to ask the person first.
    Ask,
}

#[derive(Debug, PartialEq)]
pub struct Note {
    pub title: String,
    pub body: String,
    /// The key of the PR it opens.
    pub opens: String,
}

/// What the background answers.
pub enum Heard {
    Works(bool),
    /// The system doesn't let Twoup show any.
    Denied,
}

pub struct Line {
    pub say: Sender<Say>,
    pub heard: Receiver<Heard>,
}

/// The commit and the revision of its evidence.
type Version = (Option<&'static str>, u32);

#[derive(Default)]
pub struct Notices {
    /// What the person chose.
    on: bool,
    /// Whether this system shows them. Nothing until it is known.
    works: Option<bool>,
    /// They were just turned on, so it has to be said if they can't be.
    asked: bool,
    pub line: Option<Line>,
    /// What each row needed the person for last, whether it was said or was already on screen.
    known: HashMap<usize, Version>,
    /// Where every row was the last time, whether or not it needed the person.
    last: HashMap<usize, Version>,
    /// Rows nobody has seen since they started to need someone, oldest first.
    unseen: Vec<usize>,
    due: Option<f64>,
    posted: bool,
    /// Whether the folder and GitHub had been read the last time.
    sources: (bool, bool),
    /// The PR of the last press while it isn't in the list, and until when to look for it.
    wanted: Option<(String, f64)>,
}

impl Notices {
    pub fn on(&self) -> bool {
        self.on && self.works != Some(false)
    }

    /// GitHub has to be read for them even if the window is hidden.
    pub fn watching(&self) -> bool {
        self.on && self.works == Some(true)
    }

    fn say(&self, what: Say) {
        if let Some(l) = &self.line {
            let _ = l.say.send(what);
        }
    }
}

/// On until the person turns them off.
fn chosen(root: &Path) -> bool {
    read::<Choice>(&root.join(FILE)).is_none_or(|c| c.on)
}

fn choose(root: &Path, on: bool) -> io::Result<()> {
    fs::create_dir_all(root)?;
    keep(root, FILE, &Choice { on })
}

/// Called once, before the window opens: a press may be what opened the app.
pub fn listen(app: AppHandle<App>, icon: &Identity) {
    let _ = rune_notify::register(icon);
    rune_notify::on_click(move |c| {
        *PRESSED.lock().unwrap_or_else(PoisonError::into_inner) = c.get("pr").map(str::to_owned);
        match c.activation_token() {
            Some(t) => app.activate(t),
            None => app.open(),
        }
        app.wake();
    });
}

pub fn start(s: &mut App, wake: Waker) {
    s.notices.on = chosen(&s.root);
    s.notices.line = Some(background(&s.root, wake));
}

/// Asking the system may take seconds, so it is done apart from the window.
fn background(root: &Path, wake: Waker) -> Line {
    let (say, said) = channel();
    let (tell, heard) = channel();
    let root = root.to_owned();
    thread::spawn(move || {
        let works = |w| {
            let _ = tell.send(Heard::Works(w));
            wake();
        };
        // Linux says no until its service answers, which may start after Twoup does.
        let (mut works_now, mut tries) = (false, 0);
        let mut mine = None;
        loop {
            if !works_now {
                works_now = rune_notify::available();
                tries += 1;
                if works_now || tries == SOON {
                    works(works_now);
                }
            }
            let what = if works_now {
                said.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                said.recv_timeout(if tries < SOON { Duration::from_millis(100) } else { Duration::from_secs(30) })
            };
            let what = match what {
                Ok(what) => what,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            match what {
                Say::Post(n) => {
                    // With several windows open, one of them is enough.
                    mine = mine.or_else(|| alone(&root));
                    if mine.is_some() {
                        rune_notify::post(&Notification::new(ID, n.title).body(n.body).info("pr", n.opens));
                    }
                }
                Say::Later => {
                    let wake = wake.clone();
                    thread::spawn(move || {
                        thread::sleep(Duration::from_secs_f64(GATHER + 0.2));
                        wake();
                    });
                }
                Say::Clear => rune_notify::remove(&[ID]),
                Say::Off => {
                    rune_notify::remove(&[ID]);
                    mine = None;
                }
                Say::Ask => {
                    works_now = rune_notify::available();
                    works(works_now);
                    let (tell, wake) = (tell.clone(), wake.clone());
                    rune_notify::request_permission(move |p| {
                        if p == Permission::Denied {
                            let _ = tell.send(Heard::Denied);
                            wake();
                        }
                    });
                }
            }
        }
    });
    Line { say, heard }
}

/// The system lets go of it when Twoup ends, however that is.
fn alone(root: &Path) -> Option<File> {
    let f = File::options().create(true).truncate(false).write(true).open(root.join("notify.lock")).ok()?;
    f.try_lock().is_ok().then_some(f)
}

impl App {
    /// Turns them on or off, and remembers it.
    pub fn toggle_notices(&mut self) {
        self.notices.on = !self.notices.on();
        self.notices.asked = self.notices.on;
        if self.notices.on {
            self.notices.say(Say::Ask);
        } else {
            self.quiet();
            self.notices.say(Say::Off);
        }
        if let Err(e) = choose(&self.root, self.notices.on) {
            self.problem = Some(format!("This choice will not be remembered: {e}"));
        }
    }

    fn quiet(&mut self) {
        (self.notices.unseen, self.notices.due) = (Vec::new(), None);
        if std::mem::take(&mut self.notices.posted) {
            self.notices.say(Say::Clear);
        }
    }

    /// Finds what started to need the person since the last time. `here` is that they are using the
    /// window, and `visible` that they may see it.
    fn look_for_needs(&mut self, clock: f64, visible: bool, here: bool) {
        let sources = (self.loaded, self.github.inbox.is_some());
        let before = std::mem::replace(&mut self.notices.sources, sources);
        // The first time one is read, what it holds was there before. The other may still bring news.
        let (folder, github) = (before.0 != sources.0, before.1 != sources.1);
        let mut left = false;
        for at in PRS.len()..self.prs.len() {
            let now: Version = (self.on_github(at).map(|g| g.head_sha.as_str()), self.story(at).map_or(0, |s| s.revision));
            let last = self.notices.last.insert(at, now).unwrap_or_default();
            let seen = visible && self.sel == at && self.listed();
            let needs = self.group(at) == Some(Group::Decide);
            if !needs || seen {
                let many = self.notices.unseen.len();
                self.notices.unseen.retain(|i| *i != at);
                left |= self.notices.unseen.len() < many;
            }
            if !needs || self.notices.known.insert(at, now) == Some(now) {
                continue;
            }
            let old = (folder || github) && (folder || last.1 == now.1) && (github || last.0 == now.0);
            if old || here || seen || !self.notices.watching() {
                continue;
            }
            self.notices.unseen.retain(|i| *i != at);
            self.notices.unseen.push(at);
            self.gather(clock);
        }
        // What is on the desktop would go on counting it.
        if left && self.notices.posted {
            self.gather(clock);
        }
        if here || self.notices.unseen.is_empty() {
            self.quiet();
        }
    }

    fn gather(&mut self, clock: f64) {
        if self.notices.due.is_none() {
            self.notices.due = Some(clock + GATHER);
            self.notices.say(Say::Later);
        }
    }

    /// What to say about the rows nobody has seen.
    fn notice(&self) -> Option<Note> {
        let unseen = &self.notices.unseen;
        let name = |at: usize| {
            let p = self.prs[at];
            let plain = |s: &str| s.chars().filter(|c| !c.is_control()).take(TITLE).collect::<String>();
            (format!("{} #{}", plain(p.repo.rsplit('/').next().unwrap_or(p.repo)), p.id), plain(p.title))
        };
        let opens = self.prs[*unseen.last()?].key();
        if let [one] = unseen[..] {
            let (which, title) = name(one);
            return Some(Note { title: format!("{which} needs you"), body: title, opens });
        }
        let mut lines: Vec<String> = unseen.iter().rev().take(NAMED).map(|&at| name(at)).map(|(which, title)| format!("{which}: {title}")).collect();
        if unseen.len() > NAMED {
            lines.push(format!("and {} more", unseen.len() - NAMED));
        }
        Some(Note { title: format!("{} pull requests need you", unseen.len()), body: lines.join("\n"), opens })
    }

    /// Opens the PR of a notification. Returns whether it is in the window.
    fn open_noticed(&mut self, key: &str) -> bool {
        let Some(at) = (PRS.len()..self.prs.len()).find(|&at| self.group(at).is_some() && self.prs[at].key() == key) else { return false };
        if self.repo.is_some_and(|r| r != self.prs[at].repo) {
            self.repo = None;
        }
        self.open(at);
        true
    }
}

/// Goes on with all of it. Returns whether anything on screen changed.
pub fn tick(s: &mut App, clock: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    let heard: Vec<Heard> = s.notices.line.iter().flat_map(|l| l.heard.try_iter()).collect();
    for h in heard {
        changed = true;
        match h {
            Heard::Works(w) => {
                s.notices.works = Some(w);
                if std::mem::take(&mut s.notices.asked) && !w {
                    s.problem = Some("No notifications here: this system has no service that shows them".into());
                }
            }
            Heard::Denied => {
                s.notices.on = false;
                s.quiet();
                s.notices.say(Say::Off);
                s.problem = Some("The system doesn't let Twoup show notifications. Allow them in its settings, then turn them on here".into());
            }
        }
    }
    if s.notices.line.is_some() {
        let pressed = PRESSED.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(key) = pressed {
            s.notices.wanted = Some((key, clock + PRESS));
        }
    }
    if let Some((key, until)) = s.notices.wanted.take() {
        if s.open_noticed(&key) {
            changed = true;
        } else if clock < until {
            s.notices.wanted = Some((key, until));
        }
    }
    let visible = tx.window_visible();
    s.look_for_needs(clock, visible, visible && s.github.look == Look::Here);
    match s.notices.due {
        Some(due) if clock >= due => {
            s.notices.due = None;
            if let Some(n) = s.notice() {
                s.notices.posted = true;
                s.notices.say(Say::Post(n));
            }
        }
        Some(due) => tx.wake_at_key(WAKE, due),
        None => tx.cancel_wake(WAKE),
    }
    changed
}

#[cfg(test)]
#[path = "notify_tests.rs"]
mod tests;
