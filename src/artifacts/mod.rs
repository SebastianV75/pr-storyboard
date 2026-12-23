//! What agents published on a pull request in GitHub: pages and documents with their captures in
//! them. GitHub calls them artifacts. They are read with `gh api`, so nothing else has to be
//! installed, and only read.
//!
//! All of it is written by whoever opened the pull request. [`page`] takes the pictures out without
//! running or opening anything. Here they are checked, and kept as files under names made up here.

mod label;
mod page;

use crate::data::{Capture, Shots};
use crate::github::{Gh, Pull, Trouble, private, seconds, too_much};
use crate::inbox::{keep, now, read};
pub use label::hidden;
use label::{Say, clean, plain, say};
use page::{Page, Shot};
use rune::Waker;
use rune::image::{ImageLimits, RasterFormat, probe_raster_with_format};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use std::{fs, thread};

/// Goes up when the same page would be read in another way, so it is read again.
const FORMAT: u32 = 2;
/// How many come in one answer, and how many answers are asked for. Each one carries whole pages.
const EACH: usize = 5;
const PAGES: usize = 6;
/// Publishing doesn't always count as a change of the pull request, so now and then it is asked.
const AGAIN: u64 = 600;
/// The most one picture can be: its file, and its pixels, on a side and in all.
const FILE: usize = 24 << 20;
const SIDE: u32 = 16_384;
const PIXELS: u64 = 40_000_000;
/// Smaller than this on both sides it is an icon.
const ICON: u32 = 48;
/// The most pictures and bytes kept of one pull request.
const PICTURES: usize = 120;
const ALL: usize = 160 << 20;

/// A picture that is kept: its file, by the name it was given here, and its size.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    file: String,
    size: [u32; 2],
}

/// A capture, or two when the page says which one is from before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    /// What the page calls it. Can be empty.
    pub name: String,
    /// The heading it is under.
    pub heading: String,
    before: Option<Kept>,
    after: Kept,
}

/// One published document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub number: u32,
    pub name: String,
    pub by: String,
    /// The commit it was published for.
    pub commit: String,
    /// Seconds since 1970.
    pub at: u64,
    pub pictures: Vec<Picture>,
    /// How it starts, for when there is nothing to look at.
    pub words: String,
    /// Pictures that are on other servers, and ones that can't be shown.
    pub elsewhere: u32,
    pub odd: u32,
}

/// Everything published on one pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    format: u32,
    repo: String,
    number: u32,
    /// What the pull request was like, and when this was read.
    head: String,
    updated: u64,
    read: u64,
    pub documents: Vec<Document>,
    /// There are more on GitHub.
    pub more: bool,
}

/// What the background says about a pull request.
pub struct Told {
    pub pull: Box<Pull>,
    /// Nothing if it is what was already said.
    pub found: Option<Gallery>,
    pub trouble: Option<Trouble>,
}

/// [`Found`], as the window shows it.
#[derive(Default)]
pub struct Gallery {
    pub documents: Vec<Document>,
    pub more: bool,
    /// Every picture, with the document it is in and where it is there.
    pub all: Vec<(usize, usize, &'static Shots)>,
}

impl Gallery {
    pub fn capture(&self, at: usize) -> Option<Capture> {
        self.all.get(at).map(|p| Capture::Shots(p.2))
    }

    /// The one that says the most at a glance: the first that is compared in the first document
    /// that has any, or its first. Another document can be about an older commit.
    pub fn cover(&self) -> Option<Capture> {
        let doc = self.all.first()?.0;
        self.capture(self.all.iter().position(|p| p.0 == doc && p.2.before.is_some()).unwrap_or(0))
    }

    /// Where the same capture as `s` is.
    pub fn find(&self, s: &Shots) -> Option<usize> {
        self.all.iter().position(|p| (&p.2.before, &p.2.after) == (&s.before, &s.after))
    }

    /// Whether it says the same as `o`. The files are named after what is in them.
    pub fn same(&self, o: &Gallery) -> bool {
        (&self.documents, self.more) == (&o.documents, o.more)
    }

    fn new(f: Found, dir: &Path) -> Gallery {
        let mut all = Vec::new();
        for (d, doc) in f.documents.iter().enumerate() {
            for (i, p) in doc.pictures.iter().enumerate() {
                let file = |k: &Kept| (dir.join(&k.file), k.size);
                // It lives as long as the window, like every pull request does.
                all.push((d, i, &*Box::leak(Box::new(Shots { before: p.before.as_ref().map(file), after: file(&p.after), marks: Vec::new(), published: true }))));
            }
        }
        Gallery { documents: f.documents, more: f.more, all }
    }
}

/// The folder for the pictures of a pull request.
pub fn folder(file: &Path) -> PathBuf {
    file.with_extension("artifacts")
}

impl Found {
    fn load(dir: &Path, p: &Pull) -> Option<Found> {
        read(&dir.join("index.json")).filter(|f: &Found| {
            // Only names made up here are ever opened.
            let fine = |k: &Kept| k.file.split_once('.').is_some_and(|(n, e)| n.len() == 16 && n.bytes().all(|b| b.is_ascii_hexdigit()) && ["png", "jpg", "webp"].contains(&e));
            (f.format, f.number, &f.repo) == (FORMAT, p.number, &p.repo) && f.files().all(fine)
        })
    }

    fn files(&self) -> impl Iterator<Item = &Kept> {
        self.documents.iter().flat_map(|d| &d.pictures).flat_map(|p| p.before.iter().chain([&p.after]))
    }

    fn old(&self, p: &Pull) -> bool {
        self.head != p.head_sha || self.updated != p.updated || now().abs_diff(self.read) > AGAIN
    }
}

#[derive(Deserialize)]
struct RawUser {
    login: String,
}

#[derive(Deserialize)]
struct Raw {
    number: u32,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    commit_oid: Option<String>,
    #[serde(default)]
    creator: Option<RawUser>,
    #[serde(default)]
    updated_at: Option<String>,
}

/// Reads everything published on `p`, and until when to leave GitHub alone. The pictures end up in
/// `dir`; those of `was` are left there, because the window still shows them.
fn fetch(gh: &Gh, p: &Pull, dir: &Path, was: &Found) -> Result<(Found, Option<u64>), Trouble> {
    let at = p.api().ok_or_else(|| Trouble::Other("unexpected repository name".into()))?;
    let mut f = Found { format: FORMAT, repo: p.repo.clone(), number: p.number, head: p.head_sha.clone(), updated: p.updated, read: now(), ..Found::default() };
    let mut store = Store { dir, known: was.files().map(|k| k.file.clone()).collect(), sizes: HashMap::new(), left: ALL, room: PICTURES };
    let mut until = None;
    let list = |each: usize, page: usize| {
        let start = Instant::now();
        let got = gh.list::<Raw>(&format!("{at}/pulls/{}/artifacts?commit_oid=all&per_page={each}&page={page}", p.number));
        let heavy = got.as_ref().is_err_and(|e| too_much(e, start.elapsed()));
        (got, heavy)
    };
    let mut seen = HashSet::new();
    let (mut left_out, mut slow) = (false, false);
    for page in 1..=PAGES {
        let mut last = false;
        let raw = match list(EACH, page) {
            // Not every repository has them, and one that hides them says the same.
            (Err(Trouble::Refused(404, _)), _) if page == 1 => {
                last = true;
                Vec::new()
            }
            // One of them is too large. The others are not: each is asked for on its own.
            (Err(_), true) => {
                for one in (page - 1) * EACH + 1..=page * EACH {
                    match list(1, one) {
                        // A second one that takes forever is the network, not what is in it.
                        (Err(e), true) if e == Trouble::Offline && std::mem::replace(&mut slow, true) => return Err(e),
                        (Err(_), true) => left_out = true,
                        (r, _) => {
                            let (raw, wait) = r?;
                            until = until.max(wait);
                            last = raw.is_empty();
                            for r in raw {
                                if seen.insert(r.number) {
                                    f.documents.push(store.document(r)?);
                                }
                            }
                        }
                    }
                    if last {
                        break;
                    }
                }
                Vec::new()
            }
            (r, _) => {
                let (raw, wait) = r?;
                until = until.max(wait);
                last = raw.len() < EACH;
                raw
            }
        };
        for r in raw {
            // One published meanwhile moves the others to the next answer.
            if seen.insert(r.number) {
                f.documents.push(store.document(r)?);
            }
        }
        if last {
            break;
        }
        f.more = page == PAGES;
    }
    f.more |= left_out;
    // The ones for this commit first, then the newest.
    f.documents.sort_by_key(|d| (d.commit != p.head_sha, std::cmp::Reverse((d.at, d.number))));
    Ok((f, until))
}

struct Store<'a> {
    dir: &'a Path,
    /// Files that are there already.
    known: HashSet<String>,
    sizes: HashMap<String, [u32; 2]>,
    /// How many more bytes and pictures there is room for.
    left: usize,
    room: usize,
}

impl Store<'_> {
    fn document(&mut self, r: Raw) -> Result<Document, Trouble> {
        let body = r.body.unwrap_or_default();
        let top = body.trim_start().get(..9).unwrap_or_default().to_ascii_lowercase();
        let web = r.kind.as_deref() == Some("embedded_html") || top == "<!doctype" || top.starts_with("<html");
        let text = if web { String::new() } else { page::markdown(&body) };
        let Page { shots, elsewhere, mut odd, words, cut } = page::html(if web { &body } else { &text });
        let mut kept = Vec::new();
        let mut seen = HashSet::new();
        let mut over = String::new();
        for mut s in shots {
            if !over.is_empty() {
                s.over = format!("{} {}", std::mem::take(&mut over), s.over).trim_end().to_owned();
            }
            let Some(data) = s.data else {
                kept.push((s, None));
                continue;
            };
            match self.keep(data) {
                // A report can hold a picture twice: where it shows it, and in its data.
                Ok(Some(k)) => {
                    let again = !seen.insert(k.file.clone()) && s.code;
                    kept.push((s, Some(k).filter(|_| !again)));
                }
                // An icon is not one of the captures, unless the page names it like one.
                Ok(None) => {
                    if s.side().is_some() {
                        kept.push((s, None));
                    } else {
                        // What was over it is still over the next.
                        over = s.over;
                    }
                }
                Err(Bad::Picture) => {
                    odd += 1;
                    kept.push((s, None));
                }
                Err(Bad::Disk(e)) => return Err(Trouble::Other(format!("what was published could not be saved: {e}"))),
            }
        }
        let commit = r.commit_oid.filter(|c| c.len() >= 7 && c.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or_default();
        let name = clean(&r.name.unwrap_or_default(), 80);
        Ok(Document {
            number: r.number,
            name: if name.is_empty() { format!("Artifact {}", r.number) } else { name },
            by: r.creator.map_or("ghost".into(), |u| clean(&u.login, 60)),
            commit,
            at: r.updated_at.as_deref().and_then(seconds).unwrap_or(0),
            pictures: pair(kept, cut),
            words,
            elsewhere,
            odd,
        })
    }

    /// Checks a picture and writes it down. Nothing if it is only an icon.
    fn keep(&mut self, data: &str) -> Result<Option<Kept>, Bad> {
        // Three bytes for each four letters.
        if self.room == 0 || data.len() / 4 * 3 > FILE.min(self.left) {
            return Err(Bad::Picture);
        }
        let bytes = decode(data).ok_or(Bad::Picture)?;
        let limits = ImageLimits::default().with_max_source_side(SIDE).with_max_source_pixels(PIXELS);
        let (info, format) = probe_raster_with_format(&bytes, limits).map_err(|_| Bad::Picture)?;
        let kind = match format {
            RasterFormat::Png => "png",
            RasterFormat::Jpeg => "jpg",
            RasterFormat::Webp => "webp",
            _ => return Err(Bad::Picture),
        };
        let size = info.upright_size.unwrap_or(info.encoded_size);
        if size[0] < ICON && size[1] < ICON {
            return Ok(None);
        }
        let file = format!("{:016x}.{kind}", {
            let mut h = DefaultHasher::new();
            bytes.hash(&mut h);
            h.finish()
        });
        self.room -= 1;
        if !self.sizes.contains_key(&file) {
            self.left -= bytes.len().min(self.left);
            let to = self.dir.join(&file);
            if !self.known.contains(&file) || !to.is_file() {
                private(self.dir).and_then(|()| fs::write(to, &bytes)).map_err(|e| Bad::Disk(e.to_string()))?;
            }
            self.sizes.insert(file.clone(), size);
        }
        Ok(Some(Kept { file, size }))
    }
}

enum Bad {
    Picture,
    Disk(String),
}

/// Puts each "after" with its "before" when the page leaves no doubt about which ones go together.
/// Pictures that can't be shown are here too, without a file: they count to know what is next to
/// what, and are left out. `cut` is for when there were more than these.
fn pair(kept: Vec<(Shot, Option<Kept>)>, cut: bool) -> Vec<Picture> {
    struct One {
        side: Option<bool>,
        rests: Vec<String>,
        /// The other one, for an "after".
        with: Option<usize>,
        gone: bool,
    }
    let mut all: Vec<One> = kept
        .iter()
        .map(|(s, _)| {
            let side = s.side();
            let rests = s.names.iter().filter_map(|n| if let Say::Side(_, rest) = say(n) { Some(rest) } else { None }).filter(|_| side.is_some()).collect();
            One { side, rests, with: None, gone: false }
        })
        .collect();
    let mut from = 0;
    while from < kept.len() {
        let part = kept[from].0.part;
        let to = from + kept[from..].iter().take_while(|k| k.0.part == part).count();
        let free = |all: &[One], side: bool| -> Vec<usize> { (from..to).filter(|&i| all[i].side == Some(side) && all[i].with.is_none() && !all[i].gone).collect() };
        if cut && to == kept.len() {
            break;
        }
        // Whatever else is said of the two has to be the same, or it is about two things.
        let agree = |all: &[One], before: usize, after: usize| {
            let rests = |i: usize| all[i].rests.iter().filter(|r| !r.is_empty()).collect::<HashSet<_>>();
            let others = |i: usize| -> HashSet<String> { kept[i].0.names.iter().filter(|n| matches!(say(n), Say::Nothing)).map(|n| plain(n).to_lowercase()).collect() };
            // What is over the first can be about both. Over a later one, it starts something else.
            let (one, two) = (before.min(after), before.max(after));
            let over = kept[one + 1..=two].iter().all(|(s, _)| s.over.is_empty() || s.over == kept[one].0.over);
            let (x, y) = (others(before), others(after));
            over && rests(before) == rests(after) && (x.is_empty() || y.is_empty() || x == y)
        };
        let join = |all: &mut Vec<One>, before: usize, after: usize| {
            if kept[before].1.is_some() && kept[after].1.is_some() && agree(all, before, after) {
                all[after].with = Some(before);
                all[before].gone = true;
            }
        };
        // The same words on both sides, and on no other picture of this part.
        let mut pairs = Vec::new();
        for after in free(&all, true) {
            for rest in all[after].rests.iter().filter(|r| !r.is_empty()) {
                let same = |side: bool| -> Vec<usize> { (from..to).filter(|&i| all[i].side == Some(side) && all[i].rests.contains(rest)).collect() };
                if let ([b], [_]) = (same(false).as_slice(), same(true).as_slice()) {
                    pairs.push((*b, after));
                    break;
                }
            }
        }
        for (before, after) in pairs {
            if !all[before].gone {
                join(&mut all, before, after);
            }
        }
        // Only "Before" and "After", taking turns: each goes with the one next to it.
        let (old, new) = (free(&all, false), free(&all, true));
        let bare = |i: &usize| all[*i].rests.iter().all(String::is_empty);
        let turns = |a: &[usize], b: &[usize]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a + 1 == *b);
        // In a script nothing is next to anything: only the same name says that two go together.
        let sure = !kept[from].0.code && old.iter().chain(&new).all(bare);
        if sure && (turns(&old, &new) || turns(&new, &old)) {
            for (b, a) in old.into_iter().zip(new) {
                join(&mut all, b, a);
            }
        }
        from = to;
    }
    let mut out = Vec::new();
    for (i, (s, k)) in kept.iter().enumerate() {
        let Some(k) = k.as_ref().filter(|_| !all[i].gone) else { continue };
        let name = match all[i].with {
            // The side is said on the picture. What is left of the words says what it shows.
            Some(b) => s.names.iter().chain(&kept[b].0.names).filter_map(|n| rest_of(n)).max_by_key(|n| n.chars().count()).unwrap_or_default(),
            None => s.names.iter().find(|n| !matches!(say(n), Say::Side(_, r) if r.is_empty())).or(s.names.first()).cloned().unwrap_or_default(),
        };
        out.push(Picture { name, heading: s.heading.clone(), before: all[i].with.and_then(|b| kept[b].1.clone()), after: k.clone() });
    }
    out
}

/// A label without its side, in its own letters. Nothing if it says nothing else.
fn rest_of(name: &str) -> Option<String> {
    let Say::Side(_, rest) = say(name) else { return Some(plain(name).to_owned()) };
    if rest.is_empty() {
        return None;
    }
    // Lower case letters can take other bytes, so it is only looked for when they don't.
    let at = name.to_lowercase().find(&rest).filter(|_| name.is_ascii());
    let own = at.map_or(rest.as_str(), |i| &name[i..i + rest.len()]);
    let mut c = own.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// The bytes of a picture that came as text.
fn decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3 + 3);
    let (mut bits, mut n) = (0u32, 0);
    let mut done = false;
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                done = true;
                continue;
            }
            // Written like that inside scripts.
            b'\\' => continue,
            b if b.is_ascii_whitespace() => continue,
            _ => return None,
        };
        if done {
            return None;
        }
        (bits, n) = (bits << 6 | v as u32, n + 1);
        if n == 4 {
            out.extend([(bits >> 16) as u8, (bits >> 8) as u8, bits as u8]);
            (bits, n) = (0, 0);
        }
    }
    match n {
        0 => {}
        2 => out.push((bits >> 4) as u8),
        3 => out.extend([(bits >> 10) as u8, (bits >> 2) as u8]),
        _ => return None,
    }
    Some(out)
}

/// Deletes the pictures nothing shows any more.
fn sweep(dir: &Path, f: &Found) {
    let used: HashSet<&str> = f.files().map(|k| k.file.as_str()).chain(["index.json"]).collect();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_name().to_str().is_none_or(|n| !used.contains(n)) && e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// What is on disk about `p`, without asking anyone.
pub fn kept(root: &Path, p: &Pull) -> Option<Gallery> {
    let dir = folder(&p.file(&root.join("github")));
    Found::load(&dir, p).map(|f| Gallery::new(f, &dir))
}

/// What is wanted of a pull request.
pub enum Want {
    /// What is kept, for its row in the list.
    Kept(Pull),
    /// It is open: what is kept, and what is new.
    Open(Pull),
    /// The person asked to try again, however recently it failed.
    Again,
}

/// The window's side of [`watch`].
pub struct Line {
    pub want: Sender<Want>,
    pub told: Receiver<Told>,
}

/// Reads what is published on the pull requests asked for, one at a time, on a thread of its own: a
/// page can take a while, and the code and the checks don't wait for it.
pub fn watch(root: &Path, gh: impl Fn() -> Option<Gh> + Send + 'static, wake: Waker) -> Line {
    let dir = root.join("github");
    let (want, wanted) = std::sync::mpsc::channel();
    let (tx, told) = std::sync::mpsc::channel();
    thread::spawn(move || {
        look(&dir, gh, &wanted, move |t| {
            let sent = tx.send(t).is_ok();
            wake();
            sent
        })
    });
    Line { want, told }
}

fn look(dir: &Path, gh: impl Fn() -> Option<Gh>, wanted: &Receiver<Want>, tell: impl Fn(Told) -> bool) {
    /// Going down the list with `j` asks only for the one it stops at.
    const REST: Duration = Duration::from_millis(250);
    const NEVER: Duration = Duration::from_secs(86_400);
    let mut open: Option<(Pull, Found)> = None;
    // What could not be read, as it was then, and when. The list is read far more often than this.
    let mut failed: HashMap<(String, u32), (String, u64, u64, Trouble)> = HashMap::new();
    let (mut wait, mut paused) = (NEVER, 0);
    loop {
        match wanted.recv_timeout(wait) {
            Ok(Want::Kept(p)) => {
                let at = folder(&p.file(dir));
                if let Some(f) = Found::load(&at, &p)
                    && !tell(Told { pull: Box::new(p), found: Some(Gallery::new(f, &at)), trouble: None })
                {
                    return;
                }
                continue;
            }
            Ok(Want::Open(p)) => {
                let at = folder(&p.file(dir));
                let lately = failed.get(&(p.repo.clone(), p.number)).filter(|(head, updated, at, _)| (head, *updated) == (&p.head_sha, p.updated) && now().abs_diff(*at) <= AGAIN).map(|f| f.3.clone());
                let was = match open.take() {
                    Some((was, f)) if was.same(&p) => f,
                    _ => {
                        let f = Found::load(&at, &p);
                        if let Some(f) = &f {
                            sweep(&at, f);
                            if !tell(Told { pull: Box::new(p.clone()), found: Some(Gallery::new(f.clone(), &at)), trouble: lately.clone() }) {
                                return;
                            }
                        }
                        f.unwrap_or_default()
                    }
                };
                wait = if was.old(&p) && lately.is_none() { REST } else { NEVER };
                open = Some((p, was));
                continue;
            }
            Ok(Want::Again) => {
                failed.clear();
                if open.as_ref().is_some_and(|(p, was)| was.old(p)) {
                    wait = REST;
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => wait = NEVER,
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some((p, was)) = &mut open else { continue };
        let at = folder(&p.file(dir));
        let start = Instant::now();
        let got = match gh() {
            _ if paused > now() => Err(Trouble::Limited(paused)),
            None => Err(Trouble::Missing),
            Some(gh) => fetch(&gh, p, &at, was),
        };
        // Without network it fails at once and asks for nothing, so that is always tried again.
        let name = (p.repo.clone(), p.number);
        match &got {
            Err(Trouble::Limited(_) | Trouble::Missing | Trouble::SignedOut) => {}
            Err(e) if *e != Trouble::Offline || too_much(e, start.elapsed()) => {
                failed.insert(name, (p.head_sha.clone(), p.updated, now(), e.clone()));
            }
            _ => {
                failed.remove(&name);
            }
        }
        let pull = Box::new(p.clone());
        let told = match got {
            Ok((f, until)) => {
                paused = until.unwrap_or(0);
                // The first answer always counts: it says that there is nothing, too.
                let new = was.format == 0 || (&f.documents, f.more) != (&was.documents, was.more);
                if private(&at).is_ok() {
                    let _ = keep(&at, "index.json", &f);
                }
                let shown = new.then(|| Gallery::new(f.clone(), &at));
                *was = f;
                Told { pull, found: shown, trouble: None }
            }
            Err(e) => {
                paused = if let Trouble::Limited(u) = e { u } else { 0 };
                Told { pull, found: None, trouble: Some(e) }
            }
        };
        if !tell(told) {
            return;
        }
    }
}

#[cfg(test)]
pub mod tests;
