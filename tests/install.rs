//! `scripts/install.sh`, run as in an unpacked release, with a throwaway home.
#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const INSTALLED: [&str; 3] = [
    ".local/bin/twoup",
    ".local/share/applications/dev.sebasval.twoup.desktop",
    ".local/share/icons/hicolor/scalable/apps/dev.sebasval.twoup.svg",
];

/// A folder with the release in `release/` and an empty home in `home/`.
struct Download(PathBuf);

impl Download {
    fn new(name: &str) -> Download {
        let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("install-{}-{name}", std::process::id()));
        fs::create_dir_all(d.join("release")).unwrap();
        fs::create_dir_all(d.join("home")).unwrap();
        fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/install.sh"), d.join("release/install.sh")).unwrap();
        fs::write(d.join("release/twoup"), "#!/bin/sh\n").unwrap();
        fs::set_permissions(d.join("release/twoup"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(d.join("release/twoup.svg"), "<svg/>").unwrap();
        Download(d)
    }

    fn install(&self, args: &[&str]) -> Output {
        // Through bash, so a script just copied is never "text file busy".
        Command::new("bash")
            .arg(self.0.join("release/install.sh"))
            .args(args)
            .env("HOME", self.0.join("home"))
            .env_remove("XDG_BIN_HOME")
            .env_remove("XDG_DATA_HOME")
            .output()
            .unwrap()
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    fn installed(&self) -> usize {
        INSTALLED.iter().filter(|f| self.home().join(f).exists()).count()
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn help_prints_the_usage_and_writes_nothing() {
    let d = Download::new("help");
    for flag in ["--help", "-h"] {
        let out = d.install(&[flag]);
        assert!(out.status.success(), "{flag}: {}", text(&out.stderr));
        assert!(text(&out.stdout).contains("--uninstall"), "{flag}");
        assert_eq!(fs::read_dir(d.home()).unwrap().count(), 0, "{flag} wrote in the home");
    }
}

#[test]
fn unknown_arguments_fail_and_change_nothing() {
    let d = Download::new("unknown");
    let bad: [&[&str]; 4] = [&["--halp"], &[""], &["--help", "extra"], &["--uninstall", "--dry-run"]];
    for args in bad {
        let out = d.install(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(text(&out.stderr).contains("unknown arguments"), "{args:?}");
        assert_eq!(fs::read_dir(d.home()).unwrap().count(), 0, "{args:?} wrote in the home");
    }
    assert!(d.install(&[]).status.success());
    assert_eq!(d.install(&["--uninstall", "--dry-run"]).status.code(), Some(1));
    assert_eq!(d.installed(), 3);
}

#[test]
fn installs_without_arguments_and_uninstalls() {
    let d = Download::new("install");
    let out = d.install(&[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(d.installed(), 3);
    assert!(d.install(&["--uninstall"]).status.success());
    assert_eq!(d.installed(), 0);
}
