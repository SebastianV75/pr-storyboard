use super::*;
use std::env;
use std::os::unix::fs::{PermissionsExt, symlink};

/// A repository of its own, removed at the end.
struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Repo {
        let d = env::temp_dir().join(format!("twoup-setup-{}-{name}", std::process::id()));
        fs::create_dir_all(d.join("src")).unwrap();
        let done = Command::new("git").arg("-C").arg(&d).args(["init", "-q"]).status().unwrap();
        assert!(done.success());
        Repo(d.canonicalize().unwrap())
    }

    fn set(&self, name: &str, s: &str) {
        fs::write(self.0.join(name), s).unwrap();
    }

    fn get(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }

    fn has(&self, name: &str) -> bool {
        self.0.join(name).exists()
    }

    /// From a folder inside, answering `yes` to what is asked.
    fn run(&self, args: &str, yes: Option<bool>) -> (Result<(i32, String), String>, String) {
        let args: Vec<String> = args.split_whitespace().map(str::to_owned).collect();
        let mut shown = String::new();
        let out = run(&args, &self.0.join("src"), &mut |s| {
            shown = s.into();
            yes
        });
        (out, shown)
    }

    fn yes(&self, args: &str) -> String {
        let (code, said) = self.run(args, Some(true)).0.unwrap();
        assert_eq!(code, 0, "{said}");
        said
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn it_shows_what_it_writes_and_waits_for_a_yes() {
    let r = Repo::new("shows");
    let (out, shown) = r.run("", Some(false));
    assert_eq!(out.unwrap(), (2, "Nothing was written.".into()));
    assert!(shown.contains("New file AGENTS.md") && shown.contains("+ ## Show visual changes in Twoup") && !r.has("AGENTS.md"));
    // With nobody to ask, it says how to go on.
    let (code, said) = r.run("", None).0.unwrap();
    assert!(code == 2 && said.contains("--yes") && said.contains("+ ## Show") && !r.has("AGENTS.md"));
    let (out, shown) = r.run("--yes", None);
    assert!(out.unwrap().1.starts_with("Connected.") && shown.contains("New file"));
    assert!(r.get("AGENTS.md").contains(GUIDE));
}

#[test]
fn again_changes_nothing_and_an_older_text_is_replaced() {
    let r = Repo::new("again");
    r.set("AGENTS.md", "# Rules\n\nBe kind.\n");
    r.yes("");
    let once = r.get("AGENTS.md");
    assert!(once.starts_with("# Rules\n\nBe kind.\n\n<!-- twoup:start"));
    let (out, shown) = r.run("", Some(true));
    assert!(out.unwrap().1.starts_with("Already connected") && shown.is_empty());
    assert_eq!(r.get("AGENTS.md"), once);

    // From an older version, with more written under it since.
    r.set("AGENTS.md", "# Rules\n\n<!-- twoup:start v0 -->\nOld words\n<!-- twoup:end -->\n\n## Tests\nRun them.\n");
    let (_, shown) = r.run("", Some(true));
    assert!(shown.contains("- Old words") && !shown.contains("Run them") && shown.contains("from line 3"), "{shown}");
    let now = r.get("AGENTS.md");
    assert!(now.starts_with("# Rules\n\n<!--") && now.ends_with("-->\n\n## Tests\nRun them.\n") && !now.contains("Old words"));
    assert_eq!(now.matches(GUIDE).count(), 1);
    // What stays is not shown as if it went.
    r.set("AGENTS.md", &now.replace("2. Send it", "2. Sent it"));
    let (_, shown) = r.run("", Some(true));
    assert_eq!(shown.lines().filter(|l| l.starts_with(['-', '+'])).count(), 2, "{shown}");
    // Something added with `>>` where the last line had no end.
    r.set("AGENTS.md", "One");
    r.yes("");
    r.set("AGENTS.md", &(r.get("AGENTS.md") + "Two\n"));
    assert!(r.yes("").starts_with("Already connected"));
    r.yes("--undo");
    assert_eq!(r.get("AGENTS.md"), "One\nTwo\n");
}

#[test]
fn taking_it_out_leaves_the_file_as_it_was() {
    let r = Repo::new("undo");
    for was in ["# Rules\n\nBe kind.\n", "# Rules", "a\r\nb\r\n", "a\r\nb", "ends in space\n\n\n", "\n"] {
        r.set("AGENTS.md", was);
        r.yes("");
        let now = r.get("AGENTS.md");
        assert!(now.starts_with(was) && now.contains(HEADING), "{was:?}");
        assert_eq!(now.contains("\r\n"), was.contains("\r\n"));
        assert_eq!(now.matches('\n').count() == now.matches("\r\n").count(), was.contains("\r\n"), "one way to end lines");
        r.yes("");
        assert_eq!(r.get("AGENTS.md"), now);
        assert!(r.yes("--undo").starts_with("Disconnected."));
        assert_eq!(r.get("AGENTS.md"), was);
        assert!(r.yes("--undo").starts_with("Nothing to take out"));
    }
    // One it made goes away with it.
    fs::remove_file(r.0.join("AGENTS.md")).unwrap();
    r.yes("");
    r.yes("--undo");
    assert!(!r.has("AGENTS.md"));
}

#[test]
fn what_was_pasted_by_hand_is_taken_over_unless_it_was_changed() {
    let r = Repo::new("pasted");
    r.set("AGENTS.md", &format!("# Rules\n{GUIDE}\n## Tests\n"));
    r.yes("");
    let now = r.get("AGENTS.md");
    assert!(now.matches(HEADING).count() == 1 && now.starts_with("# Rules\n<!-- twoup:start") && now.ends_with("<!-- twoup:end -->\n## Tests\n"));
    r.yes("--undo");
    assert_eq!(r.get("AGENTS.md"), "# Rules\n## Tests\n");

    let mine = format!("{HEADING}\n\nOnly for the shop.\n");
    r.set("AGENTS.md", &mine);
    assert!(r.run("", Some(true)).0.unwrap_err().contains("changed by hand"));
    r.set("AGENTS.md", "<!-- twoup:start -->\nno end\n");
    assert!(r.run("", Some(true)).0.unwrap_err().contains("out of place"));
    assert!(r.run("--undo", Some(true)).0.is_err());
    assert_eq!(r.get("AGENTS.md"), "<!-- twoup:start -->\nno end\n");
}

#[test]
fn it_writes_in_the_files_that_are_read() {
    let r = Repo::new("files");
    r.set("CLAUDE.md", "Hi\n");
    r.yes("");
    assert!(r.get("CLAUDE.md").contains(GUIDE) && !r.has("AGENTS.md"));
    r.set("AGENTS.md", "Hi\n");
    assert!(r.yes("").contains("Changed AGENTS.md."), "the other one is up to date");
    r.yes("--undo");
    assert_eq!((r.get("AGENTS.md"), r.get("CLAUDE.md")), ("Hi\n".into(), "Hi\n".into()));

    // One that brings in the other, or is the other, needs nothing.
    r.set("CLAUDE.md", "@AGENTS.md\n");
    r.yes("");
    assert!(r.get("AGENTS.md").contains(GUIDE) && r.get("CLAUDE.md") == "@AGENTS.md\n");
    r.yes("--undo");
    fs::remove_file(r.0.join("CLAUDE.md")).unwrap();
    symlink("AGENTS.md", r.0.join("CLAUDE.md")).unwrap();
    r.yes("");
    assert_eq!(r.get("AGENTS.md").matches(HEADING).count(), 1);
    assert!(r.0.join("CLAUDE.md").symlink_metadata().unwrap().is_symlink());
    r.yes("--file GEMINI.md");
    assert!(r.get("GEMINI.md").contains(GUIDE));
}

#[test]
fn what_it_should_not_touch_is_left_alone() {
    let (r, other) = (Repo::new("safe"), Repo::new("other"));
    other.set("AGENTS.md", "For everything\n");
    symlink(other.0.join("AGENTS.md"), r.0.join("AGENTS.md")).unwrap();
    assert!(r.run("--yes", None).0.unwrap_err().contains("outside this project"));
    assert_eq!(other.get("AGENTS.md"), "For everything\n");
    fs::remove_file(r.0.join("AGENTS.md")).unwrap();

    fs::write(r.0.join("AGENTS.md"), [0xff, 0xfe, 0]).unwrap();
    assert!(r.run("--yes", None).0.unwrap_err().contains("UTF-8"));
    assert_eq!(fs::read(r.0.join("AGENTS.md")).unwrap(), [0xff, 0xfe, 0]);

    // Somebody else writes while the person reads.
    r.set("AGENTS.md", "One\n");
    fs::set_permissions(r.0.join("AGENTS.md"), fs::Permissions::from_mode(0o640)).unwrap();
    let path = r.0.join("AGENTS.md");
    let out = run(&[], &r.0, &mut |_| {
        fs::write(&path, "Two\n").unwrap();
        Some(true)
    });
    assert!(out.unwrap_err().contains("changed meanwhile"));
    assert_eq!(r.get("AGENTS.md"), "Two\n");
    r.yes("");
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640);
    assert_eq!(fs::read_dir(&r.0).unwrap().count(), 3, "nothing is left behind");

    for bad in ["--file ../AGENTS.md", "--file", "--nope", "a b"] {
        assert!(r.run(bad, Some(true)).0.is_err(), "{bad}");
    }
    let nowhere = env::temp_dir().canonicalize().unwrap();
    assert!(run(&[], &nowhere, &mut |_| Some(true)).unwrap_err().contains("not in a git repository"));
}
