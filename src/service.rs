//! The part that does the work: it owns the inbox, the answers and what goes to GitHub, and tells
//! every window. `docs/SERVICE.md` says why it is split like this.
//!
//! A window counts the ten seconds of a decision itself and only then sends it here, so nothing that
//! waits can go off without its window. What arrives is written down before it is done, and done once.

use crate::github::{self, Gh, Look, News, Pull, Trouble};
use crate::inbox::{self, Story};
use crate::journal::Journal;
use crate::outbox::{self, Job};
use crate::wire::{self, CAPTURE, DOWN, Down, Fate, Frame, Hello, Hub, Name, Order, PIECE, SILENCE, Told, UP, Up};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

/// How long the service stays after its last window left.
const IDLE: Duration = Duration::from_secs(30);
/// More decisions than anybody takes while the first one is being sent.
const QUEUE: usize = 32;
/// How long the first line may take.
const FIRST: Duration = Duration::from_secs(10);
/// How long a window may take to read the last things it is told.
const LAST: Duration = Duration::from_secs(3);
/// More windows than anybody has.
const WINDOWS: usize = 32;
/// What may wait for a window that doesn't read. It is let go of after that, and connects again.
const BEHIND: usize = 3 * DOWN;
/// Time that passed without the clock noticing: this computer was asleep.
const SLEPT: Duration = Duration::from_secs(30);

type Find = Arc<dyn Fn() -> Option<Gh> + Send + Sync>;

/// The folder of the service, inside the inbox.
pub fn place(root: &Path) -> PathBuf {
    root.join("service")
}

pub fn socket(root: &Path) -> PathBuf {
    place(root).join("socket")
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // What a thread that failed left half done is not worse than nobody being served anymore.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Service {
    root: PathBuf,
    find: Find,
    hub: Hub,
    state: Mutex<State>,
    /// Someone left, or something was sent.
    bell: Condvar,
    journal: Mutex<Journal>,
    /// Only one thread writes what was seen: it reads the file first.
    seen: Mutex<()>,
    jobs: Mutex<Sender<(String, Job)>>,
    looks: Mutex<Sender<Look>>,
}

#[derive(Default)]
struct State {
    windows: Vec<Window>,
    next: u64,
    /// The last of each, for whoever comes next.
    inbox: wire::Inbox,
    list: Option<github::Inbox>,
    trouble: Option<Trouble>,
    /// How many are being sent.
    sending: usize,
    /// It takes nothing new and ends as soon as it can.
    closing: bool,
}

struct Window {
    /// Which connection this is. The same window can come back with another one.
    turn: u64,
    id: String,
    look: Look,
    out: Arc<Out>,
}

/// What waits to be written to a window.
struct Out {
    line: Mutex<Waiting>,
    bell: Condvar,
    stream: UnixStream,
}

#[derive(Default)]
struct Waiting {
    said: VecDeque<Arc<Vec<u8>>>,
    size: usize,
    /// The one asked for last goes first: it is the one on screen.
    shots: Vec<Name>,
    /// It ends once what was said to it is written.
    last: bool,
    over: bool,
}

/// The pull request a window asked for last. The ones before it aren't on screen anymore.
#[derive(Default)]
struct Wanted {
    /// Whether there will be no more, and the last one.
    last: Mutex<(bool, Option<Pull>)>,
    bell: Condvar,
}

impl Wanted {
    fn put(&self, p: Option<Pull>) {
        let mut l = lock(&self.last);
        *l = (p.is_none(), p);
        self.bell.notify_one();
    }

    fn next(&self, wait: Duration) -> Result<Pull, RecvTimeoutError> {
        let (mut l, _) = self.bell.wait_timeout_while(lock(&self.last), wait, |l| !l.0 && l.1.is_none()).unwrap_or_else(PoisonError::into_inner);
        if l.0 { Err(RecvTimeoutError::Disconnected) } else { l.1.take().ok_or(RecvTimeoutError::Timeout) }
    }
}

/// Reads until a moment, however slowly it comes.
struct Until<'a>(&'a UnixStream, Instant);

impl Read for Until<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.1.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()).ok_or(ErrorKind::TimedOut)?;
        self.0.set_read_timeout(Some(left))?;
        self.0.read(buf)
    }
}

impl Out {
    fn say(&self, frame: &Arc<Vec<u8>>) {
        let mut l = lock(&self.line);
        l.size += frame.len();
        l.said.push_back(frame.clone());
        if l.size > BEHIND {
            drop(l);
            return self.end();
        }
        self.bell.notify_one();
    }

    fn tell(&self, v: &Down) {
        if let Ok(f) = wire::pack(v, DOWN) {
            self.say(&Arc::new(f));
        }
    }

    fn end(&self) {
        lock(&self.line).over = true;
        self.bell.notify_one();
        // Also wakes whoever is reading from it or writing to it.
        let _ = self.stream.shutdown(Shutdown::Both);
    }

    /// Says what is left to say, and ends.
    fn finish(&self) {
        lock(&self.line).last = true;
        self.bell.notify_one();
    }

    /// Writes until the connection ends. Between two pieces of a capture goes everything else.
    fn write(&self, root: &Path) -> io::Result<()> {
        let mut to = &self.stream;
        let mut shot: Option<(Name, File, u64)> = None;
        loop {
            let mut l = lock(&self.line);
            while !l.over && !l.last && l.said.is_empty() && l.shots.is_empty() && shot.is_none() {
                l = self.bell.wait(l).unwrap_or_else(PoisonError::into_inner);
            }
            if l.over {
                return Ok(());
            }
            if let Some(f) = l.said.pop_front() {
                l.size -= f.len();
                drop(l);
                to.write_all(&f)?;
                continue;
            }
            if l.last {
                return Ok(());
            }
            let Some((name, file, left)) = &mut shot else {
                let Some(name) = l.shots.pop() else { continue };
                drop(l);
                match capture(root, &name) {
                    Ok((file, size)) => {
                        self.tell(&Down::Shot { name: name.clone(), size });
                        shot = Some((name, file, size)).filter(|s| s.2 > 0);
                    }
                    Err(why) => self.tell(&Down::NoShot { name, why }),
                }
                continue;
            };
            drop(l);
            let mut buf = vec![0; PIECE.min(*left as usize)];
            match file.read_exact(&mut buf) {
                Ok(()) => {
                    *left -= buf.len() as u64;
                    to.write_all(&wire::piece(&buf))?;
                }
                Err(e) => {
                    self.tell(&Down::NoShot { name: name.clone(), why: e.to_string() });
                    *left = 0;
                }
            }
            if *left == 0 {
                shot = None;
            }
        }
    }
}

/// Opens a capture, if its story says that it has it.
fn capture(root: &Path, n: &Name) -> Result<(File, u64), String> {
    let story = Story::load(root, &n.repo, n.pr).filter(|s| [&s.before, &s.after].into_iter().flatten().any(|s| s.file == n.file));
    let name = Path::new(&n.file).file_name().filter(|_| story.is_some()).ok_or("it is no longer in the inbox")?;
    let path = inbox::folder(root, &n.repo, n.pr).join(name);
    let there = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
    if !there.is_file() {
        return Err("it isn't a file".into());
    }
    let file = File::open(&path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    if size > CAPTURE { Err(format!("it is larger than {} MB", CAPTURE >> 20)) } else { Ok((file, size)) }
}

impl Service {
    /// Starts watching the inbox and GitHub. `kept` is whether what is sent is written down on disk,
    /// which only the one that has the lock may do.
    pub fn start(root: &Path, find: impl Fn() -> Option<Gh> + Send + Sync + 'static, off: bool, kept: bool) -> Arc<Service> {
        let find: Find = Arc::new(find);
        let hub = match () {
            _ if off => Hub::Off,
            _ if find().is_some() => Hub::On,
            _ => Hub::Missing,
        };
        let (jobs, todo) = channel::<(String, Job)>();
        let (looks, looked) = channel();
        // Nobody is looking yet.
        let _ = looks.send(Look::Away);
        let service = Arc::new(Service {
            root: root.to_owned(),
            find: find.clone(),
            hub,
            state: Mutex::default(),
            bell: Condvar::new(),
            journal: Mutex::new(Journal::open(kept.then(|| place(root)))),
            seen: Mutex::new(()),
            jobs: Mutex::new(jobs),
            looks: Mutex::new(looks),
        });
        lock(&service.state).inbox = inbox::everything(root);
        // These end when the service does, so they can't be what keeps it.
        let weak = Arc::downgrade(&service);
        inbox::watch_all(root.to_owned(), {
            let weak = weak.clone();
            move || weak.upgrade().map(|s| s.refresh()).is_some()
        });
        if !off {
            let (dir, weak, find) = (root.join("github"), weak.clone(), find.clone());
            thread::spawn(move || github::watch_list(&dir, || find(), &looked, |n| weak.upgrade().map(|s| s.heard(n)).is_some()));
        }
        let root = root.to_owned();
        thread::spawn(move || {
            for (id, job) in todo {
                // Even if everybody left: it was decided, and its time to take it back is over.
                let done = outbox::carry(find(), &root, &job);
                let Some(s) = Weak::upgrade(&weak) else { return };
                s.sent(&id, Fate::Sent(Box::new(done)));
            }
        });
        service
    }

    fn all(&self, state: &State, v: &Down) {
        let Ok(f) = wire::pack(v, DOWN).map(Arc::new) else { return };
        for w in &state.windows {
            w.out.say(&f);
        }
    }

    /// Reads the folder, and tells everybody if it isn't the same.
    fn refresh(&self) {
        let mut st = lock(&self.state);
        let now = inbox::everything(&self.root);
        if st.inbox != now {
            st.inbox = now;
            self.all(&st, &Down::Inbox(st.inbox.clone()));
        }
    }

    fn heard(&self, n: News) {
        let mut st = lock(&self.state);
        match n {
            News::Inbox(i) => {
                (st.list, st.trouble) = (Some(i.clone()), None);
                self.all(&st, &Down::List(i));
            }
            News::Trouble(t) => {
                st.trouble = Some(t.clone());
                self.all(&st, &Down::Trouble(t));
            }
            News::Pull { .. } => {}
        }
    }

    /// Something was sent, or it couldn't be.
    fn sent(&self, id: &str, fate: Fate) {
        self.refresh();
        let mut st = lock(&self.state);
        st.sending -= 1;
        if let Some((told, window)) = lock(&self.journal).end(id, fate) {
            let v = Down::Fate(told);
            match st.windows.iter().find(|w| w.id == window) {
                Some(w) => w.out.tell(&v),
                // Whoever is there should know. If nobody is, whoever comes next.
                None => self.all(&st, &v),
            }
        }
        drop(st);
        self.bell.notify_all();
    }

    /// Takes nothing new, and ends once what is being sent has arrived.
    fn retire(&self) {
        lock(&self.state).closing = true;
        self.bell.notify_all();
    }

    /// How the windows are looked at, all together. `again` is the one that just said it.
    fn look(&self, st: &State, was: Look, again: Option<Look>) {
        let now = most(st);
        if now != was || again == Some(now) {
            let _ = lock(&self.looks).send(now);
        }
    }

    /// Talks with whoever is at the other end, until one of the two leaves.
    pub fn serve(self: &Arc<Self>, stream: UnixStream) -> io::Result<()> {
        stream.set_write_timeout(Some(Duration::from_secs(60)))?;
        let hello = Hello::read(&mut Until(&stream, Instant::now() + FIRST))?;
        (&stream).write_all(Hello::new(&[]).line().as_bytes())?;
        let word = |i: usize| hello.rest.get(i).map(String::as_str);
        // Any version can ask for this.
        if word(0) == Some("retire") && wire::newer(&hello.version, env!("CARGO_PKG_VERSION")) {
            self.retire();
        }
        let Some(id) = word(1).filter(|id| word(0) == Some("window") && hello.protocol == wire::PROTOCOL && (8..=64).contains(&id.len())) else { return Ok(()) };
        // One on this computer is gone when its connection ends. From afar nobody says so.
        let beat = word(2) == Some("beat");
        stream.set_read_timeout(beat.then_some(SILENCE))?;
        let out = Arc::new(Out { line: Mutex::default(), bell: Condvar::new(), stream: stream.try_clone()? });
        let Some(turn) = self.enter(id, &out) else { return Ok(()) };
        let writer = thread::spawn({
            let (out, root) = (out.clone(), self.root.clone());
            move || {
                let _ = out.write(&root);
                out.end();
            }
        });
        let want = Arc::new(Wanted::default());
        if self.hub != Hub::Off {
            let (find, dir, out, want) = (self.find.clone(), self.root.join("github"), out.clone(), want.clone());
            thread::spawn(move || {
                github::watch_open(&dir, || find(), |wait| want.next(wait), |p, kept, trouble| {
                    let v = |kept, trouble| Down::Open { pull: Box::new(p.clone()), kept, trouble };
                    match wire::pack(&v(kept.map(|k| Box::new(k.clone())), trouble), DOWN) {
                        Ok(f) => out.say(&Arc::new(f)),
                        Err(_) => out.tell(&v(None, Some(Trouble::Other("there is too much of it to show".into())))),
                    }
                    !lock(&out.line).over
                });
            });
        }
        let end = self.listen(&stream, beat, id, turn, &out, &want);
        out.end();
        want.put(None);
        self.leave(turn);
        let _ = writer.join();
        end
    }

    /// A window that comes back takes the place of its earlier connection, and nothing that was still
    /// on its way there counts anymore.
    fn enter(&self, id: &str, out: &Arc<Out>) -> Option<u64> {
        let mut st = lock(&self.state);
        if st.closing {
            return None;
        }
        let was = most(&st);
        st.windows.retain(|w| {
            let same = w.id == id;
            if same {
                w.out.end();
            }
            !same
        });
        if st.windows.len() >= WINDOWS {
            return None;
        }
        st.next += 1;
        let turn = st.next;
        out.tell(&Down::Start { github: self.hub });
        out.tell(&Down::Seen(inbox::seen(&self.root)));
        out.tell(&Down::Inbox(st.inbox.clone()));
        if let Some(l) = &st.list {
            out.tell(&Down::List(l.clone()));
        }
        if let Some(t) = &st.trouble {
            out.tell(&Down::Trouble(t.clone()));
        }
        st.windows.push(Window { turn, id: id.into(), look: Look::Here, out: out.clone() });
        for told in lock(&self.journal).unheard(|w| st.windows.iter().any(|o| o.id == w)) {
            out.tell(&Down::Fate(told));
        }
        self.look(&st, was, Some(Look::Here));
        drop(st);
        self.bell.notify_all();
        Some(turn)
    }

    fn leave(&self, turn: u64) {
        let mut st = lock(&self.state);
        let was = most(&st);
        st.windows.retain(|w| w.turn != turn);
        self.look(&st, was, None);
        drop(st);
        self.bell.notify_all();
    }

    fn listen(&self, stream: &UnixStream, beat: bool, id: &str, turn: u64, out: &Out, want: &Wanted) -> io::Result<()> {
        let mut from = io::BufReader::new(stream);
        let mut last = SystemTime::now();
        loop {
            let said = match wire::read(&mut from, UP)? {
                Frame::Said(v) => v,
                Frame::Piece(_) => return Err(ErrorKind::InvalidData.into()),
                // Whoever decided it would wait for an answer that never comes. This way it asks.
                Frame::Unknown(v) if v.starts_with(b"{\"Do\"") => return Err(ErrorKind::InvalidData.into()),
                Frame::Unknown(_) => continue,
            };
            // The read doesn't notice that this computer slept, and what it gets then is from before.
            let now = SystemTime::now();
            if beat && now.duration_since(last).unwrap_or_default() > SLEPT {
                return Err(ErrorKind::TimedOut.into());
            }
            last = now;
            match said {
                Up::Ping => out.tell(&Down::Pong),
                Up::Want(p) => want.put(Some(*p)),
                Up::Look(look) => {
                    let mut st = lock(&self.state);
                    let was = most(&st);
                    if let Some(w) = st.windows.iter_mut().find(|w| w.turn == turn) {
                        w.look = look;
                        self.look(&st, was, Some(look));
                    }
                }
                Up::Shot(name) => {
                    let mut l = lock(&out.line);
                    l.shots.retain(|n| *n != name);
                    // Nobody looks at this many. The oldest are for what isn't on screen anymore.
                    if l.shots.len() >= 16 {
                        l.shots.remove(0);
                    }
                    l.shots.push(name);
                    out.bell.notify_one();
                }
                Up::Mark { key, seen } => self.mark(turn, key, seen),
                Up::Do { id: order, order: what } => self.take(id, turn, out, order, what)?,
                Up::Ask(ids) => self.ask(id, turn, out, ids),
                Up::Heard(ids) => lock(&self.journal).heard(&ids),
            }
        }
    }

    fn mark(&self, turn: u64, key: String, seen: crate::flow::Seen) {
        let _turn = lock(&self.seen);
        // From a connection that another one took the place of, which may have said something later.
        if !lock(&self.state).windows.iter().any(|w| w.turn == turn) {
            return;
        }
        let mut all = HashMap::from([(key.clone(), seen.clone())]);
        // Without it, everything looks as new again the next time. There is nothing to do about it.
        let _ = inbox::keep_seen(&self.root, &key, &mut all);
        let st = lock(&self.state);
        let Ok(f) = wire::pack(&Down::Seen(HashMap::from([(key, seen)])), DOWN).map(Arc::new) else { return };
        for w in st.windows.iter().filter(|w| w.turn != turn) {
            w.out.say(&f);
        }
    }

    /// Does what was decided, unless it was done already.
    fn take(&self, window: &str, turn: u64, out: &Out, id: String, order: Order) -> io::Result<()> {
        if !(8..=80).contains(&id.len()) {
            return Err(ErrorKind::InvalidData.into());
        }
        let mut st = lock(&self.state);
        if !st.windows.iter().any(|w| w.turn == turn) {
            // This window has another connection, which may have said already that this one never came.
            return Err(ErrorKind::ConnectionAborted.into());
        }
        let mut journal = lock(&self.journal);
        if let Some(told) = journal.of(&id) {
            out.tell(&Down::Fate(told.clone()));
            return Ok(());
        }
        let (repo, number, act) = match &order {
            Order::Answer { repo, pr, .. } => (repo.clone(), *pr, None),
            Order::Send(job) => (job.repo().to_owned(), job.number(), Some(job.act().clone())),
        };
        let told = |fate| Told { id: id.clone(), repo, number, act, fate };
        let no = match () {
            _ if st.closing => Some("Twoup was being updated. Try again"),
            _ if st.sending >= QUEUE => Some("There are too many waiting to be sent. Try again"),
            _ => None,
        };
        if let Some(why) = no {
            let told = told(Fate::Never(why.into()));
            let _ = journal.add(window, vec![told.clone()]);
            out.tell(&Down::Fate(told));
            return Ok(());
        }
        match order {
            Order::Answer { repo, pr, revision, decision } => {
                let told = told(Fate::Kept(self.answer(&repo, pr, revision, decision.as_ref())));
                let _ = journal.add(window, vec![told.clone()]);
                drop((journal, st));
                self.refresh();
                out.tell(&Down::Fate(told));
            }
            Order::Send(job) => {
                let told = told(Fate::Sending);
                if journal.add(window, vec![told.clone()]).is_err() {
                    // It now says that this one was never sent, and why.
                    out.tell(&Down::Fate(journal.of(&id).cloned().unwrap_or(told)));
                    return Ok(());
                }
                st.sending += 1;
                out.tell(&Down::Fate(told));
                let _ = lock(&self.jobs).send((id, *job));
            }
        }
        Ok(())
    }

    /// Writes an answer for the agent, or takes it back. A window that is behind can't replace what was said
    /// about a newer revision.
    fn answer(&self, repo: &str, pr: u32, revision: u32, decision: Option<&inbox::Decision>) -> Result<(), String> {
        let dir = inbox::folder(&self.root, repo, pr);
        let now = Story::load(&self.root, repo, pr).map_or(0, |s| s.revision);
        let there = inbox::read::<inbox::Decision>(&dir.join("decision.json")).map(|d| d.revision);
        let old = match decision {
            Some(d) => d.revision != revision || revision != now,
            None => there.is_some_and(|r| r != revision),
        };
        if old {
            return Err("this pull request changed in the meantime. Look at it again".into());
        }
        inbox::answer(&dir, decision).map_err(|e| e.to_string())
    }

    /// Says what came of each one. One that never came is written down as such: it can't come later.
    fn ask(&self, window: &str, turn: u64, out: &Out, ids: Vec<String>) {
        let st = lock(&self.state);
        if !st.windows.iter().any(|w| w.turn == turn) {
            return;
        }
        let mut journal = lock(&self.journal);
        let mut new: Vec<Told> = Vec::new();
        for id in ids.into_iter().filter(|id| id.len() <= 80).take(64) {
            if let Some(told) = journal.of(&id) {
                out.tell(&Down::Fate(told.clone()));
            } else if !new.iter().any(|t| t.id == id) {
                new.push(Told { id, repo: String::new(), number: 0, act: None, fate: journal.unknown() });
            }
        }
        if !new.is_empty() {
            let _ = journal.add(window, new.clone());
        }
        for told in new {
            out.tell(&Down::Fate(told));
        }
    }

    /// Waits until there is nobody left to serve.
    fn rest(&self, idle: Duration) {
        let mut st = lock(&self.state);
        loop {
            if st.sending > 0 || !st.closing && !st.windows.is_empty() {
                st = self.bell.wait(st).unwrap_or_else(PoisonError::into_inner);
                continue;
            }
            if !st.closing {
                let (now, wait) = self.bell.wait_timeout_while(st, idle, |st| st.windows.is_empty() && st.sending == 0 && !st.closing).unwrap_or_else(PoisonError::into_inner);
                st = now;
                if !wait.timed_out() {
                    continue;
                }
            }
            st.closing = true;
            for w in &st.windows {
                w.out.finish();
            }
            // They should hear what came of the last thing sent. One that doesn't read is told by the next service.
            let (st, _) = self.bell.wait_timeout_while(st, LAST, |st| !st.windows.is_empty()).unwrap_or_else(PoisonError::into_inner);
            for w in &st.windows {
                w.out.end();
            }
            return;
        }
    }
}

fn most(st: &State) -> Look {
    let is = |look| st.windows.iter().any(|w| w.look == look);
    if is(Look::Here) {
        Look::Here
    } else if is(Look::Aside) {
        Look::Aside
    } else {
        Look::Away
    }
}

/// `twoup serve`: serves until nobody needs it. Only one does it for each inbox, and any other ends
/// right away.
pub fn run(root: &Path) -> io::Result<()> {
    let dir = place(root);
    // Fails if the folder is somebody else's.
    github::private(&dir)?;
    let alone = File::options().create(true).truncate(false).write(true).open(dir.join("lock"))?;
    match alone.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(()),
        Err(TryLockError::Error(e)) => return Err(e),
    }
    let at = socket(root);
    // Whoever left it there is gone: this one has the lock.
    match fs::remove_file(&at) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let service = Service::start(root, github::find, github::off(), true);
    let listener = UnixListener::bind(&at)?;
    thread::spawn({
        let service = service.clone();
        move || {
            let here = Arc::new(AtomicUsize::new(0));
            for stream in listener.incoming() {
                let Ok(stream) = stream else {
                    // Too many open files, most likely. It passes.
                    thread::sleep(Duration::from_millis(100));
                    continue;
                };
                // Also counts the ones that haven't said yet what they want.
                if here.load(Ordering::Relaxed) >= 2 * WINDOWS {
                    continue;
                }
                here.fetch_add(1, Ordering::Relaxed);
                let (service, here) = (service.clone(), here.clone());
                thread::spawn(move || {
                    let _ = service.serve(stream);
                    here.fetch_sub(1, Ordering::Relaxed);
                });
            }
        }
    });
    // Tests don't have half a minute.
    let idle = std::env::var("TWOUP_IDLE_MS").ok().filter(|_| cfg!(debug_assertions)).and_then(|v| v.parse().ok());
    service.rest(idle.map_or(IDLE, Duration::from_millis));
    // The lock goes with the process: until then a thread of this one could still write something.
    std::mem::forget(alone);
    fs::remove_file(&at)
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
