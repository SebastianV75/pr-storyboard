//! What was decided and what came of it, written down before anything is done. A decision that comes
//! twice is found here, and so is one nobody was told about.

use crate::inbox::{keep_firmly, now};
use crate::wire::{Fate, Told};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::PathBuf;

/// How many are remembered, and for how long after they ended.
const MOST: usize = 200;
const LONG: u64 = 7 * 86_400;

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    /// The window it came from.
    window: String,
    /// Seconds since 1970.
    at: u64,
    /// The person knows.
    heard: bool,
    told: Told,
}

pub struct Journal {
    /// Where it is kept. Without it, it is forgotten when the service ends.
    dir: Option<PathBuf>,
    all: Vec<Entry>,
    /// Part of it could not be read once, so what isn't in it may still have been sent.
    torn: bool,
}

const FILE: &str = "orders.json";
/// Where one that can't be read is put.
const TORN: &str = "orders.unreadable.json";

impl Journal {
    /// What was being sent when the last service ended may have arrived or not.
    pub fn open(dir: Option<PathBuf>) -> Journal {
        let mut torn = false;
        let mut all: Vec<Entry> = Vec::new();
        if let Some(d) = &dir {
            match fs::read(d.join(FILE)).map(|v| serde_json::from_slice(&v)) {
                Ok(Ok(v)) => all = v,
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                _ => (torn, _) = (true, fs::rename(d.join(FILE), d.join(TORN))),
            }
            torn |= d.join(TORN).exists();
        }
        for e in all.iter_mut().filter(|e| matches!(e.told.fate, Fate::Sending)) {
            e.told.fate = Fate::Lost;
        }
        Journal { dir, all, torn }
    }

    /// What is known of one.
    pub fn of(&self, id: &str) -> Option<&Told> {
        self.all.iter().find(|e| e.told.id == id).map(|e| &e.told)
    }

    /// What to say about one that isn't in it.
    pub fn unknown(&self) -> Fate {
        if self.torn { Fate::Lost } else { Fate::Never(String::new()) }
    }

    /// Writes down new ones, before anything is done about them. If that fails nothing may be sent, now or
    /// later: one that was going to be is remembered as never sent.
    pub fn add(&mut self, window: &str, new: Vec<Told>) -> io::Result<()> {
        let (old, count) = (now().saturating_sub(LONG), new.len());
        // What nobody was told stays, however long it takes them to come back.
        let owed = |e: &Entry| match e.told.fate {
            Fate::Sending => true,
            Fate::Sent(_) | Fate::Lost => !e.heard,
            Fate::Never(_) | Fate::Kept(_) => false,
        };
        self.all.retain(|e| e.at >= old || owed(e));
        while self.all.len() + count > MOST
            && let Some(i) = self.all.iter().position(|e| !owed(e))
        {
            self.all.remove(i);
        }
        self.all.extend(new.into_iter().map(|told| Entry { window: window.into(), at: now(), heard: false, told }));
        let kept = self.write();
        if let Err(e) = &kept {
            let from = self.all.len() - count;
            for new in self.all[from..].iter_mut().filter(|e| matches!(e.told.fate, Fate::Sending)) {
                new.told.fate = Fate::Never(format!("It could not be written down first: {e}"));
            }
        }
        kept
    }

    /// Writes down what came of one. What is in memory counts even if the disk is full by now: the
    /// next service would then say that it doesn't know.
    pub fn end(&mut self, id: &str, fate: Fate) -> Option<(Told, String)> {
        let e = self.all.iter_mut().find(|e| e.told.id == id)?;
        (e.told.fate, e.at) = (fate, now());
        let out = (e.told.clone(), e.window.clone());
        let _ = self.write();
        Some(out)
    }

    pub fn heard(&mut self, ids: &[String]) {
        let mut any = false;
        for e in self.all.iter_mut().filter(|e| !e.heard && ids.contains(&e.told.id)) {
            (e.heard, any) = (true, true);
        }
        if any {
            let _ = self.write();
        }
    }

    /// What was sent to GitHub, or tried to, and nobody knows: the window it came from isn't there.
    pub fn unheard(&self, here: impl Fn(&str) -> bool) -> Vec<Told> {
        let ended = |f: &Fate| matches!(f, Fate::Sent(_) | Fate::Lost);
        self.all.iter().filter(|e| !e.heard && ended(&e.told.fate) && !here(&e.window)).map(|e| e.told.clone()).collect()
    }

    fn write(&self) -> io::Result<()> {
        let Some(dir) = &self.dir else { return Ok(()) };
        keep_firmly(dir, FILE, &self.all)
    }
}
