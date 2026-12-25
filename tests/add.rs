//! `twoup add` as a program of its own, for what happens while it takes the captures.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn twoup(&self, args: &[&str]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_twoup"));
        c.args(args).env("TWOUP_DIR", self.0.join("inbox")).env("TWOUP_BROWSER", self.0.join("browser"));
        c.env("TWOUP_GH", "off").env("TWOUP_T3", "off").env("HOME", &self.0).current_dir(&self.0).output().unwrap()
    }

    fn reply(&self, repo: &str) -> String {
        String::from_utf8(self.twoup(&["reply", "--repo", repo, "--pr", "5"]).stdout).unwrap().trim_end().to_owned()
    }
}

#[test]
fn a_request_that_takes_the_folder_during_the_captures_keeps_it() {
    let home = Home(std::env::temp_dir().join(format!("twoup-add-{}", std::process::id())));
    let usual = home.0.join("inbox/acme_my_app-5");
    fs::create_dir_all(&home.0).unwrap();
    fs::write(home.0.join("page.html"), "<p>Pay</p>").unwrap();
    // A browser that takes as long as the person needs to ask for changes in the other repository.
    let browser = format!(
        r#"#!/bin/sh
for a; do case $a in --screenshot=*) cp '{}/assets/icon/twoup.png' "${{a#--screenshot=}}" ;; esac; done
echo '{{"revision":0,"verdict":"changes","requests":["Bigger"],"repo":"acme/my.app"}}' >'{}/decision.json'
"#,
        env!("CARGO_MANIFEST_DIR"),
        usual.display()
    );
    fs::write(home.0.join("browser"), browser).unwrap();
    fs::set_permissions(home.0.join("browser"), fs::Permissions::from_mode(0o755)).unwrap();

    let page = home.0.join("page.html");
    let added = home.twoup(&["add", "--repo", "acme/my_app", "--pr", "5", "--title", "T", "--after", page.to_str().unwrap()]);
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    let names = |dir: &str| {
        let mut all: Vec<_> = fs::read_dir(home.0.join("inbox").join(dir)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    };
    assert_eq!(names("acme_my_app-5"), ["decision.json"], "nothing of the new one is left there");
    assert_eq!(names("acme,my_app,-5"), ["after-1.png", "story.json"]);
    assert_eq!((home.reply("acme/my_app"), home.reply("acme/my.app")), ("waiting".into(), "changes\nBigger".into()));
}

#[test]
fn captures_do_not_hold_the_answers_lock() {
    let home = Home(std::env::temp_dir().join(format!("twoup-add-lock-{}", std::process::id())));
    let inbox = home.0.join("inbox");
    let usual = inbox.join("acme_my_app-5");
    let fifo = home.0.join("captured");
    fs::create_dir_all(&inbox).unwrap();
    fs::write(home.0.join("page.html"), "<p>Pay</p>").unwrap();
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let browser = format!(
        r#"#!/bin/sh
for a; do case $a in --screenshot=*) cp '{}/assets/icon/twoup.png' "${{a#--screenshot=}}" ;; esac; done
echo ok >'{}'
"#,
        env!("CARGO_MANIFEST_DIR"),
        fifo.display()
    );
    fs::write(home.0.join("browser"), browser).unwrap();
    fs::set_permissions(home.0.join("browser"), fs::Permissions::from_mode(0o755)).unwrap();

    // Hold answers.lock while `add` runs: the capture must still start and run without waiting.
    let lock = fs::File::options().create(true).truncate(false).write(true).open(inbox.join("answers.lock")).unwrap();
    lock.lock().unwrap();
    let page = home.0.join("page.html");
    let mut c = Command::new(env!("CARGO_BIN_EXE_twoup"));
    c.args(["add", "--repo", "acme/my_app", "--pr", "5", "--title", "T", "--after", page.to_str().unwrap()]);
    c.env("TWOUP_DIR", &inbox).env("TWOUP_BROWSER", home.0.join("browser"));
    c.env("TWOUP_GH", "off").env("TWOUP_T3", "off").env("HOME", &home.0).current_dir(&home.0);
    c.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = c.spawn().unwrap();

    let (tx, rx) = std::sync::mpsc::channel();
    let fifo_read = fifo.clone();
    std::thread::spawn(move || {
        let _ = tx.send(fs::read_to_string(&fifo_read));
    });
    if rx.recv_timeout(std::time::Duration::from_secs(30)).is_err() {
        let _ = child.kill();
        panic!("add held answers.lock before or during the captures");
    }
    // While answers.lock is still held, write a request for the same PR, then release the lock.
    fs::create_dir_all(&usual).unwrap();
    fs::write(usual.join("decision.json"), r#"{"revision":0,"verdict":"changes","requests":["Bigger"],"repo":"acme/my_app"}"#).unwrap();
    drop(lock);

    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success(), "add must refuse after seeing the unread request");
    assert!(String::from_utf8_lossy(&out.stderr).contains("has a request you haven't read"));
    assert_eq!(home.reply("acme/my_app"), "changes\nBigger");
}

#[test]
fn a_request_in_other_capitals_during_the_captures_stops_add() {
    let home = Home(std::env::temp_dir().join(format!("twoup-add-case-{}", std::process::id())));
    let asked = home.0.join("inbox/Acme_App-5");
    fs::create_dir_all(&home.0).unwrap();
    fs::write(home.0.join("page.html"), "<p>Pay</p>").unwrap();
    // While `add` takes captures for `acme/app`, the window saves a request for `Acme/App`.
    let browser = format!(
        r#"#!/bin/sh
for a; do case $a in --screenshot=*) cp '{}/assets/icon/twoup.png' "${{a#--screenshot=}}" ;; esac; done
mkdir -p '{}'
echo '{{"revision":0,"verdict":"changes","requests":["Bigger"],"repo":"Acme/App"}}' >'{}/decision.json'
"#,
        env!("CARGO_MANIFEST_DIR"),
        asked.display(),
        asked.display()
    );
    fs::write(home.0.join("browser"), browser).unwrap();
    fs::set_permissions(home.0.join("browser"), fs::Permissions::from_mode(0o755)).unwrap();

    let page = home.0.join("page.html");
    let added = home.twoup(&["add", "--repo", "acme/app", "--pr", "5", "--title", "T", "--after", page.to_str().unwrap()]);
    assert!(
        !added.status.success(),
        "add must refuse after seeing the unread request (stdout: {}, stderr: {})",
        String::from_utf8_lossy(&added.stdout),
        String::from_utf8_lossy(&added.stderr)
    );
    assert!(
        String::from_utf8_lossy(&added.stderr).contains("has a request you haven't read"),
        "stderr: {}",
        String::from_utf8_lossy(&added.stderr)
    );
    let lower = home.twoup(&["reply", "--repo", "acme/app", "--pr", "5"]);
    let upper = home.twoup(&["reply", "--repo", "Acme/App", "--pr", "5"]);
    assert!(lower.status.success(), "reply acme/app failed: {}", String::from_utf8_lossy(&lower.stderr));
    assert!(upper.status.success(), "reply Acme/App failed: {}", String::from_utf8_lossy(&upper.stderr));
    assert_eq!(String::from_utf8(lower.stdout).unwrap().trim_end(), "changes\nBigger");
    assert_eq!(String::from_utf8(upper.stdout).unwrap().trim_end(), "changes\nBigger");
    // No story was written when `add` refused.
    let stories: Vec<_> = fs::read_dir(home.0.join("inbox")).unwrap().flatten().filter(|e| e.path().join("story.json").is_file()).collect();
    assert!(stories.is_empty(), "add must not save story.json when refusing");
    // Once read with `reply`, sending evidence succeeds in the same folder without splitting it.
    let retry = home.twoup(&["add", "--repo", "acme/app", "--pr", "5", "--title", "T", "--metric", "Load,2,1,ms"]);
    assert!(retry.status.success(), "retry add failed: {}", String::from_utf8_lossy(&retry.stderr));
    let dirs: Vec<_> = fs::read_dir(home.0.join("inbox")).unwrap().flatten().filter(|e| e.path().is_dir()).collect();
    assert_eq!(dirs.len(), 1, "one folder for both spellings");
    assert_eq!((home.reply("acme/app"), home.reply("Acme/App")), ("waiting".into(), "waiting".into()));
}

#[test]
fn a_request_in_other_capitals_stops_add_with_a_short_name() {
    let home = Home(std::env::temp_dir().join(format!("twoup-add-short-case-{}", std::process::id())));
    let asked = home.0.join("inbox/Acme_App-5");
    fs::create_dir_all(&home.0).unwrap();
    fs::write(home.0.join("page.html"), "<p>Pay</p>").unwrap();
    // While `add --repo app` captures, the window saves a request for `Acme/App`.
    let browser = format!(
        r#"#!/bin/sh
for a; do case $a in --screenshot=*) cp '{}/assets/icon/twoup.png' "${{a#--screenshot=}}" ;; esac; done
mkdir -p '{}'
echo '{{"revision":0,"verdict":"changes","requests":["Bigger"],"repo":"Acme/App"}}' >'{}/decision.json'
"#,
        env!("CARGO_MANIFEST_DIR"),
        asked.display(),
        asked.display()
    );
    fs::write(home.0.join("browser"), browser).unwrap();
    fs::set_permissions(home.0.join("browser"), fs::Permissions::from_mode(0o755)).unwrap();

    let page = home.0.join("page.html");
    let added = home.twoup(&["add", "--repo", "app", "--pr", "5", "--title", "T", "--after", page.to_str().unwrap()]);
    assert!(!added.status.success(), "add --repo app must refuse after seeing the unread request");
    assert!(String::from_utf8_lossy(&added.stderr).contains("has a request you haven't read"));
    for repo in ["app", "App", "acme/app", "Acme/App"] {
        let out = home.twoup(&["reply", "--repo", repo, "--pr", "5"]);
        assert!(out.status.success(), "reply {repo} failed: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim_end(), "changes\nBigger", "{repo}");
    }
}

#[test]
fn an_approval_in_other_capitals_during_the_captures_keeps_one_folder() {
    let home = Home(std::env::temp_dir().join(format!("twoup-add-approve-case-{}", std::process::id())));
    let asked = home.0.join("inbox/Acme_App-5");
    fs::create_dir_all(&home.0).unwrap();
    fs::write(home.0.join("page.html"), "<p>Pay</p>").unwrap();
    // An approval (not a request for changes) arrives in `Acme_App-5` while `add --repo acme/app` captures.
    let browser = format!(
        r#"#!/bin/sh
for a; do case $a in --screenshot=*) cp '{}/assets/icon/twoup.png' "${{a#--screenshot=}}" ;; esac; done
mkdir -p '{}'
echo '{{"revision":0,"verdict":"approved","requests":[],"repo":"Acme/App"}}' >'{}/decision.json'
"#,
        env!("CARGO_MANIFEST_DIR"),
        asked.display(),
        asked.display()
    );
    fs::write(home.0.join("browser"), browser).unwrap();
    fs::set_permissions(home.0.join("browser"), fs::Permissions::from_mode(0o755)).unwrap();

    let page = home.0.join("page.html");
    let added = home.twoup(&["add", "--repo", "acme/app", "--pr", "5", "--title", "T", "--after", page.to_str().unwrap()]);
    assert!(added.status.success(), "add failed: {}", String::from_utf8_lossy(&added.stderr));
    let dirs: Vec<_> = fs::read_dir(home.0.join("inbox")).unwrap().flatten().filter(|e| e.path().is_dir()).collect();
    assert_eq!(dirs.len(), 1, "captures moved into the existing folder without leaving a duplicate");
    assert!(dirs[0].path().join("story.json").is_file() && dirs[0].path().join("after-1.png").is_file());
    assert_eq!((home.reply("acme/app"), home.reply("Acme/App")), ("waiting".into(), "waiting".into()));
}

#[test]
fn ambiguous_requests_during_captures_stop_short_name_add() {
    let home = Home(std::env::temp_dir().join(format!("twoup-add-ambig-{}", std::process::id())));
    let a = home.0.join("inbox/acme_app-5");
    let b = home.0.join("inbox/other_app-5");
    fs::create_dir_all(&home.0).unwrap();
    fs::write(home.0.join("page.html"), "<p>Pay</p>").unwrap();
    // While `add --repo app` captures, two repos with the same short name get rev-0 requests.
    let browser = format!(
        r#"#!/bin/sh
for a; do case $a in --screenshot=*) cp '{}/assets/icon/twoup.png' "${{a#--screenshot=}}" ;; esac; done
mkdir -p '{}' '{}'
echo '{{"revision":0,"verdict":"changes","requests":["A"],"repo":"acme/app"}}' >'{}/decision.json'
echo '{{"revision":0,"verdict":"changes","requests":["B"],"repo":"other/app"}}' >'{}/decision.json'
"#,
        env!("CARGO_MANIFEST_DIR"),
        a.display(),
        b.display(),
        a.display(),
        b.display()
    );
    fs::write(home.0.join("browser"), browser).unwrap();
    fs::set_permissions(home.0.join("browser"), fs::Permissions::from_mode(0o755)).unwrap();

    let page = home.0.join("page.html");
    let added = home.twoup(&["add", "--repo", "app", "--pr", "5", "--title", "T", "--after", page.to_str().unwrap()]);
    assert!(!added.status.success(), "ambiguous add must fail");
    let stderr = String::from_utf8_lossy(&added.stderr);
    assert!(stderr.contains("acme/app") && stderr.contains("other/app"), "stderr: {stderr}");
    assert!(!home.0.join("inbox/app-5").exists(), "temp short folder must be cleaned up");
}

#[test]
fn two_adds_with_full_and_short_names_at_once_leave_one_story() {
    let home = Home(std::env::temp_dir().join(format!("twoup-add-pair-{}", std::process::id())));
    let inbox = home.0.join("inbox");
    fs::create_dir_all(&inbox).unwrap();
    let spawn = |repo: &str, after_metric: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_twoup"));
        c.args(["add", "--repo", repo, "--pr", "5", "--title", "T", "--metric", after_metric]);
        c.env("TWOUP_DIR", &inbox).env("TWOUP_GH", "off").env("TWOUP_T3", "off").env("HOME", &home.0).current_dir(&home.0);
        c.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        c.spawn().unwrap()
    };
    let a = spawn("acme/app", "Load,10,5,ms");
    let b = spawn("app", "Load,10,3,ms");
    let oa = a.wait_with_output().unwrap();
    let ob = b.wait_with_output().unwrap();
    assert!(oa.status.success(), "acme/app failed: {}", String::from_utf8_lossy(&oa.stderr));
    assert!(ob.status.success(), "app failed: {}", String::from_utf8_lossy(&ob.stderr));
    let stories: Vec<_> = fs::read_dir(&inbox).unwrap().flatten().filter(|e| e.path().join("story.json").is_file()).collect();
    assert_eq!(stories.len(), 1, "must leave a single story folder");
    let raw = fs::read_to_string(stories[0].path().join("story.json")).unwrap();
    assert!(raw.contains("\"revision\": 2"), "second add must become revision 2: {raw}");
}
