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
