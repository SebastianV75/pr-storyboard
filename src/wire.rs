//! What a window and the service say to each other: a line of text each, and then frames. The reasons
//! are in `docs/SERVICE.md`. What the other side says is never trusted to be short or well formed.

use crate::flow::Seen;
use crate::github::{Kept, Look, Pull, Trouble};
use crate::inbox::{Decision, Story};
use crate::outbox::{Act, Done, Job};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{self, ErrorKind, Read};
use std::time::Duration;

/// Both sides must have the same one. It goes up with any change that an older side can't ignore.
pub const PROTOCOL: u32 = 1;
/// The longest frame a window can send, and the service.
pub const UP: usize = 1 << 20;
pub const DOWN: usize = 32 << 20;
/// Captures travel in pieces, so what is urgent goes in between.
pub const PIECE: usize = 64 << 10;
/// The largest capture.
pub const CAPTURE: u64 = 64 << 20;
/// The silence after which a window far away isn't there anymore. It says so every three seconds.
pub const SILENCE: Duration = Duration::from_secs(12);
/// The longest first line, and how much a shell may print before it.
const LINE: usize = 256;
const NOISE: usize = 64 << 10;

/// The first line. Its first three words stay the same forever, so any two versions can tell who is older.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hello {
    pub protocol: u32,
    pub version: String,
    pub rest: Vec<String>,
}

impl Hello {
    pub fn new(rest: &[&str]) -> Hello {
        Hello { protocol: PROTOCOL, version: env!("CARGO_PKG_VERSION").into(), rest: rest.iter().map(|s| (*s).into()).collect() }
    }

    pub fn line(&self) -> String {
        let mut s = format!("twoup {} {}", self.protocol, self.version);
        for w in &self.rest {
            s.push(' ');
            s += w;
        }
        s + "\n"
    }

    fn parse(line: &str) -> Option<Hello> {
        let mut words = line.trim_end().split(' ');
        if words.next()? != "twoup" {
            return None;
        }
        let protocol = words.next()?.parse().ok()?;
        let version = words.next().filter(|v| (1..=32).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b)))?;
        Some(Hello { protocol, version: version.into(), rest: words.map(str::to_owned).collect() })
    }

    /// Reads up to the first line that is one, and nothing after it.
    pub fn read(from: &mut impl Read) -> io::Result<Hello> {
        let (mut line, mut seen, mut byte) = (Vec::new(), 0, [0]);
        loop {
            from.read_exact(&mut byte)?;
            seen += 1;
            if byte[0] == b'\n' {
                if let Some(h) = std::str::from_utf8(&line).ok().filter(|l| l.len() <= LINE).and_then(Hello::parse) {
                    return Ok(h);
                }
                line.clear();
            } else if line.len() <= LINE {
                // One that is longer isn't it, whatever comes next.
                line.push(byte[0]);
            }
            if seen > NOISE {
                return Err(bad("it isn't Twoup"));
            }
        }
    }
}

/// Whether version `a` is a later one than `b`. One that can't be read is not.
pub fn newer(a: &str, b: &str) -> bool {
    let read = |s: &str| -> Option<[u32; 3]> {
        let v: Vec<u32> = s.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        v.try_into().ok()
    };
    read(a).zip(read(b)).is_some_and(|(a, b)| a > b)
}

/// What a window says.
#[derive(Debug, Serialize, Deserialize)]
pub enum Up {
    Look(Look),
    Want(Box<Pull>),
    Shot(Name),
    Mark { key: String, seen: Seen },
    Do { id: String, order: Order },
    /// What came of these. One the service never saw won't be taken afterwards.
    Ask(Vec<String>),
    /// The person was told what came of these.
    Heard(Vec<String>),
    Ping,
}

/// Something a person decided.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Order {
    /// For the agent, in the folder of a pull request. Nothing takes the last one back.
    /// Counts only for the `revision` that was looked at.
    Answer { repo: String, pr: u32, revision: u32, decision: Option<Decision> },
    /// For GitHub. Its ten seconds are over.
    Send(Box<Job>),
}

/// A capture, by the story it belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Name {
    pub repo: String,
    pub pr: u32,
    pub file: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hub {
    /// Turned off with `TWOUP_GH`.
    Off,
    /// `gh` isn't there.
    Missing,
    On,
}

/// What the service says.
#[derive(Serialize, Deserialize)]
pub enum Down {
    /// The first thing after connecting.
    Start { github: Hub },
    Inbox(Inbox),
    /// By their keys: all of them after connecting, and then the ones that change.
    Seen(HashMap<String, Seen>),
    List(crate::github::Inbox),
    Trouble(Trouble),
    Open { pull: Box<Pull>, kept: Option<Box<Kept>>, trouble: Option<Trouble> },
    Fate(Told),
    /// Its pieces come after this, until there are `size` bytes. A [`Down::NoShot`] can end them early.
    Shot { name: Name, size: u64 },
    NoShot { name: Name, why: String },
    Pong,
}

/// Everything in the shared folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Inbox {
    /// Oldest first, each with its last answer.
    pub stories: Vec<(Story, Option<Decision>)>,
    /// Answers about pull requests nobody sent evidence for, with their numbers.
    pub asked: Vec<(u32, Decision)>,
}

/// What came of an [`Order`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Told {
    pub id: String,
    pub repo: String,
    pub number: u32,
    /// What it was, for GitHub. Nothing for an answer that stayed here.
    pub act: Option<Act>,
    pub fate: Fate,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Fate {
    Sending,
    /// Nothing was done, and nothing will be. Says why, if there is a reason worth telling.
    Never(String),
    /// The service ended while sending it, so it may have arrived.
    Lost,
    Sent(Box<Done>),
    /// An answer for the agent was written, or it couldn't be.
    Kept(Result<(), String>),
}

pub enum Frame<T> {
    Said(T),
    #[cfg_attr(not(test), expect(dead_code, reason = "only a window reads captures, and none does yet"))]
    Piece(Vec<u8>),
    /// Something a newer side says that this one doesn't know.
    Unknown(Vec<u8>),
}

const JSON: u8 = b'j';
const BYTES: u8 = b'b';

fn frame(kind: u8, v: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(v.len() + 5);
    f.extend((v.len() as u32).to_be_bytes());
    f.push(kind);
    f.extend(v);
    f
}

/// A message, ready to be written. Fails if it is longer than the other side would take.
pub fn pack<T: Serialize>(v: &T, most: usize) -> io::Result<Vec<u8>> {
    let v = serde_json::to_vec(v)?;
    if v.len() > most { Err(bad("it is too long")) } else { Ok(frame(JSON, &v)) }
}

pub fn piece(v: &[u8]) -> Vec<u8> {
    frame(BYTES, v)
}

/// The next frame, which has to fit in `most` bytes.
pub fn read<T: DeserializeOwned>(from: &mut impl Read, most: usize) -> io::Result<Frame<T>> {
    let mut head = [0; 5];
    from.read_exact(&mut head)?;
    let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    let most = if head[4] == BYTES { PIECE } else { most };
    if len > most {
        return Err(bad("it is too long"));
    }
    // Grows with what arrives: a length alone takes no memory.
    let mut v = Vec::new();
    if from.by_ref().take(len as u64).read_to_end(&mut v)? < len {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    match head[4] {
        BYTES => Ok(Frame::Piece(v)),
        JSON => Ok(serde_json::from_slice(&v).map_or_else(|_| Frame::Unknown(v), Frame::Said)),
        _ => Ok(Frame::Unknown(v)),
    }
}

fn bad(why: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, why)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello(s: &str) -> Option<Hello> {
        Hello::read(&mut s.as_bytes()).ok()
    }

    #[test]
    fn the_first_line_is_found_after_what_a_shell_prints() {
        let h = Hello::new(&["window", "a1", "beat"]);
        assert_eq!(hello(&h.line()), Some(h.clone()));
        assert_eq!(hello(&format!("Welcome to pc!\r\n\ntwoup is great\n{}", h.line())), Some(h));
        // A later one is read as well, whatever it adds.
        let later = hello("twoup 7 2.0.0 new words\n").unwrap();
        assert_eq!((later.protocol, later.version.as_str()), (7, "2.0.0"));
    }

    #[test]
    fn a_first_line_that_never_comes_is_an_error() {
        for s in ["", "bash: twoup: command not found\n", "twoup x 1\n", "twoup 1 \x1b[31m\n", "twoup 1 0.1.0"] {
            assert_eq!(hello(s), None, "{s:?}");
        }
        assert_eq!(hello(&"x".repeat(NOISE * 2)), None);
        assert_eq!(hello(&"x\n".repeat(NOISE * 2)), None);
        assert_eq!(hello(&format!("twoup 1 0.1.0 {}\n", "x".repeat(LINE))), None);
    }

    #[test]
    fn reading_stops_right_after_the_first_line() {
        let all = [Hello::new(&[]).line().into_bytes(), pack(&Up::Ping, UP).unwrap()].concat();
        let mut from = all.as_slice();
        Hello::read(&mut from).unwrap();
        assert!(matches!(read(&mut from, UP), Ok(Frame::Said(Up::Ping))));
        assert!(from.is_empty());
    }

    #[test]
    fn a_frame_that_is_too_long_or_cut_short_is_an_error() {
        let get = |v: &[u8]| read::<Up>(&mut &*v, UP).map(|f| matches!(f, Frame::Unknown(_))).map_err(|e| e.kind());
        assert_eq!(get(&[0xff, 0xff, 0xff, 0xff, JSON]), Err(ErrorKind::InvalidData));
        assert_eq!(get(&frame(BYTES, &vec![0; PIECE + 1])), Err(ErrorKind::InvalidData));
        assert_eq!(get(&frame(JSON, b"\"Ping\"")[..8]), Err(ErrorKind::UnexpectedEof));
        assert!(pack(&"x".repeat(UP), UP).is_err());
        // What is whole and not known is left out, and the next one is still read.
        assert_eq!(get(&frame(JSON, b"{\"Later\":1}")), Ok(true));
        assert_eq!(get(&frame(JSON, b"\xff")), Ok(true));
        assert_eq!(get(&frame(b'?', b"x")), Ok(true));
    }

    #[test]
    fn only_a_later_version_is_newer() {
        assert!(newer("0.2.0", "0.1.9") && newer("0.10.0", "0.9.0") && newer("1.0.0", "0.9.9"));
        for (a, b) in [("0.1.0", "0.1.0"), ("0.1.0", "0.2.0"), ("x", "0.1.0"), ("0.2", "0.1.0"), ("0.2.0-rc", "0.1.0")] {
            assert!(!newer(a, b), "{a} {b}");
        }
    }
}
