//! Updating, against a server on this machine that stands in for GitHub. Every app that is replaced
//! here is a small script in a temporary folder.

use super::*;
use crate::update::Trouble;
use crate::view;
use rune::{Env, Key, KeyEvent, Runtime};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::time::Instant;

type Rt = Runtime<App>;
/// Status, body, and how many bytes of it get through.
type Page = (u16, Vec<u8>, Option<usize>);

const MAC: bool = cfg!(target_os = "macos");

/// A folder with an installed app, and GitHub.
struct World {
    dir: PathBuf,
    app: PathBuf,
    url: String,
    pages: Arc<Mutex<HashMap<String, Page>>>,
    asked: Arc<Mutex<Vec<String>>>,
    /// While a test has it, no download starts.
    gate: Arc<Mutex<()>>,
}

impl World {
    fn new(name: &str) -> World {
        let dir = std::env::temp_dir().join(format!("twoup-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin")).unwrap();
        let app = dir.join("bin").join(if MAC { "Twoup.app" } else { "twoup" });
        write_app(&app, "0.1.0");
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let pages = Arc::new(Mutex::new(HashMap::<String, Page>::new()));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(Mutex::new(()));
        let (there, log, wait) = (pages.clone(), asked.clone(), gate.clone());
        thread::spawn(move || {
            for c in server.incoming() {
                let Ok(mut c) = c else { return };
                let mut lines = BufReader::new(c.try_clone().unwrap()).lines().map_while(Result::ok);
                let path = lines.next().and_then(|l| l.split(' ').nth(1).map(str::to_owned)).unwrap_or_default();
                lines.take_while(|l| !l.is_empty()).for_each(drop);
                let (status, body, cut) = there.lock().unwrap().get(&path).cloned().unwrap_or((404, b"{}".to_vec(), None));
                if path.starts_with("/download") {
                    drop(wait.lock());
                }
                log.lock().unwrap().push(path);
                let _ = write!(c, "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = c.write_all(&body[..cut.unwrap_or(body.len())]);
            }
        });
        World { dir, app, url, pages, asked, gate }
    }

    fn set(&self, path: &str, status: u16, body: impl Into<Vec<u8>>) {
        self.pages.lock().unwrap().insert(path.into(), (status, body.into(), None));
    }

    /// Changes what is at an address.
    fn change(&self, path: &str, how: impl FnOnce(&mut Page)) {
        how(self.pages.lock().unwrap().get_mut(path).unwrap());
    }

    /// Publishes a version, the way `scripts/package.sh` and `release.yml` do.
    fn publish(&self, v: &str) -> String {
        self.publish_as(v, v)
    }

    /// The same, with an app that says it is another version.
    fn publish_as(&self, v: &str, says: &str) -> String {
        let stage = self.dir.join(format!("package-{v}"));
        let name = if MAC { format!("twoup-{v}-macos-universal.dmg") } else { format!("twoup-{v}-{}-{}.tar.gz", std::env::consts::OS, std::env::consts::ARCH) };
        let inside = name.trim_end_matches(".tar.gz");
        let file = self.dir.join(&name);
        if MAC {
            write_app(&stage.join("Twoup.app"), says);
            ok(Command::new("codesign").args(["--force", "--sign", "-"]).arg(stage.join("Twoup.app")));
            ok(Command::new("hdiutil").args(["create", "-volname", "Twoup", "-format", "UDZO", "-ov", "-srcfolder"]).arg(&stage).arg(&file));
        } else {
            fs::create_dir_all(stage.join(inside)).unwrap();
            write_app(&stage.join(inside).join("twoup"), says);
            ok(Command::new("tar").arg("-C").arg(&stage).arg("-czf").arg(&file).arg(inside));
        }
        let bytes = fs::read(&file).unwrap();
        let sum: String = rune_sha::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        let at = format!("/download/v{v}/{name}");
        let told = serde_json::json!({
            "tag_name": format!("v{v}"),
            "body": "**News**\n\n- It has [notes](https://example.com).",
            "assets": [{ "name": name, "size": bytes.len(), "digest": format!("sha256:{sum}") }],
        });
        self.set("/latest", 200, told.to_string());
        self.set(&format!("{at}.sha256"), 200, format!("{sum}  {name}\n"));
        self.set(&at, 200, bytes);
        at
    }

    fn source(&self) -> Source {
        Source::at(&self.url)
    }

    fn latest(&self) -> Release {
        self.source().latest().unwrap().unwrap()
    }

    fn install(&self) -> Result<Version, Trouble> {
        self.install_with(&|_| Ok(()))
    }

    fn install_with(&self, go: &dyn Fn(Step) -> Result<(), Trouble>) -> Result<Version, Trouble> {
        self.source().install(&self.latest(), &Place::at(&self.app), version("0.1.0"), go)
    }

    /// Which version is installed, by asking it.
    fn installed(&self) -> String {
        let program = if MAC { self.app.join("Contents/MacOS/twoup") } else { self.app.clone() };
        let out = Command::new(program).arg("--version").output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().trim_start_matches("twoup ").to_owned()
    }

    /// The old version is there, whole, and nothing else is.
    fn untouched(&self) {
        assert_eq!(self.installed(), "0.1.0");
        self.tidy();
    }

    fn tidy(&self) {
        let left: Vec<_> = fs::read_dir(self.dir.join("bin")).unwrap().map(|e| e.unwrap().path()).collect();
        assert_eq!(left, [self.app.clone()], "something was left behind");
    }

    fn window(&self) -> Rt {
        let mut s = App::new();
        s.root = self.dir.join("inbox");
        fs::create_dir_all(&s.root).unwrap();
        setup(&mut s, Arc::new(|| {}));
        s.updates.this = version("0.1.0");
        s.updates.from = Some((self.source(), Place::at(&self.app)));
        let mut rt = Runtime::new(s, view::view, (1440.0, 900.0), Env::new(true, 1.0));
        rt.on_key = Some(crate::on_key);
        rt.poll = Some(crate::poll);
        frames(&mut rt);
        rt
    }

    fn times_asked(&self) -> usize {
        self.asked.lock().unwrap().iter().filter(|p| *p == "/latest").count()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::set_permissions(self.dir.join("bin"), fs::Permissions::from_mode(0o755));
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn version(v: &str) -> Version {
    Version::read(v).unwrap()
}

fn ok(c: &mut Command) {
    let out = c.output().unwrap();
    assert!(out.status.success(), "{c:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// An app that only knows which version it is.
fn write_app(at: &Path, v: &str) {
    let program = if MAC { at.join("Contents/MacOS/twoup") } else { at.to_owned() };
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    if MAC {
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>CFBundleExecutable</key><string>twoup</string><key>CFBundleIdentifier</key><string>dev.sebasval.twoup.test</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleVersion</key><string>{v}</string></dict></plist>\n"
        );
        fs::write(at.join("Contents/Info.plist"), plist).unwrap();
    }
    // Written by another process, so no thread that starts a program meanwhile holds it open.
    let script = format!("#!/bin/sh\necho \"twoup {v}\"\n");
    ok(Command::new("sh").args(["-c", "printf %s \"$1\" > \"$2\" && chmod 755 \"$2\"", "sh", &script]).arg(&program));
}

fn frames(rt: &mut Rt) {
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
}

fn press(rt: &mut Rt, k: Key) {
    rt.key(KeyEvent::from(k));
    frames(rt);
}

fn click(rt: &mut Rt, key: &str) {
    rt.click(key);
    rt.frame(1.0 / 60.0);
}

/// Until what is going on ends.
fn wait(rt: &mut Rt) {
    let end = Instant::now() + Duration::from_secs(90);
    while rt.state.updates.work.is_some() {
        assert!(Instant::now() < end, "it never ended: {:?}", rt.state.updates.phase);
        thread::sleep(Duration::from_millis(5));
        rt.frame(1.0 / 60.0);
    }
    frames(rt);
}

fn on_screen(rt: &Rt, key: &str) -> bool {
    rt.presented(key).is_some()
}

#[test]
fn versions_are_compared_by_number() {
    let v = version;
    assert!(v("0.10.0") > v("0.9.9") && v("1.0.0") > v("0.99.99") && v("0.1.0") == v("0.1.0"));
    for bad in ["", "1", "1.2", "1.2.3.4", "v1.2.3", "1.2.-3", "1.2.+3", "1.2.3-rc.1", "1..3", "1.2.99999999999"] {
        assert_eq!(Version::read(bad), None, "{bad}");
    }
    assert_eq!(Version::this().to_string(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn a_new_version_takes_the_place_of_the_old_one() {
    let w = World::new("new");
    w.publish("0.2.0");
    let steps = Mutex::new(Vec::new());
    w.install_with(&|s| {
        steps.lock().unwrap().push(s);
        Ok(())
    })
    .unwrap();
    assert_eq!(w.installed(), "0.2.0");
    w.tidy();
    let steps = steps.into_inner().unwrap();
    assert!(matches!(steps[0], Step::Download(_)));
    assert_eq!(steps[steps.len() - 2..], [Step::Check, Step::Replace]);
}

#[test]
fn nothing_published_and_no_connection_are_told_apart() {
    let w = World::new("none");
    assert_eq!(w.source().latest(), Ok(None));
    w.set("/latest", 403, "{}");
    assert_eq!(w.source().latest(), Err(Trouble::Limited));
    w.set("/latest", 502, "");
    assert!(matches!(w.source().latest(), Err(Trouble::Other(why)) if why.contains("502")));
    for odd in ["", "<html>", "{\"tag_name\": \"nightly\"}", "{\"tag_name\": \"v1.0.0-beta\"}"] {
        w.set("/latest", 200, odd);
        assert!(matches!(w.source().latest(), Err(Trouble::Other(_))), "{odd}");
    }
    // Nobody listens there.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    assert_eq!(Source::at(&format!("http://127.0.0.1:{port}")).latest(), Err(Trouble::Offline));
}

#[test]
fn an_older_version_is_never_installed() {
    let w = World::new("older");
    for v in ["0.0.9", "0.1.0"] {
        w.publish(v);
        assert!(w.install().is_err());
        w.untouched();
    }
}

#[test]
fn a_damaged_download_is_thrown_away() {
    let w = World::new("damaged");
    let at = w.publish("0.2.0");
    w.change(&at, |p| {
        let half = p.1.len() / 2;
        p.1[half] ^= 1;
    });
    assert_eq!(w.install(), Err(Trouble::Damaged));
    w.untouched();
    // Longer than it was said to be.
    w.publish("0.2.0");
    w.change(&at, |p| p.1.push(0));
    assert_eq!(w.install(), Err(Trouble::Damaged));
    w.untouched();
    // The connection drops halfway.
    w.publish("0.2.0");
    w.change(&at, |p| p.2 = Some(p.1.len() / 2));
    assert_eq!(w.install(), Err(Trouble::Offline));
    w.untouched();
}

#[test]
fn the_checksum_has_to_be_there_and_be_about_that_file() {
    let w = World::new("checksum");
    let sum = format!("{}.sha256", w.publish("0.2.0"));
    let right = String::from_utf8(w.pages.lock().unwrap()[&sum].1.clone()).unwrap();
    let (hex, name) = right.trim().split_once("  ").unwrap();
    let zeros = "0".repeat(64);
    for wrong in [String::new(), hex.into(), format!("{hex}  other.tar.gz"), format!("{}  {name}", &hex[1..]), format!("{zeros}  {name}")] {
        w.set(&sum, 200, wrong.clone());
        assert_eq!(w.install(), Err(Trouble::Damaged), "{wrong}");
        w.untouched();
    }
    w.set(&sum, 404, "");
    assert!(matches!(w.install(), Err(Trouble::Other(why)) if why.contains("no checksum")));
    w.untouched();
    // What GitHub worked out by itself counts too.
    w.publish("0.2.0");
    w.change("/latest", |p| p.1 = String::from_utf8(p.1.clone()).unwrap().replace("sha256:", "sha256:0").into());
    assert_eq!(w.install(), Err(Trouble::Damaged));
    w.untouched();
}

#[test]
fn an_app_that_is_not_what_it_says_is_not_installed() {
    let w = World::new("other");
    w.publish_as("0.2.0", "0.1.5");
    assert!(matches!(w.install(), Err(Trouble::Other(why)) if why.contains("doesn't start")));
    w.untouched();
}

#[test]
fn failing_at_the_last_step_leaves_the_old_version() {
    let w = World::new("halfway");
    w.publish("0.2.0");
    let bin = w.dir.join("bin");
    let mode = |m| fs::set_permissions(&bin, fs::Permissions::from_mode(m)).unwrap();
    // Everything is ready and the folder stops taking changes.
    let end = w.install_with(&|s| {
        if s == Step::Replace {
            mode(0o555);
        }
        Ok(())
    });
    mode(0o755);
    assert!(matches!(end, Err(Trouble::Other(why)) if why.contains("put in place")));
    assert_eq!(w.installed(), "0.1.0");
    // What it couldn't clean up goes with the next try.
    w.install().unwrap();
    assert_eq!(w.installed(), "0.2.0");
    w.tidy();
}

#[test]
fn what_another_window_installed_is_not_replaced_by_something_older() {
    let w = World::new("race");
    w.publish("0.2.0");
    let there = w.install_with(&|s| {
        if s == Step::Replace {
            write_app(&w.app, "0.3.0");
        }
        Ok(())
    });
    assert_eq!((there, w.installed()), (Ok(version("0.3.0")), "0.3.0".into()));
    // The window says the one that is there.
    let mut rt = w.window();
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    click(&mut rt, "update-go");
    wait(&mut rt);
    assert_eq!(rt.state.updates.news(), Some("Restart to use Twoup 0.3.0".into()));
    assert!(fs::read_to_string(w.dir.join("inbox/updates.json")).unwrap().contains("0.3.0"));
}

#[test]
fn a_folder_that_cannot_be_changed_is_left_alone() {
    let w = World::new("folder");
    w.publish("0.2.0");
    let bin = w.dir.join("bin");
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o555)).unwrap();
    let place = Place::at(&w.app);
    assert_eq!(place.stuck(&w.latest()), Some(Stuck::Folder(bin.clone())));
    assert_eq!(w.install(), Err(Trouble::Stuck(Stuck::Folder(bin.clone()))));
    // The window explains it, and offers the page instead of the button that installs.
    let mut rt = w.window();
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    assert_eq!(rt.state.updates.phase, Phase::Found(Some(Stuck::Folder(bin))));
    click(&mut rt, "update-go");
    assert_eq!(rt.take_url_requests().len(), 1);
    assert_eq!(rt.state.updates.phase, Phase::Found(Some(Stuck::Folder(w.dir.join("bin")))));
    w.untouched();
}

#[test]
fn a_link_where_it_works_is_not_followed() {
    let w = World::new("link");
    w.publish("0.2.0");
    let away = w.dir.join("away");
    fs::create_dir(&away).unwrap();
    fs::write(away.join("precious"), "x").unwrap();
    symlink(&away, w.dir.join("bin/.twoup-update")).unwrap();
    assert!(w.install().is_err());
    assert!(away.join("precious").exists());
    assert_eq!(w.installed(), "0.1.0");
}

#[test]
fn a_copy_built_from_source_is_not_touched() {
    let w = World::new("source");
    w.publish("0.2.0");
    // What the tests run from is one.
    let place = Place::find();
    assert!(place.built());
    assert_eq!(place.stuck(&w.latest()), Some(Stuck::Source));
    let mut rt = w.window();
    rt.state.updates.from = Some((w.source(), place));
    // It is not looked for either, until somebody asks.
    let before = w.times_asked();
    inbox::LATER.set(2 * DAY);
    frames(&mut rt);
    assert_eq!(w.times_asked(), before);
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    assert_eq!(rt.state.updates.phase, Phase::Found(Some(Stuck::Source)));
    assert!(!on_screen(&rt, "update-auto"));
}

#[test]
fn it_installs_only_when_asked_and_offers_the_restart() {
    let w = World::new("window");
    w.publish("0.2.0");
    let mut rt = w.window();
    assert!(!on_screen(&rt, "update-notice"));
    // Later, by itself: a row under the list and nothing more.
    inbox::LATER.set(SOON + 1);
    frames(&mut rt);
    wait(&mut rt);
    assert!(on_screen(&rt, "update-notice") && !on_screen(&rt, "update-panel"));
    w.untouched();
    click(&mut rt, "update-notice");
    frames(&mut rt);
    assert!(on_screen(&rt, "update-notes"));
    assert_eq!(w.times_asked(), 1);
    click(&mut rt, "update-go");
    wait(&mut rt);
    assert_eq!(rt.state.updates.phase, Phase::Ready);
    assert_eq!(w.installed(), "0.2.0");
    click(&mut rt, "update-later");
    frames(&mut rt);
    assert!(!on_screen(&rt, "update-panel") && on_screen(&rt, "update-notice"));
}

#[test]
fn a_version_nobody_accepted_is_not_installed() {
    let w = World::new("accepted");
    w.publish("0.2.0");
    let mut rt = w.window();
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    w.publish("0.3.0");
    click(&mut rt, "update-go");
    wait(&mut rt);
    assert_eq!(rt.state.updates.phase, Phase::Found(None));
    assert_eq!(rt.state.updates.release.as_ref().unwrap().version, version("0.3.0"));
    w.untouched();
}

#[test]
fn the_window_says_each_way_it_can_end() {
    let w = World::new("states");
    let mut rt = w.window();
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    assert_eq!(rt.state.updates.phase, Phase::NoReleases);
    // Escape closes it, and the shortcuts under it work again only then.
    let was = rt.state.sel;
    press(&mut rt, Key::Text("j".into()));
    assert_eq!(rt.state.sel, was);
    press(&mut rt, Key::Escape);
    assert!(!on_screen(&rt, "update-panel"));
    press(&mut rt, Key::Text("j".into()));
    assert_ne!(rt.state.sel, was);

    w.publish("0.1.0");
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    assert_eq!(rt.state.updates.phase, Phase::Current);
    press(&mut rt, Key::Escape);

    w.set("/latest", 500, "");
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    assert!(matches!(rt.state.updates.phase, Phase::Failed { installing: false, .. }));
    let at = w.publish("0.2.0");
    click(&mut rt, "update-go");
    wait(&mut rt);
    assert_eq!(rt.state.updates.phase, Phase::Found(None));

    w.change(&at, |p| p.1[0] ^= 1);
    click(&mut rt, "update-go");
    wait(&mut rt);
    assert_eq!(rt.state.updates.phase, Phase::Failed { installing: true, why: Trouble::Damaged });
    w.untouched();
    w.publish("0.2.0");
    click(&mut rt, "update-go");
    wait(&mut rt);
    assert_eq!(rt.state.updates.phase, Phase::Ready);
}

#[test]
fn a_download_can_be_cancelled() {
    let w = World::new("cancel");
    w.publish("0.2.0");
    let mut rt = w.window();
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    let gate = w.gate.lock().unwrap();
    click(&mut rt, "update-go");
    frames(&mut rt);
    click(&mut rt, "update-cancel");
    assert_eq!(rt.state.updates.phase, Phase::Found(None));
    // Whoever was working finds out before it replaces anything.
    drop(gate);
    thread::sleep(Duration::from_millis(500));
    w.untouched();
}

#[test]
fn it_looks_once_a_day_and_only_if_it_may() {
    let w = World::new("daily");
    w.publish("0.1.0");
    let mut rt = w.window();
    let after = |rt: &mut Rt, seconds| {
        inbox::LATER.set(seconds);
        frames(rt);
        wait(rt);
    };
    after(&mut rt, 1);
    assert_eq!(w.times_asked(), 0, "opening it was slowed down");
    after(&mut rt, 10);
    assert_eq!((w.times_asked(), rt.state.updates.phase.clone()), (1, Phase::Idle));
    after(&mut rt, 3600);
    assert_eq!(w.times_asked(), 1);
    // Another window, soon after: it remembers.
    let mut rt = w.window();
    after(&mut rt, 7200);
    assert_eq!(w.times_asked(), 1);
    after(&mut rt, DAY + 20);
    assert_eq!(w.times_asked(), 2);
    // Without a connection it says nothing, and tries again in an hour.
    w.set("/latest", 500, "");
    after(&mut rt, 2 * DAY + 30);
    after(&mut rt, 2 * DAY + 60);
    assert_eq!((w.times_asked(), rt.state.updates.phase.clone()), (3, Phase::Idle));
    after(&mut rt, 2 * DAY + 3700);
    assert_eq!(w.times_asked(), 4);
    // Turned off, also for the next time.
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    click(&mut rt, "update-auto");
    press(&mut rt, Key::Escape);
    let so_far = w.times_asked();
    after(&mut rt, 9 * DAY);
    let mut rt = w.window();
    after(&mut rt, 20 * DAY);
    assert!(!rt.state.updates.auto);
    assert_eq!(w.times_asked(), so_far);
}

#[test]
fn turning_it_off_counts_for_the_windows_that_are_open_too() {
    let w = World::new("two");
    w.publish("0.1.0");
    let (mut one, mut other) = (w.window(), w.window());
    press(&mut one, Key::Text("u".into()));
    wait(&mut one);
    click(&mut one, "update-auto");
    let so_far = w.times_asked();
    inbox::LATER.set(3 * DAY);
    frames(&mut other);
    wait(&mut other);
    assert!(!other.state.updates.auto);
    assert_eq!(w.times_asked(), so_far);
    // Turned on again, the other finds out by itself.
    click(&mut one, "update-auto");
    inbox::LATER.set(5 * DAY);
    frames(&mut other);
    wait(&mut other);
    assert!(other.state.updates.auto && w.times_asked() > so_far);
    click(&mut one, "update-auto");
    // Nor does an answer that was already on its way turn it on again.
    other.state.updates.auto = true;
    other.update(|s, _| s.updates.look(true));
    wait(&mut other);
    assert!(!w.window().state.updates.auto);
}

#[test]
fn installing_does_not_wait_for_a_look_nobody_asked_for() {
    let w = World::new("busy");
    w.publish("0.2.0");
    let mut rt = w.window();
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    rt.update(|s, _| s.updates.look(true));
    click(&mut rt, "update-go");
    assert!(matches!(rt.state.updates.phase, Phase::Getting(_)));
    wait(&mut rt);
    assert_eq!((rt.state.updates.phase.clone(), w.installed()), (Phase::Ready, "0.2.0".into()));
}

#[test]
fn restarting_ignores_a_press_meant_for_cancel() {
    let w = World::new("late");
    w.publish("0.2.0");
    let mut rt = w.window();
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    click(&mut rt, "update-go");
    while rt.state.updates.work.is_some() {
        thread::sleep(Duration::from_millis(5));
        rt.frame(1.0 / 60.0);
    }
    // Restarting closes the composer, so this tells whether it began to.
    rt.state.composing = true;
    rt.update(|s, tx| go(s, tx));
    assert!(rt.state.composing);
}

#[test]
fn what_a_closed_window_left_behind_is_cleared() {
    let w = World::new("sweep");
    let place = Place::at(&w.app);
    place.sweep();
    w.untouched();
    fs::create_dir(w.dir.join("bin/.twoup-update")).unwrap();
    fs::write(w.dir.join("bin/.twoup-update/half"), "x").unwrap();
    place.sweep();
    w.untouched();
}

#[test]
fn what_was_being_written_is_there_after_the_restart() {
    let w = World::new("drafts");
    let mut rt = w.window();
    press(&mut rt, Key::Text("r".into()));
    rt.update(|s, _| s.note = rune::TextEdit::new("Keep this"));
    rt.update(|s, _| {
        s.put_away();
        s.keep_drafts().unwrap();
    });
    // Opening it and closing it again without getting to that one changes nothing.
    drop(w.window());
    let mut rt = w.window();
    press(&mut rt, Key::Text("r".into()));
    assert_eq!(rt.state.note.text.to_string(), "Keep this");
    // It was only written down until it was opened.
    assert!(!w.dir.join("inbox/drafts.json").exists());
}

#[test]
fn a_window_keeps_what_another_was_writing() {
    let w = World::new("drafts-two");
    let mut one = w.window();
    let kept = serde_json::json!({ "of/another#1": [[["Something", true]], "Theirs"] });
    fs::write(w.dir.join("inbox/drafts.json"), kept.to_string()).unwrap();
    press(&mut one, Key::Text("r".into()));
    let mut early = w.window();
    one.update(|s, _| s.note = rune::TextEdit::new("Mine"));
    one.update(|s, _| s.include[0] = false);
    one.update(|s, _| {
        s.put_away();
        s.keep_drafts().unwrap();
    });
    let there = || fs::read_to_string(w.dir.join("inbox/drafts.json")).unwrap();
    assert!(there().contains("Theirs") && there().contains("Mine"));
    // Another that opened the same one without writing anything leaves it.
    let mut idle = w.window();
    idle.update(|s, _| {
        s.drafts.insert(s.sel, (vec![], String::new()));
        s.keep_drafts().unwrap();
    });
    assert!(there().contains("Mine"));
    // Opening its own takes only that one.
    let mut again = w.window();
    press(&mut again, Key::Text("r".into()));
    assert_eq!(again.state.note.text.to_string(), "Mine");
    assert!(!again.state.include[0]);
    assert!(there().contains("Theirs") && !there().contains("Mine"));
    // It is with that window now, so one that was open from before doesn't offer it too.
    press(&mut early, Key::Text("r".into()));
    assert_ne!(early.state.note.text.to_string(), "Mine");
}

#[test]
fn a_choice_that_could_not_be_kept_counts_while_it_is_open() {
    let w = World::new("unsaved");
    w.publish("0.1.0");
    let mut rt = w.window();
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    let place = rt.state.updates.dir.replace("/dev/null/no".into());
    click(&mut rt, "update-auto");
    assert!(rt.state.problem.is_some());
    rt.state.updates.dir = place;
    press(&mut rt, Key::Text("u".into()));
    wait(&mut rt);
    assert!(!rt.state.updates.auto);
    // Until it could be written down after all.
    rt.update(|s, _| s.updates.look(false));
    wait(&mut rt);
    assert!(!rt.state.updates.unsaved && !w.window().state.updates.auto);
}

#[test]
fn the_new_version_says_it_was_updated_once() {
    let w = World::new("said");
    let this = Version::this();
    let kept = serde_json::json!({ "auto": true, "looked": 1, "found": this.to_string() });
    fs::create_dir_all(w.dir.join("inbox")).unwrap();
    fs::write(w.dir.join("inbox/updates.json"), kept.to_string()).unwrap();
    let mut rt = w.window();
    assert_eq!(rt.state.updates.said, Some(format!("Twoup was updated to {this}")));
    assert!(on_screen(&rt, "toast"));
    click(&mut rt, "dismiss");
    frames(&mut rt);
    assert!(!on_screen(&rt, "toast"));
    assert_eq!(w.window().state.updates.said, None);
}

#[test]
fn notes_are_shown_without_their_marks() {
    assert_eq!(plain("## New\n\n- **Bold** and `code`\n- A [link](https://x.y) here\n\n\nEnd [1]"), "New\n•  Bold and code\n•  A link here\n\nEnd [1]");
    assert!(plain(&"é".repeat(NOTES + 5)).ends_with("\n…"));
}
