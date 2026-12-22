//! Newer versions of the app: finding one on GitHub, downloading it, checking it and putting it in
//! place of this copy. Nothing here draws or decides; `update_view` does.
//!
//! A download is only used if it is as long as GitHub says and has the SHA-256 published next to it.
//! Both come from the same place as the download, so they catch a damaged file, not a release made
//! by somebody who took over the repository. Everything happens in a folder next to the app, and the
//! last step is a single rename: the app is always the whole old one or the whole new one.

use rune_sha::Sha256;
use serde::Deserialize;
use std::fmt;
use std::fs::{self, DirBuilder, File, TryLockError};
use std::io::{self, ErrorKind, Read};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};
use std::{env, thread};

const REPO: &str = "SebastianV75/twoup";
/// The most a download, and what GitHub says about it, may take.
const MOST: u64 = 300 << 20;
const MOST_SAID: u64 = 2 << 20;
/// The most the program in a download may take once it is out.
#[cfg(not(target_os = "macos"))]
const MOST_OUT: u64 = 1 << 30;
/// Between two looks at a program that is running.
const BEAT: Duration = Duration::from_millis(50);
/// How long a new version may take to say which one it is. macOS checks it first.
const START: Duration = Duration::from_secs(30);
/// How long an image or a signature may take.
const TOOL: Duration = Duration::from_secs(180);
/// The folder everything is prepared in, next to the app.
const STAGE: &str = ".twoup-update";

/// `scripts/package.sh` sets it. A copy somebody built has no download to be replaced with.
const PACKAGED: bool = option_env!("TWOUP_RELEASE").is_some();

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    /// Only `x.y.z`, which is what `release.yml` publishes.
    pub fn read(s: &str) -> Option<Version> {
        let mut parts = s.split('.').map(|p| p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse().ok())?);
        let v = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Version(v))
    }

    /// The one that is running.
    pub fn this() -> Version {
        Version::read(env!("CARGO_PKG_VERSION")).unwrap_or(Version([0; 3]))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

/// Why there is no update, in words for whoever is waiting for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    Offline,
    /// GitHub takes 60 questions an hour from each address.
    Limited,
    /// The program that downloads isn't installed.
    NoCurl,
    /// It isn't what was published.
    Damaged,
    Stuck(Stuck),
    Cancelled,
    Other(String),
}

impl Trouble {
    pub fn say(&self) -> String {
        match self {
            Trouble::Offline => "GitHub can't be reached. Check your connection.".into(),
            Trouble::Limited => "GitHub is getting too many requests from your network. Try again in an hour.".into(),
            Trouble::NoCurl => "Twoup downloads with curl, and it isn't installed.".into(),
            Trouble::Damaged => "The download arrived damaged, so it was thrown away.".into(),
            Trouble::Stuck(s) => s.say(),
            Trouble::Cancelled => "The download was cancelled.".into(),
            Trouble::Other(why) => why.clone(),
        }
    }
}

/// Why this copy can't be replaced, whatever the new version is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stuck {
    Source,
    /// The folder it is in belongs to somebody else.
    Folder(PathBuf),
    /// macOS runs it from the disk image, or from the copy it makes of an app that was never moved.
    Image,
    /// The release has nothing for this system.
    NoFile,
}

impl Stuck {
    pub fn say(&self) -> String {
        match self {
            Stuck::Source => "You built this copy from source, so it can't replace itself. Update the code and build it again, or install the download.".into(),
            Stuck::Folder(dir) => format!("Twoup can't change {}, so it can't replace itself. Download the new version and install it the way you installed this one.", dir.display()),
            Stuck::Image => "Twoup is running from its disk image. Drag it to Applications, open it from there and look again.".into(),
            Stuck::NoFile => "This version has no download for your system.".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// As they were written, in Markdown.
    pub notes: String,
    /// The download for this system, if there is one.
    file: Option<Asset>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    /// `sha256:…`, worked out by GitHub when the file was uploaded.
    digest: Option<String>,
}

#[derive(Deserialize)]
struct Told {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

impl Release {
    /// Its page, for whoever installs it by hand. Never an address that came in an answer.
    pub fn page(&self) -> String {
        format!("https://github.com/{REPO}/releases/tag/v{}", self.version)
    }

    /// For pictures.
    pub fn sample() -> Release {
        let notes = "**Review**\n\n- Update Twoup from inside the app.\n- Captures open faster on large screens.\n\n**Fixes**\n\n- The list keeps its place when a pull request arrives.";
        Release { version: Version([0, 2, 0]), notes: notes.into(), file: None }
    }

    fn told(body: &[u8]) -> Option<Release> {
        let t: Told = serde_json::from_slice(body).ok()?;
        let version = Version::read(t.tag_name.strip_prefix('v')?)?;
        let name = file_name(version);
        Some(Release { version, notes: t.body.unwrap_or_default(), file: t.assets.into_iter().find(|a| a.name == name) })
    }
}

/// What `scripts/package.sh` calls the download for this system.
fn file_name(v: Version) -> String {
    if cfg!(target_os = "macos") { format!("twoup-{v}-macos-universal.dmg") } else { format!("twoup-{v}-{}-{}.tar.gz", env::consts::OS, env::consts::ARCH) }
}

/// How far an update is. Whoever is told can stop it by answering with an error.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// From 0 to 1.
    Download(f32),
    Check,
    Replace,
}

type Go<'a> = &'a dyn Fn(Step) -> Result<(), Trouble>;

/// Where releases are published.
#[derive(Clone, Debug)]
pub struct Source {
    latest: String,
    files: String,
}

impl Source {
    pub fn github() -> Source {
        // Only debug builds can be pointed somewhere else, and only when they are compiled.
        match option_env!("TWOUP_UPDATE_URL").filter(|_| cfg!(debug_assertions)) {
            Some(base) => Source::at(base),
            None => Source { latest: format!("https://api.github.com/repos/{REPO}/releases/latest"), files: format!("https://github.com/{REPO}/releases/download") },
        }
    }

    pub fn at(base: &str) -> Source {
        Source { latest: format!("{base}/latest"), files: format!("{base}/download") }
    }

    /// The last version published, or nothing if none ever was.
    pub fn latest(&self) -> Result<Option<Release>, Trouble> {
        let (status, body) = self.get(&self.latest, None, MOST_SAID, &|_| Ok(()))?;
        match status {
            200 => Release::told(&body).map(Some).ok_or_else(|| Trouble::Other("GitHub's answer could not be read.".into())),
            404 => Ok(None),
            s => Err(refused(s)),
        }
    }

    /// Downloads with curl, which every macOS and most Linux systems have: it brings the system's
    /// certificates and proxy settings, and nothing to keep up to date here.
    fn get(&self, url: &str, to: Option<&Path>, most: u64, beat: &dyn Fn(u64) -> Result<(), Trouble>) -> Result<(u16, Vec<u8>), Trouble> {
        let only = if self.latest.starts_with("https://") { "=https" } else { "=http" };
        let mut c = Command::new("curl");
        // First, or curl would read the person's own settings for it.
        c.arg("-q").args(["--silent", "--location", "--max-redirs", "5", "--proto", only, "--proto-redir", only]);
        c.args(["--connect-timeout", "15", "--speed-limit", "1", "--speed-time", "30", "--max-filesize", &most.to_string()]);
        c.args(["--user-agent", "twoup", "--header", "X-GitHub-Api-Version: 2026-03-10", "--write-out", "\n%{http_code}"]);
        match to {
            Some(to) => c.arg("--output").arg(to),
            // A few lines of text. Without this, somebody would wait for as long as they trickle in.
            None => c.args(["--max-time", "30"]),
        };
        c.args(["--url", url]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = c.spawn().map_err(|e| if e.kind() == ErrorKind::NotFound { Trouble::NoCurl } else { Trouble::Other(format!("curl did not start: {e}")) })?;
        let out = drain(&mut child);
        let done = wait(&mut child, None, || {
            let there = to.and_then(|p| fs::metadata(p).ok()).map_or(0, |m| m.len());
            // Older versions of curl don't stop by themselves if they weren't told the size.
            if there > most { Err(Trouble::Damaged) } else { beat(there) }
        })?;
        let mut said = out.join().unwrap_or_default();
        match done.code() {
            Some(0) => {}
            Some(5 | 6 | 7 | 18 | 28 | 52 | 55 | 56 | 92) => return Err(Trouble::Offline),
            Some(23) => return Err(Trouble::Other("There is no room on the disk for the download.".into())),
            Some(35 | 60 | 77) => return Err(Trouble::Other("There is no safe connection to GitHub. Something on your network may be in between.".into())),
            Some(63) => return Err(Trouble::Damaged),
            code => return Err(Trouble::Other(format!("The download failed (curl {}).", code.unwrap_or(-1)))),
        }
        let end = said.iter().rposition(|&b| b == b'\n').unwrap_or(0);
        let status = std::str::from_utf8(&said[end..]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        said.truncate(end);
        Ok((status, said))
    }

    /// Puts `new` in the place of this copy. Until the last step nothing of it is touched, and that
    /// one either happens whole or not at all. Returns the version that is there at the end.
    pub fn install(&self, new: &Release, place: &Place, now: Version, go: Go) -> Result<Version, Trouble> {
        if new.version <= now {
            return Err(Trouble::Other(format!("Twoup {} isn't newer than this one.", new.version)));
        }
        let app = place.app.as_ref().map_err(|s| Trouble::Stuck(s.clone()))?;
        let file = new.file.as_ref().ok_or(Trouble::Stuck(Stuck::NoFile))?;
        if file.size == 0 || file.size > MOST {
            return Err(Trouble::Damaged);
        }
        let stage = Stage::open(app)?;
        let url = format!("{}/v{}/{}", self.files, new.version, file.name);
        let (status, sum) = self.get(&format!("{url}.sha256"), None, 1024, &|_| go(Step::Download(0.0)))?;
        if status != 200 {
            return Err(if status == 404 { Trouble::Other("This release has no checksum to check the download with, so it wasn't installed.".into()) } else { refused(status) });
        }
        let sum = checksum(&sum, &file.name).ok_or(Trouble::Damaged)?;
        let pack = stage.dir.join(&file.name);
        let (status, _) = self.get(&url, Some(&pack), file.size, &|n| go(Step::Download(n as f32 / file.size as f32)))?;
        if status != 200 {
            return Err(refused(status));
        }
        go(Step::Check)?;
        let digest = file.digest.as_ref().is_none_or(|d| d.strip_prefix("sha256:").is_none_or(|d| d.eq_ignore_ascii_case(&sum)));
        if !digest || hash(&pack).map_err(broke)? != (file.size, sum) {
            return Err(Trouble::Damaged);
        }
        let fresh = unpack(&pack, new.version, &stage.dir)?;
        if version_of(&program(&fresh)) != Some(new.version) {
            return Err(Trouble::Other("The new version doesn't start on this system, so yours was kept.".into()));
        }
        go(Step::Replace)?;
        // Another window, or the installer, may have been faster. Never go back from what it left.
        if let Some(there) = version_of(&program(app)).filter(|there| *there >= new.version) {
            return Ok(there);
        }
        replace(&fresh, app).map(|()| new.version).map_err(|e| Trouble::Other(format!("The new version could not be put in place: {e}.")))
    }
}

fn refused(status: u16) -> Trouble {
    match status {
        403 | 429 => Trouble::Limited,
        500.. => Trouble::Other(format!("GitHub is having problems ({status}). Try again later.")),
        s => Trouble::Other(format!("GitHub refused ({s}).")),
    }
}

fn broke(e: io::Error) -> Trouble {
    Trouble::Other(format!("The update could not be prepared: {e}."))
}

/// The line `sha256sum` wrote for `name`.
fn checksum(said: &[u8], name: &str) -> Option<String> {
    let (sum, of) = std::str::from_utf8(said).ok()?.trim().split_once(char::is_whitespace)?;
    let whole = sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit());
    (whole && of.trim_start().trim_start_matches('*') == name).then(|| sum.to_ascii_lowercase())
}

fn hash(path: &Path) -> io::Result<(u64, String)> {
    let (mut f, mut h, mut n, mut buf) = (File::open(path)?, Sha256::new(), 0, vec![0; 1 << 16]);
    loop {
        match f.read(&mut buf)? {
            0 => return Ok((n, h.finalize().iter().map(|b| format!("{b:02x}")).collect())),
            got => {
                h.update(&buf[..got]);
                n += got as u64;
            }
        }
    }
}

/// This copy of the app: its program on Linux, its bundle on macOS.
#[derive(Clone, Debug)]
pub struct Place {
    app: Result<PathBuf, Stuck>,
}

impl Place {
    /// Has to be asked before the app is replaced: afterwards Linux gives another path.
    pub fn find() -> Place {
        let exe = env::current_exe().and_then(fs::canonicalize).ok().filter(|_| PACKAGED).ok_or(Stuck::Source);
        Place {
            app: exe.and_then(|exe| {
                if !cfg!(target_os = "macos") {
                    return Ok(exe);
                }
                if exe.components().any(|c| c.as_os_str() == "AppTranslocation") {
                    return Err(Stuck::Image);
                }
                exe.ancestors().nth(3).filter(|b| b.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf).ok_or(Stuck::Source)
            }),
        }
    }

    /// Somebody built it, instead of installing a download.
    pub fn built(&self) -> bool {
        self.app == Err(Stuck::Source)
    }

    #[cfg(test)]
    pub fn at(app: &Path) -> Place {
        Place { app: Ok(app.into()) }
    }

    /// Whether `new` could be put here, without changing anything.
    pub fn stuck(&self, new: &Release) -> Option<Stuck> {
        match &self.app {
            Err(s) => Some(s.clone()),
            Ok(_) if new.file.is_none() => Some(Stuck::NoFile),
            Ok(app) => match Stage::open(app) {
                Err(Trouble::Stuck(s)) => Some(s),
                _ => None,
            },
        }
    }

    /// Clears what an update left behind when the app was closed halfway through it.
    pub fn sweep(&self) {
        if let Ok(app) = &self.app
            && fs::symlink_metadata(app.with_file_name(STAGE)).is_ok()
        {
            drop(Stage::open(app));
        }
    }

    /// Starts what is installed now, which goes on once this process is gone.
    #[cfg(not(target_os = "macos"))]
    pub fn reopen(&self) -> io::Result<()> {
        use std::os::unix::process::CommandExt;
        let app = self.app.as_ref().map_err(|_| ErrorKind::NotFound)?;
        // Rune's own relaunch asks Linux where this program is, and it was replaced: it would look for
        // "twoup (deleted)". The variable is how Rune tells the next one whom to wait for.
        let after = std::process::id().to_string();
        Command::new(app).args(env::args_os().skip(1)).env("RUNE_RELAUNCH_AFTER", after).stdin(Stdio::null()).process_group(0).spawn().map(drop)
    }
}

/// The program inside an app.
fn program(app: &Path) -> PathBuf {
    if cfg!(target_os = "macos") { app.join("Contents/MacOS/twoup") } else { app.into() }
}

/// A folder next to the app, so moving from one to the other is a rename. Only one update at a time
/// has it, and it goes away with everything in it.
struct Stage {
    dir: PathBuf,
    _lock: File,
}

impl Stage {
    fn open(app: &Path) -> Result<Stage, Trouble> {
        let near = app.parent().unwrap_or(Path::new("/"));
        let dir = near.join(STAGE);
        let no = |e: io::Error| match e.kind() {
            ErrorKind::ReadOnlyFilesystem if cfg!(target_os = "macos") => Trouble::Stuck(Stuck::Image),
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => Trouble::Stuck(Stuck::Folder(near.into())),
            _ => broke(e),
        };
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            match DirBuilder::new().mode(0o700).create(&dir) {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(no(e)),
                _ => {}
            }
            let there = fs::symlink_metadata(&dir).map_err(no)?;
            if !there.is_dir() {
                return Err(broke(io::Error::other(format!("{} is in the way", dir.display()))));
            }
            let lock = File::open(&dir).map_err(no)?;
            match lock.try_lock() {
                // The one that had it takes the folder away: this could be a folder nobody sees.
                Ok(()) if fs::symlink_metadata(&dir).is_ok_and(|m| lock.metadata().is_ok_and(|l| (l.dev(), l.ino()) == (m.dev(), m.ino()))) => {
                    // Fails unless the folder is this person's.
                    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(no)?;
                    let stage = Stage { dir, _lock: lock };
                    if fs::metadata(app).map_err(broke)?.uid() != there.uid() {
                        return Err(Trouble::Stuck(Stuck::Folder(near.into())));
                    }
                    // What an update that was cut short left behind.
                    clear(&stage.dir).map_err(no)?;
                    return Ok(stage);
                }
                Err(TryLockError::Error(e)) => return Err(broke(e)),
                _ if Instant::now() > until => return Err(Trouble::Other("Another Twoup window is already updating.".into())),
                _ => thread::sleep(BEAT),
            }
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = clear(&self.dir);
        let _ = fs::remove_dir(&self.dir);
    }
}

fn clear(dir: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    detach(&dir.join(IMAGE));
    for e in fs::read_dir(dir)? {
        let e = e?;
        if e.file_type()?.is_dir() { fs::remove_dir_all(e.path())? } else { fs::remove_file(e.path())? }
    }
    Ok(())
}

/// Takes the program out of the download, and nothing else.
#[cfg(not(target_os = "macos"))]
fn unpack(pack: &Path, v: Version, dir: &Path) -> Result<PathBuf, Trouble> {
    use std::os::unix::fs::OpenOptionsExt;
    let fresh = dir.join("twoup");
    let to = fs::OpenOptions::new().write(true).create_new(true).mode(0o755).open(&fresh).map_err(broke)?;
    // Written here from what tar prints, so no path in the archive is ever followed.
    let inside = format!("{}/twoup", file_name(v).trim_end_matches(".tar.gz"));
    let mut c = Command::new("tar");
    c.arg("-xzOf").arg(pack).arg(inside).stdout(to.try_clone().map_err(broke)?);
    run_while(c, "tar", || if fs::metadata(&fresh).is_ok_and(|m| m.len() > MOST_OUT) { Err(Trouble::Damaged) } else { Ok(()) })?;
    // Whatever the umask is.
    to.set_permissions(fs::Permissions::from_mode(0o755)).and_then(|()| to.sync_all()).map_err(broke)?;
    Ok(fresh)
}

#[cfg(target_os = "macos")]
const IMAGE: &str = "image";

/// Copies the app out of the disk image, and checks that its signature is whole.
#[cfg(target_os = "macos")]
fn unpack(pack: &Path, _: Version, dir: &Path) -> Result<PathBuf, Trouble> {
    struct Mounted(PathBuf);
    impl Drop for Mounted {
        fn drop(&mut self) {
            detach(&self.0);
        }
    }
    let (at, fresh) = (Mounted(dir.join(IMAGE)), dir.join("Twoup.app"));
    fs::create_dir(&at.0).map_err(broke)?;
    let mut c = Command::new("/usr/bin/hdiutil");
    c.args(["attach", "-readonly", "-nobrowse", "-noautoopen", "-mountpoint"]).arg(&at.0).arg(pack);
    run(c, "hdiutil")?;
    let inside = at.0.join("Twoup.app");
    if !fs::symlink_metadata(&inside).is_ok_and(|m| m.is_dir()) {
        return Err(Trouble::Damaged);
    }
    let mut c = Command::new("/usr/bin/ditto");
    c.arg(inside).arg(&fresh);
    run(c, "ditto")?;
    let mut c = Command::new("/usr/bin/codesign");
    c.args(["--verify", "--deep", "--strict"]).arg(&fresh);
    run(c, "codesign")?;
    settle(&fresh).map_err(broke)?;
    Ok(fresh)
}

#[cfg(target_os = "macos")]
fn detach(at: &Path) {
    // Mounted only if it is on another device than the folder it is in.
    let dev = |p: &Path| fs::metadata(p).ok().map(|m| m.dev());
    for _ in 0..5 {
        if dev(at).is_none() || at.parent().and_then(dev) == dev(at) {
            return;
        }
        let _ = Command::new("/usr/bin/hdiutil").args(["detach", "-force"]).arg(at).stdout(Stdio::null()).stderr(Stdio::null()).status();
        thread::sleep(BEAT);
    }
}

/// Makes sure everything in the app is on the disk before it is used.
#[cfg(target_os = "macos")]
fn settle(at: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(at)?;
    if m.is_dir() {
        for e in fs::read_dir(at)? {
            settle(&e?.path())?;
        }
    }
    if m.is_symlink() { Ok(()) } else { File::open(at)?.sync_all() }
}

#[cfg(not(target_os = "macos"))]
fn replace(fresh: &Path, app: &Path) -> io::Result<()> {
    fs::rename(fresh, app)?;
    keep_name(app);
    Ok(())
}

/// A bundle is a folder, and a folder can't be renamed over another. The two trade places in one
/// step, or the system can't do it and nothing happens.
#[cfg(target_os = "macos")]
fn replace(fresh: &Path, app: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    renameat_with(CWD, fresh, CWD, app, RenameFlags::EXCHANGE)?;
    keep_name(app);
    Ok(())
}

/// The name is the new one's already. This only makes it last through a power cut.
fn keep_name(app: &Path) {
    if let Some(dir) = app.parent() {
        let _ = File::open(dir).and_then(|d| d.sync_all());
    }
}

/// Which version a program says it is. Nothing if it doesn't start here.
fn version_of(program: &Path) -> Option<Version> {
    let mut tries = 0;
    let mut child = loop {
        match Command::new(program).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
            // Another thread started a program while the file was being written. It lets go at once.
            Err(e) if e.kind() == ErrorKind::ExecutableFileBusy && tries < 40 => {
                tries += 1;
                thread::sleep(BEAT);
            }
            c => break c.ok()?,
        }
    };
    let out = drain(&mut child);
    let done = wait(&mut child, Some(START), || Ok(())).ok()?;
    let said = out.join().ok()?;
    Version::read(std::str::from_utf8(&said).ok()?.trim().strip_prefix("twoup ")?).filter(|_| done.success())
}

#[cfg(target_os = "macos")]
fn run(c: Command, name: &str) -> Result<(), Trouble> {
    run_while(c, name, || Ok(()))
}

fn run_while(mut c: Command, name: &str, beat: impl FnMut() -> Result<(), Trouble>) -> Result<(), Trouble> {
    let mut child = c.stdin(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| Trouble::Other(format!("{name} did not start: {e}.")))?;
    let done = wait(&mut child, Some(TOOL), beat)?;
    if done.success() { Ok(()) } else { Err(Trouble::Other(format!("The download could not be opened ({name})."))) }
}

/// Reads what a program prints while it runs: a long answer fills the pipe and it would wait forever.
fn drain(child: &mut Child) -> thread::JoinHandle<Vec<u8>> {
    let out = child.stdout.take();
    thread::spawn(move || {
        let mut v = Vec::new();
        let _ = out.map(|o| o.take(MOST_SAID + 64).read_to_end(&mut v));
        v
    })
}

/// Waits for a program, and stops it if it takes too long or `beat` says so.
fn wait(child: &mut Child, limit: Option<Duration>, mut beat: impl FnMut() -> Result<(), Trouble>) -> Result<ExitStatus, Trouble> {
    let start = Instant::now();
    let why = loop {
        match child.try_wait() {
            Ok(Some(done)) => return Ok(done),
            Ok(None) if limit.is_none_or(|l| start.elapsed() < l) => match beat() {
                Ok(()) => thread::sleep(BEAT),
                Err(why) => break why,
            },
            Ok(None) => break Trouble::Other("The update took too long.".into()),
            Err(e) => break broke(e),
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    Err(why)
}
