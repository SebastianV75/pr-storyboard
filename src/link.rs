//! Getting to the service on this computer: starting it if nobody did, replacing one from before an
//! update, and `twoup connect`, which is what a window far away runs here through SSH.

use crate::github;
use crate::service::{place, socket};
use crate::wire::{self, Hello};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::{env, process, thread};

/// How long a service may take to start.
const START: Duration = Duration::from_secs(10);
/// How long one from before an update may take to finish what it is sending. When GitHub doesn't
/// answer a decision can take some seven minutes, and there may be more than one.
const FINISH: Duration = Duration::from_secs(900);
/// Between two tries.
const AGAIN: Duration = Duration::from_millis(10);
/// Between two starts of the service, while the last one doesn't answer.
const RESTART: Duration = Duration::from_millis(500);

/// A connection to the service of this inbox, with nothing said yet. Starts it if it isn't there, and
/// asks one of an older version to leave first.
pub fn reach(root: &Path) -> io::Result<UnixStream> {
    let root = std::path::absolute(root)?;
    let at = socket(&root);
    // A path that doesn't fit in an address never will.
    std::os::unix::net::SocketAddr::from_pathname(&at)?;
    // Fails if the folder is somebody else's: who answers there would be too.
    github::private(&place(&root))?;
    let (mut until, mut started) = (Instant::now() + START, None::<Instant>);
    loop {
        match greet(&at, "probe") {
            Ok(there) if wire::newer(env!("CARGO_PKG_VERSION"), &there.version) => {
                if started.replace(Instant::now()).is_none() {
                    until = Instant::now() + FINISH;
                }
                // It ends once it can. Asking again does no harm.
                let _ = greet(&at, "retire");
                thread::sleep(AGAIN * 5);
            }
            // Whether they understand each other is for the window to say.
            Ok(_) => match UnixStream::connect(&at) {
                Ok(s) => return Ok(s),
                Err(_) => thread::sleep(AGAIN),
            },
            Err(_) => {
                if started.is_none_or(|t| t.elapsed() > RESTART) {
                    start(&root)?;
                    started = Some(Instant::now());
                }
                thread::sleep(AGAIN);
            }
        }
        if Instant::now() > until {
            return Err(io::Error::new(ErrorKind::TimedOut, "the service doesn't answer"));
        }
    }
}

fn greet(at: &Path, word: &str) -> io::Result<Hello> {
    let mut s = UnixStream::connect(at)?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.write_all(Hello::new(&[word]).line().as_bytes())?;
    Hello::read(&mut s)
}

/// Starts the service on its own, so it outlives this window or this SSH session.
fn start(root: &Path) -> io::Result<()> {
    let mut c = Command::new(program()?);
    c.arg("serve").env("TWOUP_DIR", root).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    #[cfg(target_os = "linux")]
    if env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none()
        && let Some(dir) = session(root)
    {
        // A session opened by SSH may come without these, and `gh` keeps its login where they lead.
        c.env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/bus", dir.display())).env("XDG_RUNTIME_DIR", dir);
    }
    let mut child = c.spawn()?;
    // Whoever starts it has to take note of its end, or it would stay in the list of processes.
    thread::spawn(move || child.wait());
    Ok(())
}

/// Where this program is. After an update Linux says that it was deleted; the new one is in its place.
fn program() -> io::Result<PathBuf> {
    let exe = env::current_exe()?;
    Ok(match exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        Some(s) if !exe.exists() => s.into(),
        _ => exe,
    })
}

/// The folder of the person's desktop session, if there is one and it is theirs.
#[cfg(target_os = "linux")]
fn session(root: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let me = std::fs::metadata(place(root)).ok()?.uid();
    let dir = PathBuf::from(format!("/run/user/{me}"));
    std::fs::metadata(dir.join("bus")).is_ok_and(|m| m.uid() == me).then_some(dir)
}

/// `twoup connect`: passes everything between its input and output and the service. Ends when one of
/// the two does.
pub fn connect(root: &Path) -> Result<(), String> {
    let service = reach(root).map_err(|e| format!("can't start the service: {e}"))?;
    let up = service.try_clone().map_err(|e| e.to_string())?;
    thread::spawn(move || {
        let _ = pass(io::stdin().lock(), &up);
        // The window is gone, and the service doesn't need to be told in any other way.
        process::exit(0);
    });
    let _ = pass(&service, io::stdout().lock());
    Ok(())
}

fn pass(mut from: impl Read, mut to: impl Write) -> io::Result<()> {
    let mut buf = vec![0; wire::PIECE];
    loop {
        match from.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                to.write_all(&buf[..n])?;
                to.flush()?;
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}
