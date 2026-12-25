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
fn real_binary_in_git_repo_links_short_and_full_names() {
    let home = Home(std::env::temp_dir().join(format!("twoup-add-git-{}", std::process::id())));
    let inbox = home.0.join("inbox");
    let repo_dir = home.0.join("checkout");
    fs::create_dir_all(&inbox).unwrap();
    fs::create_dir_all(&repo_dir).unwrap();
    for args in [&["init", "-q"][..], &["remote", "add", "origin", "git@github.com:acme/app.git"]] {
        assert!(Command::new("git").arg("-C").arg(&repo_dir).args(args).status().unwrap().success());
    }
    let run_in = |cwd: &std::path::Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twoup"))
            .args(args)
            .env("TWOUP_DIR", &inbox)
            .env("TWOUP_GH", "off")
            .env("TWOUP_T3", "off")
            .env("HOME", &home.0)
            .current_dir(cwd)
            .output()
            .unwrap()
    };

    // New story sent with short name inside git repo saves under full name `acme/app`.
    let out = run_in(&repo_dir, &["add", "--repo", "app", "--pr", "5", "--title", "T", "--metric", "Load,2,1,ms"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("Added acme/app #5, revision 1."));
    assert!(inbox.join("acme_app-5/story.json").is_file() && !inbox.join("app-5").exists());

    // Unread request on `acme/app` blocks `add --repo app`, reaches `reply --repo app`, and allows rev 2 after read.
    fs::write(inbox.join("acme_app-5/decision.json"), r#"{"revision":1,"verdict":"changes","requests":["Fix it"]}"#).unwrap();
    let blocked = run_in(&repo_dir, &["add", "--repo", "app", "--pr", "5", "--title", "T", "--metric", "Load,2,0.5,ms"]);
    assert!(!blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("has a request you haven't read"));
    let replied = run_in(&repo_dir, &["reply", "--repo", "app", "--pr", "5"]);
    assert!(replied.status.success());
    assert_eq!(String::from_utf8_lossy(&replied.stdout).trim_end(), "changes\nFix it");

    // Concurrent `add --repo acme/app` and `add --repo app` in the git repo leave one story at rev 3.
    let spawn = |repo: &str, metric: &str| {
        Command::new(env!("CARGO_BIN_EXE_twoup"))
            .args(["add", "--repo", repo, "--pr", "5", "--title", "T", "--metric", metric])
            .env("TWOUP_DIR", &inbox)
            .env("TWOUP_GH", "off")
            .env("TWOUP_T3", "off")
            .env("HOME", &home.0)
            .current_dir(&repo_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let (a, b) = (spawn("acme/app", "Load,10,5,ms"), spawn("app", "Load,10,3,ms"));
    let (oa, ob) = (a.wait_with_output().unwrap(), b.wait_with_output().unwrap());
    assert!(oa.status.success(), "acme/app: {}", String::from_utf8_lossy(&oa.stderr));
    assert!(ob.status.success(), "app: {}", String::from_utf8_lossy(&ob.stderr));
    let stories: Vec<_> = fs::read_dir(&inbox).unwrap().flatten().filter(|e| e.path().join("story.json").is_file()).collect();
    assert_eq!(stories.len(), 1, "must leave one story folder");
    let raw = fs::read_to_string(stories[0].path().join("story.json")).unwrap();
    assert!(raw.contains("\"revision\": 3"), "expected revision 3: {raw}");

    // Without proof (outside the git repo, in separate folders), `add --repo app` for another PR with an unread
    // `beta/app` request writes to `app-6`, keeps `beta/app` untouched, and emits the stderr note.
    let beta_dir = home.0.join("beta_work");
    let other_dir = home.0.join("other_work");
    fs::create_dir_all(&beta_dir).unwrap();
    fs::create_dir_all(&other_dir).unwrap();
    let beta = run_in(&beta_dir, &["add", "--repo", "beta/app", "--pr", "6", "--title", "B", "--metric", "Load,2,1,ms"]);
    assert!(beta.status.success());
    fs::write(inbox.join("beta_app-6/decision.json"), r#"{"revision":1,"verdict":"changes","requests":["Beta ask"]}"#).unwrap();
    let short_add = run_in(&other_dir, &["add", "--repo", "app", "--pr", "6", "--title", "S", "--metric", "Load,2,1,ms"]);
    assert!(short_add.status.success());
    assert!(String::from_utf8_lossy(&short_add.stdout).contains("Added app #6, revision 1."));
    let note = String::from_utf8_lossy(&short_add.stderr);
    assert!(note.contains("beta/app #6") && note.contains("twoup reply --repo beta/app --pr 6"), "stderr: {note}");
    assert!(!inbox.join("beta_app-6/wake.json").exists(), "beta/app request must remain unread");
}

#[test]
fn name_change_during_captures_aborts_without_losing_unread_request() {
    let home = Home(std::env::temp_dir().join(format!("twoup-add-changed-{}", std::process::id())));
    let inbox = home.0.join("inbox");
    fs::create_dir_all(&inbox).unwrap();
    fs::write(home.0.join("page.html"), "<p>Pay</p>").unwrap();
    // Seed `app-5` proven to be `acme/app` via `there.json`.
    let first = home.twoup(&["add", "--repo", "app", "--pr", "5", "--title", "First", "--metric", "Load,2,1,ms"]);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    let short_dir = inbox.join("app-5");
    fs::write(short_dir.join("there.json"), r#"{"repo":"acme/app","state":"Open","since":1}"#).unwrap();
    let full_dir = inbox.join("acme_app-5");
    // While `add --repo acme/app` takes captures (started on `app-5`), an unread request lands in `app-5`
    // AND `acme_app-5/story.json` appears so re-resolving gives a different name (`acme/app`).
    let browser = format!(
        r#"#!/bin/sh
for a; do case $a in --screenshot=*) cp '{}/assets/icon/twoup.png' "${{a#--screenshot=}}" ;; esac; done
echo '{{"revision":1,"verdict":"changes","requests":["Keep this"]}}' >'{}/decision.json'
mkdir -p '{}'
echo '{{"repo":"acme/app","pr":5,"title":"Other","ask":"","agent":"a","revision":1,"added":1,"before":null,"after":null,"regions":[],"named":false,"metrics":[{{"name":"Load","before":2.0,"after":1.0,"unit":"ms","up":false}}]}}' >'{}/story.json'
"#,
        env!("CARGO_MANIFEST_DIR"),
        short_dir.display(),
        full_dir.display(),
        full_dir.display()
    );
    fs::write(home.0.join("browser"), browser).unwrap();
    fs::set_permissions(home.0.join("browser"), fs::Permissions::from_mode(0o755)).unwrap();

    let page = home.0.join("page.html");
    let added = home.twoup(&["add", "--repo", "acme/app", "--pr", "5", "--title", "Second", "--after", page.to_str().unwrap()]);
    assert!(!added.status.success(), "must abort when resolved name changes during captures");
    assert!(!short_dir.join("after-2.png").exists(), "new capture must be cleaned up");
    let raw = fs::read_to_string(short_dir.join("story.json")).unwrap();
    assert!(raw.contains("\"revision\": 1"), "original story must not be overwritten: {raw}");
    assert_eq!(home.reply("app"), "changes\nKeep this");
}

#[test]
fn ambiguous_requests_during_captures_stop_short_name_add() {
    let home = Home(std::env::temp_dir().join(format!("twoup-add-ambig-{}", std::process::id())));
    let a = home.0.join("inbox/acme_app-5");
    let b = home.0.join("inbox/other_app-5");
    fs::create_dir_all(&home.0).unwrap();
    fs::write(home.0.join("page.html"), "<p>Pay</p>").unwrap();
    // While `add --repo app` captures without proof, two repos with the same short name get rev-0 requests.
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
