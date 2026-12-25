//! Says that pull requests need the person, through the notifications of the system, while the window
//! isn't being used. It names the repository, the number and the title, and nothing else of them.
//!
//! What was in the list when the window opened, or while it was in use, is taken as seen.

use crate::data::PRS;
use crate::flow::Group;
use crate::inbox::{keep, read};
use crate::{App, Look, Status};
use rune::{AppHandle, Tx, WakeKey, Waker};
use rune_notify::{Identity, Notification, Permission};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File, TryLockError};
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
    /// The same with fewer in it. One that the person dismissed must not come back for that.
    Fewer(Note),
    /// Wake the window when the wait for others is over: one that is hidden may not keep its own time.
    Later,
    /// The person is looking at the window, or nothing needs them anymore.
    Clear,
    /// They were turned off here, so another window may show them.
    Off,
    /// The window started to be used, or stopped.
    Here(bool),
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
    /// They were turned off from another window.
    Off,
    /// Another window is in use, and what needs the person is on it.
    Seen,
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
    /// What each row needed the person for last, whether it was said or was already on screen. Nothing
    /// for one that waits: it will need them again.
    known: HashMap<usize, Version>,
    /// Where every row was the last time, whether or not it needed the person.
    last: HashMap<usize, Version>,
    /// Rows nobody has seen since they started to need someone, oldest first.
    unseen: Vec<usize>,
    due: Option<f64>,
    /// Something was added since the last one was posted.
    fresh: bool,
    here: bool,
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
        let answer = |h| {
            let _ = tell.send(h);
            wake();
        };
        let allowed = || {
            let (tell, wake) = (tell.clone(), wake.clone());
            rune_notify::permission(move |p| {
                let _ = match p {
                    Permission::Denied => tell.send(Heard::Denied),
                    Permission::Allowed => tell.send(Heard::Works(true)),
                    _ => return,
                };
                wake();
            });
        };
        // Linux says no until its service answers, which may start after Twoup does.
        let (mut works, mut tries, mut try_now) = (false, 0, true);
        let (mut mine, mut here) = (None, None);
        // Whether there is one on the desktop, and one the system didn't take.
        let (mut up, mut kept) = (false, None);
        loop {
            if !works && std::mem::take(&mut try_now) {
                works = rune_notify::available();
                tries += 1;
                if works || tries == SOON {
                    answer(Heard::Works(works));
                }
                if works {
                    allowed();
                }
            }
            let what = match kept.take_if(|_| works) {
                Some(n) => Ok(Say::Post(n)),
                None if !works => said.recv_timeout(if tries < SOON { Duration::from_millis(100) } else { Duration::from_secs(30) }),
                None if up => said.recv_timeout(Duration::from_secs(2)),
                None => said.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match what {
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    try_now = true;
                    if up && in_use(&root) {
                        rune_notify::remove(&[ID]);
                        (up, mine) = (false, None);
                        answer(Heard::Seen);
                    }
                }
                Ok(Say::Post(n)) => {
                    kept = None;
                    // With several windows open, one of them is enough.
                    let on = chosen(&root);
                    mine = mine.filter(|_| on).or_else(|| alone(&root).filter(|_| on));
                    if !on {
                        rune_notify::remove(&[ID]);
                        up = false;
                        answer(Heard::Off);
                    } else if mine.is_some() && in_use(&root) {
                        rune_notify::remove(&[ID]);
                        (up, mine) = (false, None);
                        answer(Heard::Seen);
                    } else if mine.is_some() && post(&n) {
                        up = true;
                    } else if mine.is_some() {
                        // The service is starting again. It is said when it is back.
                        (works, tries, kept) = (false, SOON, Some(n));
                    }
                }
                Ok(Say::Fewer(n)) => {
                    if kept.is_some() {
                        kept = Some(n);
                    } else if up {
                        up = still_there();
                        if up {
                            post(&n);
                        }
                    }
                }
                Ok(Say::Later) => {
                    let wake = wake.clone();
                    thread::spawn(move || {
                        thread::sleep(Duration::from_secs_f64(GATHER + 0.2));
                        wake();
                    });
                }
                // The turn goes with it: this window may be asleep when the next one is due.
                Ok(Say::Clear | Say::Off) => {
                    rune_notify::remove(&[ID]);
                    (up, kept, mine) = (false, None, None);
                }
                Ok(Say::Here(yes)) => {
                    drop(here.take());
                    here = yes.then(|| using(&root)).flatten();
                    // The person may come from allowing them in the settings of the system.
                    if here.is_some() && works {
                        allowed();
                    }
                }
                Ok(Say::Ask) => {
                    works = rune_notify::available();
                    answer(Heard::Works(works));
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

fn post(n: &Note) -> bool {
    rune_notify::post(&Notification::new(ID, n.title.as_str()).body(n.body.as_str()).info("pr", n.opens.as_str()))
}

/// Whether the person hasn't dismissed it.
fn still_there() -> bool {
    let (tx, rx) = channel();
    rune_notify::delivered(move |all| {
        let _ = tx.send(all.iter().any(|d| d.id == ID));
    });
    rx.recv_timeout(Duration::from_secs(1)).unwrap_or(false)
}

/// A file that is let go of when this is dropped. Closing it is not enough: a program being started by
/// another thread has a copy of every open file for a moment, and the lock lasts as long as any copy.
struct Hold(File);

impl Drop for Hold {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn lock(root: &Path, name: &str) -> Option<Hold> {
    File::options().create(true).truncate(false).write(true).open(root.join(name)).ok().map(Hold)
}

/// Held by every window while it is being used.
fn using(root: &Path) -> Option<Hold> {
    let f = lock(root, "window.lock")?;
    f.0.lock_shared().is_ok().then_some(f)
}

/// Whether the person is using some window. Only the one that posts asks, so nobody else is asking.
fn in_use(root: &Path) -> bool {
    lock(root, "window.lock").is_some_and(|f| matches!(f.0.try_lock(), Err(TryLockError::WouldBlock)))
}

/// The system lets go of it when Twoup ends, however that is.
fn alone(root: &Path) -> Option<Hold> {
    let f = lock(root, "notify.lock")?;
    f.0.try_lock().is_ok().then_some(f)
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
        (self.notices.unseen, self.notices.due, self.notices.fresh) = (Vec::new(), None, false);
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
            let group = self.group(at);
            let needs = group == Some(Group::Decide);
            if !needs || seen {
                let many = self.notices.unseen.len();
                self.notices.unseen.retain(|i| *i != at);
                left |= self.notices.unseen.len() < many;
            }
            if group == Some(Group::Waiting) {
                self.notices.known.remove(&at);
            }
            // Evidence that was deleted starts to count again from one.
            if now.1 == 0 && let Some(k) = self.notices.known.get_mut(&at) {
                k.1 = 0;
            }
            if !needs {
                continue;
            }
            let known = self.notices.known.get(&at).copied();
            // Evidence without an answer is what needs the person, whatever GitHub says of its commit and
            // whenever it says it. Without any, it is the commit.
            let evidence = self.status[at] == Status::New && self.story(at).is_some();
            let news = known.is_none_or(|k| match evidence {
                true => k.1 != now.1 && !(k.1 == 0 && self.notices.unseen.contains(&at)),
                false => k.0.zip(now.0).is_some_and(|(a, b)| a != b),
            });
            let both = (now.0.or(known.and_then(|k| k.0)), now.1);
            let old = (folder || github) && (folder || last.1 == now.1) && (github || last.0 == now.0);
            if !news || old || here || seen || !self.notices.on {
                self.notices.known.insert(at, both);
                continue;
            }
            // Said once the system can show it.
            if !self.notices.watching() {
                continue;
            }
            self.notices.known.insert(at, both);
            self.notices.unseen.retain(|i| *i != at);
            self.notices.unseen.push(at);
            self.notices.fresh = true;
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
        let rows = |same: &dyn Fn(&str) -> bool| (PRS.len()..self.prs.len()).filter(|&at| self.group(at).is_some() && same(&self.prs[at].key())).collect::<Vec<_>>();
        // GitHub may have said who owns the repository after the notification did without it.
        let longer = rows(&|k| k.strip_suffix(key).is_some_and(|owner| owner.ends_with('/')));
        let Some(&at) = rows(&|k| k == key).first().or(longer.first().filter(|_| longer.len() == 1)) else { return false };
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
    let before = s.notices.watching();
    for h in heard {
        match h {
            Heard::Works(w) => {
                changed |= s.notices.works.replace(w) != Some(w);
                if !w && std::mem::take(&mut s.notices.asked) {
                    changed = true;
                    s.problem = Some("No notifications here: this system has no service that shows them".into());
                }
            }
            Heard::Denied => {
                changed |= s.notices.works.replace(false) != Some(false);
                s.quiet();
                if std::mem::take(&mut s.notices.asked) {
                    changed = true;
                    s.problem = Some("The system doesn't let Twoup show notifications. Allow them in its settings".into());
                }
            }
            Heard::Off => {
                changed = true;
                s.notices.on = false;
                s.quiet();
            }
            Heard::Seen => {
                s.notices.posted = false;
                s.quiet();
            }
        }
    }
    if before != s.notices.watching() {
        // Whether GitHub is read while hidden depends on it.
        s.look(tx.window_visible(), s.github.aside);
    }
    if s.notices.line.is_some() {
        let pressed = PRESSED.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(key) = pressed {
            s.notices.wanted = Some((key, clock + PRESS));
        }
    }
    if let Some((key, until)) = s.notices.wanted.take().filter(|w| clock < w.1) {
        if s.open_noticed(&key) {
            changed = true;
        } else {
            s.notices.wanted = Some((key, until));
        }
    }
    let visible = tx.window_visible();
    let here = visible && s.github.look == Look::Here;
    if std::mem::replace(&mut s.notices.here, here) != here {
        s.notices.say(Say::Here(here));
    }
    s.look_for_needs(clock, visible, here);
    match s.notices.due {
        Some(due) if clock >= due => {
            s.notices.due = None;
            if let Some(n) = s.notice() {
                s.notices.posted = true;
                let fresh = std::mem::take(&mut s.notices.fresh);
                s.notices.say(if fresh { Say::Post(n) } else { Say::Fewer(n) });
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
