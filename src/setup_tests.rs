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

/// Changes words of the guide, which have to be in it.
fn swap(s: &str, from: &str, to: &str) -> String {
    assert!(s.contains(from), "the guide no longer says {from:?}");
    s.replace(from, to)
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
    r.set("AGENTS.md", &swap(&now, "2. twoup reply", "2. twoup answer"));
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
    assert!(r.run("", Some(true)).0.unwrap_err().contains("not the one of this version"));
    r.set("AGENTS.md", "<!-- twoup:start -->\nno end\n");
    assert!(r.run("", Some(true)).0.unwrap_err().contains("out of place"));
    assert!(r.run("--undo", Some(true)).0.is_err());
    assert_eq!(r.get("AGENTS.md"), "<!-- twoup:start -->\nno end\n");
}

#[test]
fn the_text_of_an_older_version_is_replaced_and_can_be_taken_out() {
    let r = Repo::new("older");
    for guide in OLDER {
        assert_ne!(guide.trim_end(), GUIDE);
        for end in ["\n", "\r\n"] {
            let guide = guide.replace('\n', end);
            let without = format!("# Rules{end}## Tests{end}");
            // As setup wrote it, and as somebody pasted it.
            for was in [format!("# Rules{end}{START}{end}{guide}{END}{end}## Tests{end}"), format!("# Rules{end}{guide}## Tests{end}")] {
                r.set("AGENTS.md", &was);
                assert!(r.yes("").starts_with("Connected."));
                let now = r.get("AGENTS.md").replace("\r\n", "\n");
                assert_eq!(now, format!("# Rules\n{START}\n{GUIDE}\n{END}\n## Tests\n"));
                r.yes("--undo");
                assert_eq!(r.get("AGENTS.md"), without);
            }
            // Taken out without updating it first.
            r.set("AGENTS.md", &format!("# Rules{end}{START}{end}{guide}{END}{end}## Tests{end}"));
            r.yes("--undo");
            assert_eq!(r.get("AGENTS.md"), without);
        }
    }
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

#[test]
fn an_example_in_a_block_of_code_is_not_its_part() {
    let r = Repo::new("code");
    let example = format!("# Docs\n\n```md\n{START}\n{GUIDE}\n{END}\n```\n\n~~~\n<!-- twoup:start\n~~~\n");
    r.set("AGENTS.md", &example);
    assert!(r.yes("--undo").starts_with("Nothing to take out"));
    r.yes("");
    assert!(r.get("AGENTS.md").starts_with(&example));
    assert!(r.yes("").starts_with("Already connected"));
    r.yes("--undo");
    assert_eq!(r.get("AGENTS.md"), example);

    // A block that never ends doesn't hide what is written after it.
    r.set("AGENTS.md", "```\nforgot\n");
    r.yes("");
    assert!(r.yes("").starts_with("Already connected"));
    r.yes("--undo");
    assert_eq!(r.get("AGENTS.md"), "```\nforgot\n");
}

#[test]
fn a_file_that_was_empty_is_not_deleted() {
    let r = Repo::new("empty");
    r.set("AGENTS.md", "");
    assert!(r.yes("--undo").starts_with("Nothing to take out"));
    assert!(r.has("AGENTS.md"));
    r.yes("");
    r.yes("--undo");
    assert_eq!(r.get("AGENTS.md"), "");
    // Nor one that another is a link to.
    fs::remove_file(r.0.join("AGENTS.md")).unwrap();
    r.yes("");
    symlink("AGENTS.md", r.0.join("CLAUDE.md")).unwrap();
    r.yes("--undo");
    assert_eq!(r.get("CLAUDE.md"), "");
}

#[test]
fn undo_finds_every_file_and_says_where_it_looked() {
    let r = Repo::new("everywhere");
    r.yes("--file GEMINI.md");
    let said = r.yes("--undo");
    assert!(said.contains("AGENTS.md or CLAUDE.md") && said.contains("--file"), "{said}");
    assert!(r.yes("--undo --file GEMINI.md").starts_with("Disconnected"));

    // Claude's file was connected before it started to bring in the other.
    r.set("CLAUDE.md", "Hi\n");
    r.yes("");
    let old = r.get("CLAUDE.md");
    let both = format!("See @AGENTS.md for rules.\n{old}");
    r.set("AGENTS.md", "Rules\n");
    r.set("CLAUDE.md", &both);
    r.yes("");
    assert_eq!((r.get("CLAUDE.md").as_str(), r.get("AGENTS.md").matches(GUIDE).count()), ("See @AGENTS.md for rules.\nHi\n", 1));
    r.set("CLAUDE.md", &both);
    r.yes("--undo");
    assert_eq!((r.get("AGENTS.md"), r.get("CLAUDE.md")), ("Rules\n".into(), "See @AGENTS.md for rules.\nHi\n".into()));

    let r = Repo::new("dot-claude");
    fs::create_dir(r.0.join(".claude")).unwrap();
    r.set(".claude/CLAUDE.md", "Hi\n");
    r.yes("");
    assert!(r.get(".claude/CLAUDE.md").contains(GUIDE) && !r.has("AGENTS.md"));
}

#[test]
fn every_copy_pasted_by_hand_becomes_one() {
    let r = Repo::new("copies");
    for end in ["\n", "\r\n"] {
        let guide = format!("{GUIDE}\n").replace('\n', end);
        r.set("AGENTS.md", &format!("# Rules{end}{guide}{guide}## Tests{end}{guide}"));
        r.yes("");
        let now = r.get("AGENTS.md");
        assert_eq!((now.matches(HEADING).count(), now.contains("\r\n")), (1, end == "\r\n"));
        // One more, after it was connected.
        r.set("AGENTS.md", &(now.clone() + &guide));
        r.yes("");
        assert_eq!(r.get("AGENTS.md"), now);
        r.yes("--undo");
        assert_eq!(r.get("AGENTS.md"), format!("# Rules{end}## Tests{end}"));
    }
    // Under another kind of heading it is not the same text.
    let other = format!("#{GUIDE}\n");
    r.set("AGENTS.md", &other);
    r.yes("");
    assert!(r.yes("").starts_with("Already connected"));
    r.yes("--undo");
    assert_eq!(r.get("AGENTS.md"), other);
}

#[test]
fn what_is_shown_is_all_that_changes_and_cannot_hide() {
    let r = Repo::new("honest");
    r.set("AGENTS.md", "One\n");
    r.yes("");
    let good = r.get("AGENTS.md");
    r.set("AGENTS.md", &swap(&good, "--wait 600\n", "--wait 600\r\n"));
    let (_, shown) = r.run("", Some(true));
    let signs = |s: &str| s.lines().filter(|l| l.starts_with(['-', '+'])).count();
    assert!(signs(&shown) == 2 && shown.contains("--wait 600\\r"), "{shown}");
    assert_eq!(r.get("AGENTS.md"), good);
    r.set("AGENTS.md", &swap(&good, "by itself.\n", "by itself.  \n"));
    assert_eq!(signs(&r.run("", Some(false)).1), 2);

    r.set("AGENTS.md", &swap(&good, "2. twoup reply", "\u{1b}[2K\u{1b}[1A\u{202e}2. twoup reply"));
    let (_, shown) = r.run("", Some(false));
    assert!(!shown.contains(['\u{1b}', '\u{202e}']) && shown.contains("- \\u{1b}[2K"), "{shown}");
}

#[test]
fn it_asks_git_about_this_folder_and_respects_a_read_only_file() {
    let r = Repo::new("git");
    let c = git(&r.0);
    for v in ["GIT_DIR", "GIT_WORK_TREE"] {
        assert!(c.get_envs().any(|(k, to)| k == v && to.is_none()), "{v}");
    }
    r.set("AGENTS.md", "One\n");
    fs::set_permissions(r.0.join("AGENTS.md"), fs::Permissions::from_mode(0o444)).unwrap();
    assert!(r.run("--yes", None).0.unwrap_err().contains("read-only"));
    assert_eq!(r.get("AGENTS.md"), "One\n");
}

#[test]
fn a_file_that_cannot_be_read_does_not_stop_the_undo_of_another() {
    let r = Repo::new("skips");
    r.set("AGENTS.md", "One\n");
    symlink("nowhere", r.0.join("CLAUDE.md")).unwrap();
    r.yes("");
    assert!(r.run("--undo", Some(false)).1.contains("\n\nLeft alone: CLAUDE.md"), "it says so before asking");
    let said = r.yes("--undo");
    assert!(said.starts_with("Disconnected. Changed AGENTS.md.") && said.contains("Left alone: CLAUDE.md"), "{said}");
    assert_eq!(r.get("AGENTS.md"), "One\n");
    assert!(r.run("--undo --file CLAUDE.md", Some(true)).0.is_err());
    assert!(r.run("--undo", Some(true)).0.unwrap_err().contains("isn't there"), "it can't say there is nothing left");

    // Nor connecting one that another, out of the project, brings in.
    let other = Repo::new("skips-other");
    other.set("mine.md", "@AGENTS.md\n");
    fs::remove_file(r.0.join("CLAUDE.md")).unwrap();
    symlink(other.0.join("mine.md"), r.0.join("CLAUDE.md")).unwrap();
    let said = r.yes("");
    assert!(said.starts_with("Connected. Changed AGENTS.md.") && said.contains("outside this project"), "{said}");
    assert_eq!(other.get("mine.md"), "@AGENTS.md\n");
}

#[test]
fn an_import_counts_from_where_the_file_is_and_a_copy_can_be_right_after_the_mark() {
    assert!(brings("@AGENTS.md", "CLAUDE.md") && brings("see @../AGENTS.md.", ".claude/CLAUDE.md"));
    assert!(!brings("@../AGENTS.md", "CLAUDE.md") && !brings("@AGENTS.md", ".claude/CLAUDE.md"));
    let r = Repo::new("glued");
    r.set("AGENTS.md", "One");
    r.yes("");
    r.set("AGENTS.md", &(r.get("AGENTS.md") + GUIDE + "\n"));
    r.yes("");
    assert_eq!(r.get("AGENTS.md").matches(HEADING).count(), 1);
    assert!(r.yes("").starts_with("Already connected"));
}

#[test]
fn a_return_at_the_end_of_the_file_is_not_taken_for_twoups() {
    let r = Repo::new("return");
    r.set("AGENTS.md", "Rules\r");
    r.yes("");
    r.yes("--undo");
    assert_eq!(r.get("AGENTS.md"), "Rules\r");
}

#[test]
fn an_import_shown_as_code_is_not_an_import() {
    for (line, imports) in [
        ("See @AGENTS.md.", true),
        ("Write ` @AGENTS.md ` to import it", false),
        ("Write `` a ` @AGENTS.md `` to import it", false),
        ("Run `make`, then @AGENTS.md", true),
        ("A lone ` and @AGENTS.md", true),
        ("Example `\ntext` @AGENTS.md `other`", true),
        ("Example `\n@AGENTS.md ` in two lines", false),
        ("A lone `\n\n@AGENTS.md and `", true),
        ("- A lone `\n- @AGENTS.md and `", true),
        ("# A lone `\n@AGENTS.md and `", true),
        ("A lone `\n```\ncode\n```\n@AGENTS.md and `", true),
        (r"Use \` @AGENTS.md \` literally", true),
        (r"Use \\` @AGENTS.md ` as code", false),
        (r"Use `\` @AGENTS.md `other`", true),
    ] {
        assert_eq!(brings(line, "CLAUDE.md"), imports, "{line}");
    }
}

#[test]
fn a_file_far_too_long_to_compare_is_still_shown() {
    let (old, new) = (vec!["a"; 20_000], vec!["b"; 20_000]);
    let mut out = Vec::new();
    compare(&old, &new, &mut out);
    assert_eq!((out.len(), out[0], out[39_999]), (40_000, ("- ", "a"), ("+ ", "b")));
}

#[test]
fn a_temporary_file_of_somebody_else_stays() {
    let r = Repo::new("part");
    let part = format!("AGENTS.{PART}-{}", std::process::id());
    r.set(&part, "Not yours");
    assert!(r.run("--yes", None).0.is_err());
    assert_eq!(r.get(&part), "Not yours");
    assert!(!r.has("AGENTS.md"));
}
