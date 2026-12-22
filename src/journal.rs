//! What was decided and what came of it, written down before anything is done. A decision that comes
//! twice is found here, and so is one nobody was told about.

use crate::inbox::{keep, now, read};
use crate::wire::{Fate, Told};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io;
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
}

const FILE: &str = "orders.json";

impl Journal {
    /// What was being sent when the last service ended may have arrived or not.
    pub fn open(dir: Option<PathBuf>) -> Journal {
        let mut all: Vec<Entry> = dir.as_ref().and_then(|d| read(&d.join(FILE))).unwrap_or_default();
        for e in all.iter_mut().filter(|e| matches!(e.told.fate, Fate::Sending)) {
            e.told.fate = Fate::Lost;
        }
        Journal { dir, all }
    }

    /// What is known of one.
    pub fn of(&self, id: &str) -> Option<&Told> {
        self.all.iter().find(|e| e.told.id == id).map(|e| &e.told)
    }

    /// Writes down a new one, before anything is done about it. If that fails, nothing may be.
    pub fn add(&mut self, window: &str, told: Told) -> io::Result<()> {
        let old = now().saturating_sub(LONG);
        self.all.retain(|e| e.at >= old || matches!(e.told.fate, Fate::Sending));
        while self.all.len() >= MOST
            && let Some(i) = self.all.iter().position(|e| !matches!(e.told.fate, Fate::Sending))
        {
            self.all.remove(i);
        }
        self.all.push(Entry { window: window.into(), at: now(), heard: false, told });
        let kept = self.write();
        if kept.is_err() {
            self.all.pop();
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
        keep(dir, FILE, &self.all)?;
        // It has to be there after a power cut too.
        File::open(dir.join(FILE))?.sync_all()?;
        File::open(dir)?.sync_all()
    }
}
