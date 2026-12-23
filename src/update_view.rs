//! Checking for updates, from the window: when it looks, what it says, and the restart. Installing
//! and restarting only ever happen because somebody pressed a button.

use crate::theme::*;
use crate::ui::*;
use crate::update::{Place, Release, Source, Step, Stuck, Trouble, Version};
use crate::{App, inbox};
use rune::tok::motion;
use rune::{El, LiveRegion, ScrollSpec, Transition, Tx, WakeKey, Waker, col, el, row, text};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

const WAKE: WakeKey = WakeKey::new(40);
/// Seconds after opening before the first look, so it never gets in the way of starting.
const SOON: u64 = 5;
const DAY: u64 = 86_400;
/// Seconds before looking again by itself when GitHub could not be reached.
const AGAIN: u64 = 3600;
/// The panel, and the bar in it next to its number.
const WIDE: f32 = 460.0;
const BAR: f32 = WIDE - 36.0 - 44.0;
/// The most of the notes that is shown.
const NOTES: usize = 8000;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Current,
    /// Nothing was ever published.
    NoReleases,
    /// There is a newer version, and maybe a reason why it can't go in the place of this one.
    Found(Option<Stuck>),
    Getting(Step),
    Ready,
    /// What was being done, to do it again.
    Failed { installing: bool, why: Trouble },
}

enum Event {
    Looked(Result<Option<Release>, Trouble>, Option<Stuck>),
    Step(Step),
    Installed(Result<Version, Trouble>),
}

/// What is remembered between two times the app is open.
#[derive(Serialize, Deserialize)]
struct Kept {
    auto: bool,
    /// When GitHub last answered, in seconds since 1970.
    looked: u64,
    /// The newer version it told about.
    #[serde(default)]
    found: Option<String>,
}

pub struct Updates {
    pub open: bool,
    /// It looks once a day by itself.
    pub auto: bool,
    pub phase: Phase,
    pub release: Option<Release>,
    pub this: Version,
    /// This is the first time it opens since it was updated. Whatever else there is to say goes first.
    pub said: Option<String>,
    /// Where new versions come from, and what they replace. Unset in pictures and in most tests.
    pub from: Option<(Source, Place)>,
    /// The last choice made here could not be written down, so what is there is older.
    unsaved: bool,
    /// Where the choices are kept.
    dir: Option<PathBuf>,
    looked: u64,
    /// When to look next.
    due: u64,
    work: Option<Receiver<Event>>,
    /// The look that is going on was not asked for, so only good news is told.
    quiet: bool,
    /// Until when "Restart now" does nothing: it shows up where "Cancel" was.
    calm: f64,
    wake: Waker,
}

impl Default for Updates {
    fn default() -> Updates {
        Updates {
            open: false,
            auto: true,
            phase: Phase::Idle,
            release: None,
            this: Version::this(),
            said: None,
            from: None,
            unsaved: false,
            dir: None,
            looked: 0,
            due: 0,
            work: None,
            quiet: false,
            calm: 0.0,
            wake: Arc::new(|| {}),
        }
    }
}

impl Updates {
    /// Writes it down. Unless it was `chosen` here just now, what another window chose stays.
    fn keep(&mut self, chosen: bool) -> std::io::Result<()> {
        let Some(dir) = self.dir.clone() else { return Ok(()) };
        let _lock = inbox::lock(&dir, "updates.lock")?;
        if !chosen {
            self.choice();
        }
        let found = self.release.as_ref().map(|r| r.version.to_string());
        inbox::keep(&dir, "updates.json", &Kept { auto: self.auto, looked: self.looked, found })?;
        self.unsaved = false;
        Ok(())
    }

    /// Another window may have turned it on or off since. Only pressing it here changes it.
    fn choice(&mut self) {
        if self.unsaved {
            return;
        }
        if let Some(k) = self.dir.as_ref().and_then(|d| inbox::read::<Kept>(&d.join("updates.json"))) {
            self.auto = k.auto;
        }
    }

    /// Whether it could look by itself. A copy built from source is updated by whoever builds it.
    fn on_its_own(&self) -> bool {
        self.from.as_ref().is_some_and(|(_, place)| !place.built())
    }

    fn start(&mut self, work: impl FnOnce(&Source, &Place, &dyn Fn(Event) -> bool) + Send + 'static) {
        let Some((source, place)) = self.from.clone() else { return };
        let (tx, rx): (Sender<Event>, _) = channel();
        let wake = self.wake.clone();
        self.work = Some(rx);
        thread::spawn(move || {
            let last = std::cell::Cell::new(None);
            work(&source, &place, &|e| {
                // The window is drawn again for each hundredth, not each time curl is looked at.
                let part = if let Event::Step(Step::Download(n)) = e { Some((n * 100.0) as u32) } else { None };
                let heard = tx.send(e).is_ok();
                if part.is_none() || last.replace(part) != part {
                    wake();
                }
                heard
            });
        });
    }

    fn look(&mut self, quiet: bool) {
        if self.from.is_none() {
            return;
        }
        self.quiet = quiet;
        if !quiet {
            self.phase = Phase::Checking;
        }
        // Another one is on its way: its answer will do.
        if self.work.is_some() {
            return;
        }
        let this = self.this;
        self.start(move |source, place, tell| {
            let said = source.latest();
            let stuck = said.as_ref().ok().and_then(Option::as_ref).filter(|r| r.version > this).and_then(|r| place.stuck(r));
            tell(Event::Looked(said, stuck));
        });
    }

    /// Installs the version that is on screen, and no other. If it was looking by itself, that is
    /// dropped: this asks again anyway.
    fn install(&mut self) {
        let Some(release) = self.release.clone().filter(|_| self.from.is_some()) else { return };
        self.phase = Phase::Getting(Step::Download(0.0));
        self.quiet = false;
        let this = self.this;
        self.start(move |source, place, tell| {
            // It may have been found days ago.
            match source.latest() {
                Ok(Some(now)) if now.version == release.version => {
                    let go = |s| if tell(Event::Step(s)) { Ok(()) } else { Err(Trouble::Cancelled) };
                    tell(Event::Installed(source.install(&now, place, this, &go)));
                }
                Err(why) => {
                    tell(Event::Installed(Err(why)));
                }
                // Another one took its place. Nobody has said yes to that one.
                other => {
                    let stuck = other.as_ref().ok().and_then(Option::as_ref).filter(|r| r.version > this).and_then(|r| place.stuck(r));
                    tell(Event::Looked(other, stuck));
                }
            }
        });
    }

    /// Whoever is working finds nobody listening and stops, before anything is replaced.
    fn cancel(&mut self) {
        self.take();
        if matches!(self.phase, Phase::Getting(Step::Download(_))) {
            self.work = None;
            self.phase = Phase::Found(None);
        }
    }

    /// Takes in how it goes. Returns whether anything changed.
    fn take(&mut self) -> bool {
        let events: Vec<Event> = self.work.iter().flat_map(|w| w.try_iter()).collect();
        let was = self.phase.clone();
        for e in events {
            match e {
                Event::Step(s) => self.phase = Phase::Getting(s),
                Event::Installed(end) => {
                    self.work = None;
                    self.phase = match end {
                        Ok(there) => {
                            // Something newer, if another window or the installer was faster.
                            if let Some(r) = self.release.as_mut().filter(|r| r.version != there) {
                                (r.version, r.notes) = (there, String::new());
                                // For the new one to say so. Without it, it only says nothing.
                                let _ = self.keep(false);
                            }
                            Phase::Ready
                        }
                        Err(Trouble::Stuck(s)) => Phase::Found(Some(s)),
                        Err(why) => Phase::Failed { installing: true, why },
                    };
                }
                Event::Looked(said, stuck) => {
                    self.work = None;
                    let now = inbox::now();
                    match said {
                        Ok(r) => {
                            (self.looked, self.due) = (now, now + DAY);
                            let any = r.is_some();
                            self.release = r.filter(|r| r.version > self.this);
                            self.phase = match (&self.release, any) {
                                (Some(_), _) => Phase::Found(stuck),
                                _ if self.quiet => Phase::Idle,
                                (None, true) => Phase::Current,
                                (None, false) => Phase::NoReleases,
                            };
                            // Without it, it only looks again sooner than it has to.
                            let _ = self.keep(false);
                        }
                        Err(why) => {
                            self.due = now + AGAIN;
                            if !self.quiet {
                                self.phase = Phase::Failed { installing: false, why };
                            }
                        }
                    }
                }
            }
        }
        was != self.phase
    }

    /// What a row under the list says, when there is something to say.
    fn news(&self) -> Option<String> {
        let v = self.release.as_ref()?.version;
        Some(match &self.phase {
            Phase::Found(_) => format!("Twoup {v} is available"),
            Phase::Getting(Step::Download(n)) => format!("Downloading Twoup {v}, {}%", percent(*n)),
            Phase::Getting(_) => format!("Installing Twoup {v}"),
            Phase::Ready => format!("Restart to use Twoup {v}"),
            Phase::Failed { installing: true, .. } => format!("Twoup {v} was not installed"),
            _ => return None,
        })
    }

    /// The same without what changes all the time, for whoever hears it.
    fn say(&self) -> String {
        match &self.phase {
            Phase::Idle => String::new(),
            Phase::Checking => "Looking for a new version".into(),
            Phase::Current => "You have the latest version".into(),
            Phase::NoReleases => "No version has been published yet".into(),
            Phase::Getting(Step::Download(_)) => "Downloading".into(),
            Phase::Getting(Step::Check) => "Checking the download".into(),
            Phase::Getting(Step::Replace) => "Putting it in place".into(),
            Phase::Failed { installing: false, .. } => "Could not look for a new version".into(),
            _ => self.news().unwrap_or_default(),
        }
    }
}

fn percent(n: f32) -> u32 {
    (n * 100.0).clamp(0.0, 100.0) as u32
}

/// Off the first frame: reads what was chosen, and plans the first look.
pub fn setup(s: &mut App, wake: Waker) {
    let u = &mut s.updates;
    if u.release.is_some() {
        // A picture, which has everything already.
        return;
    }
    let place = Place::find();
    let mine = place.clone();
    thread::spawn(move || mine.sweep());
    (u.wake, u.dir, u.from) = (wake, Some(s.root.clone()), Some((Source::github(), place)));
    let now = inbox::now();
    u.due = now + SOON;
    if let Some(k) = inbox::read::<Kept>(&s.root.join("updates.json")) {
        (u.auto, u.looked) = (k.auto, k.looked.min(now));
        let found = k.found.as_deref().and_then(Version::read);
        if found == Some(u.this) {
            u.said = Some(format!("Twoup was updated to {}", u.this));
            let _ = u.keep(false);
        }
        // One that is waiting is told about again right away.
        if found.is_none_or(|v| v <= u.this) {
            u.due = u.due.max(u.looked + DAY);
        }
    }
}

pub fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let u = &mut s.updates;
    let shown = u.news().is_some();
    let changed = u.take();
    if changed && u.phase == Phase::Ready {
        u.calm = tx.clock() + crate::CALM;
    }
    if changed && u.open {
        let step = |p: &Phase| matches!(p, Phase::Getting(Step::Download(_)));
        // The numbers are not read out one by one.
        if !step(&u.phase) {
            tx.announce(u.say(), LiveRegion::Polite);
            land(u, tx);
        }
    } else if changed && shown != u.news().is_some() {
        tx.animated();
        tx.motion(motion::SETTLE);
    }
    if u.on_its_own() && u.work.is_none() && !matches!(u.phase, Phase::Ready) {
        if inbox::now() < u.due {
            tx.wake_at_wall_time_key(WAKE, UNIX_EPOCH + Duration::from_secs(u.due));
        } else if tx.window_visible() && !u.open {
            u.choice();
            if u.auto {
                u.look(true);
            } else {
                // Another window may turn it on.
                u.due = inbox::now() + AGAIN;
                tx.wake_at_wall_time_key(WAKE, UNIX_EPOCH + Duration::from_secs(u.due));
            }
        } else {
            tx.wake_after_key(WAKE, Duration::from_secs(60));
        }
    } else {
        tx.cancel_wake(WAKE);
    }
    changed
}

/// What was pressed may be gone. The keyboard goes to what there is to do now.
fn land(u: &Updates, tx: &mut Tx) {
    if tx.focus_visible() {
        let to = match u.phase {
            Phase::Getting(Step::Download(_)) => "update-cancel",
            Phase::Found(_) | Phase::Ready | Phase::Failed { .. } => "update-go",
            _ => "update-close",
        };
        tx.focus_when_shown(to, true);
    }
}

/// Opens the panel, and looks unless there is something to say already.
pub fn show(s: &mut App, tx: &mut Tx) {
    let u = &mut s.updates;
    u.open = true;
    u.choice();
    if matches!(u.phase, Phase::Idle | Phase::Current | Phase::NoReleases | Phase::Failed { installing: false, .. }) {
        u.look(false);
    }
    tx.motion(motion::SNAP);
    tx.announce(u.say(), LiveRegion::Polite);
    land(u, tx);
}

fn close(s: &mut App, tx: &mut Tx) {
    s.updates.open = false;
    tx.motion(motion::SNAP);
}

fn go(s: &mut App, tx: &mut Tx) {
    let u = &mut s.updates;
    match u.phase {
        Phase::Found(None) | Phase::Failed { installing: true, .. } => u.install(),
        Phase::Failed { .. } => u.look(false),
        Phase::Ready if tx.clock() < u.calm => return,
        Phase::Ready => return restart(s, tx),
        _ => return,
    }
    tx.announce(u.say(), LiveRegion::Polite);
    land(u, tx);
}

fn cancel(s: &mut App, tx: &mut Tx) {
    s.updates.cancel();
    land(&s.updates, tx);
}

/// Opens the download in the browser, for whoever has to install it by hand.
fn page(s: &mut App, tx: &mut Tx) {
    let Some(url) = s.updates.release.as_ref().map(Release::page) else { return };
    let failed = move |s: &mut App, url: &str, e: String| {
        s.updates.open = false;
        s.problem = Some(format!("Can't open {url}: {e}"));
    };
    let there = url.clone();
    if let Err(e) = tx.open_url_then(&url, move |s: &mut App, done, _| {
        if let Err(e) = done {
            failed(s, &there, e.to_string());
        }
    }) {
        failed(s, &url, e.to_string());
    }
}

/// Closes this version and opens the new one. What was being written goes along, and a decision that
/// is on its way to GitHub is waited for: leaving now would cancel it without a word.
fn restart(s: &mut App, tx: &mut Tx) {
    if s.outbox.busy() {
        return;
    }
    s.put_away();
    let left = s.keep_drafts().map_err(|e| format!("What you were writing could not be kept, so Twoup didn't restart: {e}"));
    #[cfg(not(target_os = "macos"))]
    let left = left.and_then(|()| {
        let (_, place) = s.updates.from.as_ref().ok_or("Nothing was installed")?;
        place.reopen().map_err(|e| format!("Twoup could not restart: {e}. Close it and open it again"))
    });
    match left {
        #[cfg(target_os = "macos")]
        Ok(()) => tx.relaunch(),
        #[cfg(not(target_os = "macos"))]
        Ok(()) => tx.quit(),
        Err(e) => {
            // It stays open, with what was being written in it.
            s.updates.open = false;
            s.problem = Some(e);
        }
    }
}

fn toggle_auto(s: &mut App) {
    let u = &mut s.updates;
    u.auto = !u.auto;
    u.due = (u.looked + DAY).max(inbox::now() + SOON);
    let kept = u.keep(true);
    u.unsaved = kept.is_err();
    if let Err(e) = kept {
        u.open = false;
        s.problem = Some(format!("This choice will not be remembered: {e}"));
    }
}

/// The button under the list.
pub fn button_for(t: &Theme) -> El {
    icon_button(t, "updates", "Check for updates", "M8 2.500v7M5 6.800 8 9.800l3-3M3 13h10").shortcut_hint("U").on_press(show)
}

/// Under the list, only while there is something about a new version.
pub fn notice(s: &App, t: &Theme) -> Option<El> {
    let said = s.updates.news()?;
    Some(
        row()
            .key("update-notice")
            .role("button")
            .label(said.clone())
            .has_popup(rune::HasPopup::Dialog)
            .focusable(true)
            .w_full()
            .h(40.0)
            .px(18.0)
            .gap(8.0)
            .items_center()
            .border_sides([1.0, 0.0, 0.0, 0.0], t.line)
            .hover_fill(t.hover)
            .press_fill(t.active)
            .on_press(show)
            .child(text(said).font(MEDIUM).color(t.text).truncate().min_w(0.0).grow(1.0))
            .child(icon("M6.500 4.500 10 8l-3.500 3.500", 14.0, t.text_3)),
    )
}

/// Over the window, while it is open.
pub fn panel(s: &App, t: &Theme) -> Option<El> {
    let u = &s.updates;
    if !u.open {
        return None;
    }
    let busy = s.outbox.busy();
    let ready = if busy {
        "A decision is on its way to GitHub. You can restart once it has arrived."
    } else if s.outbox.failed() {
        "A decision did not reach GitHub, and its notice goes away when Twoup restarts. Look at it first."
    } else {
        "Restart to use it. What you decided and what you were writing is kept."
    };
    let new = u.release.as_ref().map_or(u.this, |r| r.version);
    let kept = "This version was not changed and works as before.";
    let (title, said) = match &u.phase {
        Phase::Idle | Phase::Checking => ("Looking for a new version…".into(), None),
        Phase::Current => ("You have the latest version".into(), None),
        Phase::NoReleases => ("No version has been published yet".into(), Some("When there is one, you can install it from here.".into())),
        Phase::Found(None) => (format!("Twoup {new} is available"), None),
        Phase::Found(Some(stuck)) => (format!("Twoup {new} is available"), Some(stuck.say())),
        Phase::Getting(Step::Download(_)) => (format!("Downloading Twoup {new}"), Some("You can keep working. Nothing changes until it is complete.".into())),
        Phase::Getting(_) => (format!("Installing Twoup {new}"), None),
        Phase::Ready => (format!("Twoup {new} is installed"), Some(ready.into())),
        Phase::Failed { installing: true, why } => (format!("Twoup {new} was not installed"), Some(format!("{} {kept}", why.say()))),
        Phase::Failed { why, .. } => ("Could not look for a new version".into(), Some(why.say())),
    };
    let head = row()
        .key("update-head")
        .w_full()
        .gap(12.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(text(title).key("update-title").role("heading").level(2).font(HEAD).color(t.text).wrap())
                .child(text(format!("You have {}", u.this)).key("update-this").font(SMALL).color(t.text_2)),
        )
        .child(icon_button(t, "update-close", "Close", CROSS).mt(-3.0).mr(-6.0).on_press(close));
    let mut e = col().w_full().gap(14.0).child(head);
    if let Some(said) = said {
        e = e.child(text(said).key("update-said").font(BODY).color(t.text_2).wrap());
    }
    if let Phase::Getting(step) = u.phase {
        let n = if let Step::Download(n) = step { n.clamp(0.0, 1.0) } else { 1.0 };
        e = e.child(
            row()
                .key("update-progress")
                .w_full()
                .gap(10.0)
                .items_center()
                .child(
                    row()
                        .key("update-bar")
                        .role("progressbar")
                        .label("Download")
                        .range_value(f64::from(percent(n)), 0.0, 100.0)
                        .w(BAR)
                        .h(4.0)
                        .radius(2.0)
                        .fill(t.line_strong)
                        .child(el().w(BAR * n).h(4.0).radius(2.0).fill(t.text)),
                )
                .child(row().w(34.0).justify_end().child(text(format!("{}%", percent(n))).font(NUMBER).color(t.text_2).single_line().a11y_hidden())),
        );
    }
    let notes = u.release.as_ref().map(|r| plain(&r.notes)).filter(|n| !n.is_empty() && matches!(u.phase, Phase::Found(_) | Phase::Getting(_) | Phase::Ready));
    if let Some(notes) = notes {
        e = e.child(
            col().key("update-news").w_full().gap(6.0).child(text("What's new").role("heading").level(3).font(SMALL_MEDIUM).color(t.text_2)).child(
                col()
                    .key("update-notes")
                    .role("region")
                    .label("What's new")
                    .focusable(true)
                    .w_full()
                    .max_h(240.0)
                    .px(12.0)
                    .py(10.0)
                    .radius(8.0)
                    .fill(t.raised)
                    .scroll(ScrollSpec::default())
                    .child(text(notes).font(BODY).color(t.text).wrap()),
            ),
        );
    }
    let press = |label, on: bool| {
        let b = button(t, "update-go", label, None, true);
        if on { b.on_press(go) } else { b.disabled(true).opacity(0.4) }
    };
    let by_hand = |primary| button(t, if primary { "update-go" } else { "update-page" }, "Open download page", None, primary).on_press(page);
    let mut buttons = Vec::new();
    match &u.phase {
        Phase::Found(None) => buttons.push(press("Install", true)),
        Phase::Found(Some(_)) => buttons.push(by_hand(true)),
        Phase::Getting(Step::Download(_)) => buttons.push(button(t, "update-cancel", "Cancel", None, false).on_press(cancel)),
        Phase::Ready => buttons.extend([button(t, "update-later", "Later", None, false).on_press(close), press("Restart now", !busy)]),
        Phase::Failed { installing, .. } => {
            buttons.extend(installing.then(|| by_hand(false)));
            buttons.push(press("Try again", true));
        }
        _ => {}
    }
    let auto = u.from.as_ref().is_none_or(|(_, place)| !place.built()).then(|| {
        let mut tick = el().size(16.0, 16.0).radius(5.0).center();
        tick = if u.auto { tick.fill(t.button).child(icon(CHECK, 16.0, t.on_button)) } else { tick.border(1.2, t.text_3) };
        row()
            .key("update-auto")
            .role("checkbox")
            .checked(u.auto)
            .label("Check once a day")
            .focusable(true)
            .h(28.0)
            .gap(8.0)
            .items_center()
            .on_press(toggle_auto)
            .child(tick)
            .child(text("Check once a day").font(BODY).color(t.text_2).single_line())
    });
    e = e.child(row().key("update-foot").w_full().min_h(28.0).gap(8.0).items_center().children(auto).child(el().grow(1.0)).children(buttons));
    let card = col()
        .key("update-panel")
        .role("dialog")
        .label("Updates")
        .modal_tx(true, close)
        .w(WIDE)
        .px(18.0)
        .py(18.0)
        .radius(12.0)
        .fill(t.popover)
        .border(1.0, t.line_strong)
        .shadow(12.0, 40.0, rune::Color::BLACK.alpha(if t.dark { 0.6 } else { 0.18 }))
        .transition(Transition::scale(0.97).combined(Transition::opacity()))
        .transition_motion(motion::SNAP, motion::SNAP_EXIT)
        .child(e);
    let all = |e: El| e.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    Some(
        all(el().key("update-layer"))
            .child(all(el().key("update-shade")).fill(rune::Color::BLACK.alpha(if t.dark { 0.45 } else { 0.2 })).transition(Transition::opacity()).transition_motion(motion::SNAP, motion::SNAP_EXIT))
            .child(all(col()).center().child(card)),
    )
}

/// The notes without their Markdown marks. Nothing in them can be pressed.
fn plain(notes: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    // No gap between a heading and what it is over.
    let mut head = true;
    for line in notes.chars().take(NOTES).collect::<String>().lines() {
        let line = line.trim();
        let over = line.starts_with('#') || line.starts_with("**") && line.ends_with("**");
        let line = line.trim_start_matches('#').trim_start();
        let (dot, line) = match line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            Some(rest) => ("•  ", rest),
            None => ("", line),
        };
        let line = format!("{dot}{}", links(&line.replace("**", "").replace('`', "")));
        if !line.is_empty() || !head {
            head = over || line.is_empty();
            out.push(line);
        }
    }
    let cut = notes.chars().nth(NOTES).is_some();
    let end = if cut { "\n…" } else { "" };
    format!("{}{end}", out.join("\n").trim_end())
}

/// `[words](address)` as its words.
fn links(line: &str) -> String {
    let (mut out, mut rest) = (String::new(), line);
    while let Some((before, from)) = rest.split_once('[') {
        out.push_str(before);
        match from.split_once("](").and_then(|(words, after)| Some((words, after.split_once(')')?.1))) {
            Some((words, after)) => {
                out.push_str(words);
                rest = after;
            }
            None => {
                out.push('[');
                rest = from;
            }
        }
    }
    out + rest
}

/// For pictures.
pub fn picture(s: &mut App, phase: Phase) {
    let u = &mut s.updates;
    u.open = true;
    u.release = Some(Release::sample());
    u.phase = phase;
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
