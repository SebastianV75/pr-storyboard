//! Where a pull request says it comes from. Nothing here uses the network.

use super::*;
use crate::github::News;
use crate::github::tests::{Fake, Rt, read_pull, row, settled, window, words};
use serde_json::{Value, json};

fn answer(body: &str, issues: Vec<Value>, total: usize) -> String {
    json!({ "data": { "repository": { "pullRequest": { "body": body, "closingIssuesReferences": { "totalCount": total, "nodes": issues } } } } }).to_string()
}

fn one(number: u32, repo: &str, title: &str, body: &str) -> Value {
    json!({ "number": number, "title": title, "bodyText": body, "author": { "login": "ana" }, "repository": { "nameWithOwner": repo } })
}

/// #4 open in the window, with all that was read of it.
fn opened(f: &Fake) -> Rt {
    let mut s = f.app();
    s.scale.set(1.0);
    s.hear(News::Inbox(f.inbox()));
    s.open(row(&s, 4));
    let p = f.inbox().pulls.into_iter().find(|p| p.number == 4).unwrap();
    s.hear(read_pull(f, &p));
    s.take_asked(ask(&f.0.join("github"), &f.gh(), &p, &mut 0));
    window(s, (1200.0, 900.0))
}

#[test]
fn the_linked_issue_is_shown_in_the_words_of_the_person() {
    let f = Fake::new("r-issue");
    f.set("request.json", &answer("Closes #26", vec![one(26, "SebastianV75/twoup", "Long names cover the button", "The client can't accept.\nExpected: the name wraps.")], 1));
    let w = words(&mut opened(&f));
    for said in ["Asked in issue #26, by ana", "Long names cover the button", "The client can't accept.", "Open issue #26 on GitHub", "Description"] {
        assert!(w.contains(said), "{said}");
    }
    assert!(!w.contains("No issue is linked"));
    assert!(w.find("The client can't accept.") < w.find("Description"), "the request goes first");
}

#[test]
fn without_an_issue_it_says_whose_words_they_are() {
    let f = Fake::new("r-none");
    let w = words(&mut opened(&f));
    assert!(w.contains("No issue is linked on GitHub. This is what the pull request says about itself:") && w.contains("Description"));
    assert!(!w.contains("Asked in"));
}

#[test]
fn what_an_agent_wrote_down_goes_first() {
    let f = Fake::new("r-told");
    f.set("request.json", &answer("", vec![one(26, "SebastianV75/twoup", "Long names", "The client can't accept.")], 1));
    let args = ["--repo", "SebastianV75/twoup", "--pr", "4", "--title", "From the agent", "--ask", "Wrap the long names", "--agent", "Ada", "--metric", "Load,900,300,ms"];
    crate::cli::add(&args.map(String::from), &f.0).unwrap();
    let mut rt = opened(&f);
    let stories = crate::inbox::load_all(&f.0);
    rt.update(|s, _| {
        s.receive(stories);
    });
    settled(&mut rt);
    let w = words(&mut rt);
    assert!(w.contains("Wrap the long names"));
    assert!(w.contains("Linked issue #26, by ana: Long names") && !w.contains("The client can't accept."));
}

#[test]
fn linear_is_only_a_link() {
    let body = "Fixes [COT-12](https://linear.app/coti/issue/COT-12/long-names) https://linear.app/coti/issue/cot-12
        https://linear.app/coti/settings/COT-13 https://linear.app/a b/issue/X-1 https://linear.app/coti/issue/none http://linear.app/coti/issue/COT-9
        https://linear.app.evil.example/coti/issue/COT-8 https://linear.app/coti/issue/COT-7?x=<script>";
    let found: Vec<_> = linear(body).iter().map(Linear::url).collect();
    assert_eq!(found, ["https://linear.app/coti/issue/COT-12", "https://linear.app/coti/issue/COT-7"]);

    let f = Fake::new("r-linear");
    f.set("request.json", &answer("https://linear.app/coti/issue/COT-12/long-names", vec![], 0));
    let w = words(&mut opened(&f));
    assert!(w.contains("COT-12 in Linear is linked. Twoup can't read Linear") && w.contains("Open COT-12 in Linear"));
    assert!(!w.contains("No issue is linked"));
}

#[test]
fn odd_and_hidden_issues_are_not_followed() {
    let long = "a".repeat(LONG * 2);
    let nodes = vec![Value::Null, one(1, "../../evil", "Bad", ""), one(2, "acme/shop", "Up\u{202e}side\ndo\u{61c}wn", &long)];
    let r = parse(&answer("", nodes, 9)).unwrap();
    assert_eq!((r.issues.len(), r.more), (1, 8));
    assert_eq!((r.issues[0].title.as_str(), r.issues[0].url().as_str()), ("Upside down", "https://github.com/acme/shop/issues/2"));
    assert_eq!(r.issues[0].body.chars().count(), LONG + 1);
    // Without the pull request it is not known, which is not the same as none.
    assert!(parse(r#"{"data":{"repository":null},"errors":[{"message":"Not found"}]}"#).is_err());
    assert!(parse("<html>").is_err());
}

#[test]
fn failing_to_read_it_never_says_there_is_none() {
    let f = Fake::new("r-fails");
    f.set("request.json", "{}");
    let mut rt = opened(&f);
    let w = words(&mut rt);
    assert!(w.contains("Can't read the linked issues.") && !w.contains("No issue is linked"));
    assert!(w.contains("Description") && w.contains("Code"), "the rest is there");
}

#[test]
fn several_issues_take_one_line_each() {
    let f = Fake::new("r-several");
    let issues = vec![one(26, "SebastianV75/twoup", "Long names", "The client can't accept."), one(3, "acme/shop", "Slow list", "")];
    f.set("request.json", &answer("", issues, 3));
    let w = words(&mut opened(&f));
    for said in ["Asked in 2 issues", "Long names", "#26, by ana", "acme/shop#3, by ana", "Open issue acme/shop#3 on GitHub", "1 more linked issue can't be shown here"] {
        assert!(w.contains(said), "{said}");
    }
    assert!(!w.contains("The client can't accept."));
}

#[test]
fn a_long_issue_opens_with_one_button() {
    let f = Fake::new("r-long");
    let issue = |lines: usize| answer("", vec![one(26, "SebastianV75/twoup", "Long names", &"One more line.\n".repeat(lines))], 1);
    f.set("request.json", &issue(3));
    let short = opened(&f);
    assert!(short.presented("issue-more").is_none());
    f.set("request.json", &issue(30));
    let mut rt = opened(&f);
    let top = |rt: &Rt| rt.presented("tab-0").expect("no tab-0").0[1];
    let before = top(&rt);
    // Under the description, and never two that do the same.
    assert!(rt.presented("issue-more").is_none());
    assert_eq!(words(&mut rt).matches("Show all").count(), 1);
    rt.click("description-more");
    settled(&mut rt);
    assert!(rt.state.whole && top(&rt) > before + 100.0, "{before} {}", top(&rt));
}

/// What comes next from the background.
fn next(l: &Line) -> Told {
    l.told.recv_timeout(Duration::from_secs(20)).expect("nothing came")
}

fn watched(f: &Fake) -> Line {
    let at = f.0.join("gh");
    watch(&f.0, move || Some(Gh::at(at.clone())), std::sync::Arc::new(|| {}))
}

#[test]
fn a_low_allowance_for_issues_stops_only_the_issues() {
    let f = Fake::new("r-low");
    f.set("request.json", &answer("", vec![one(26, "SebastianV75/twoup", "Long names", "")], 1));
    f.set("left-issues", "100");
    let pulls = f.inbox().pulls;
    let line = watched(&f);
    line.want.send(pulls[0].clone()).unwrap();
    // The answer that says so is still good.
    let first = next(&line);
    assert!(first.request.is_some() && first.trouble.is_none());
    line.want.send(pulls[1].clone()).unwrap();
    assert_eq!(next(&line).trouble, Some(Trouble::Limited(4_102_444_800)));
    assert_eq!(f.calls().iter().filter(|c| c.contains("closingIssuesReferences")).count(), 1);
    // The code and the checks of that one are read as always, one after the other.
    let at = f.0.join("gh");
    let github = crate::github::watch(&f.0, move || Some(Gh::at(at.clone())), std::sync::Arc::new(|| {}));
    for p in &pulls[..2] {
        f.set("files.json", &include_str!("fixtures/github/files.json").replace("8abb6d5e8866b2bf7c26886b873765e17d4b16c0", &p.head_sha));
        github.want.send(p.clone()).unwrap();
        let (detail, trouble) = loop {
            if let News::Pull { pull, detail, trouble } = github.news.recv_timeout(Duration::from_secs(20)).unwrap()
                && pull.same(p)
            {
                break (detail, trouble);
            }
        };
        assert!(trouble.is_none() && detail.is_some_and(|d| !d.files.is_empty()), "#{}", p.number);
    }
}

#[test]
fn failing_to_read_issues_leaves_the_rest_alone() {
    let f = Fake::new("r-alone");
    f.set("request.json", r#"{"data":{"repository":null},"errors":[{"type":"FORBIDDEN","message":"Resource not accessible"}]}"#);
    let mut rt = opened(&f);
    let d = &rt.state.github.details[&rt.state.sel];
    assert_eq!((&d.trouble, &d.unasked), (&None, &Some(Trouble::Refused(403, "Resource not accessible".into()))));
    let w = words(&mut rt);
    assert!(w.contains("Can't read the linked issues. GitHub: Resource not accessible (403)") && rt.presented("request-again").is_some());
    assert!(!w.contains("This may be out of date"));
}

#[test]
fn what_was_read_before_is_not_passed_off_as_new() {
    let f = Fake::new("r-before");
    let p = f.inbox().pulls.into_iter().find(|p| p.number == 4).unwrap();
    let fail = |rt: &mut Rt| {
        let told = Told { pull: Box::new(p.clone()), request: None, trouble: Some(Trouble::Offline), old: false };
        rt.update(|s, _| {
            s.take_asked(told);
        });
        words(rt)
    };
    // There were none then. Someone may have linked one since.
    let w = fail(&mut opened(&f));
    assert!(w.contains("Can't read the linked issues.") && !w.contains("No issue is linked"));
    f.set("request.json", &answer("", vec![one(26, "SebastianV75/twoup", "Long names", "")], 1));
    let w = fail(&mut opened(&f));
    assert!(w.contains("The linked issues may be out of date.") && w.contains("Asked in issue #26"));
}

#[test]
fn an_issue_is_read_again_after_a_while() {
    let f = Fake::new("r-age");
    let (dir, p) = (f.0.join("github"), f.inbox().pulls.remove(0));
    f.set("request.json", &answer("", vec![one(26, "SebastianV75/twoup", "Long names", "")], 1));
    ask(&dir, &f.gh(), &p, &mut 0);
    let mut k = Kept::load(&dir, &p).unwrap();
    assert!(!k.old(&p) && k.old(&Pull { updated: p.updated + 1, ..p.clone() }));
    k.read -= AGAIN + 1;
    assert!(k.old(&p));
    // What someone changed on disk doesn't reach an address.
    k.request.issues[0].repo = "../../evil".into();
    k.request.linear.push(Linear { space: "a/../b".into(), key: "X-1".into() });
    keep(&dir, file(&dir, &p).file_name().unwrap().to_str().unwrap(), &k).unwrap();
    let k = Kept::load(&dir, &p).unwrap();
    assert!(k.request.issues.is_empty() && k.request.linear.is_empty());
}

#[test]
fn asking_for_a_change_keeps_the_request_in_sight() {
    let f = Fake::new("r-change");
    f.set("request.json", &answer("", vec![one(26, "SebastianV75/twoup", "Long names", "The client can't accept.")], 1));
    let mut rt = opened(&f);
    rt.update(|s, _| s.asked[s.sel].push("Add a test".into()));
    let w = words(&mut rt);
    assert!(w.contains("Asked in issue #26, by ana") && w.contains("The client can't accept."));
}

#[test]
fn the_words_stay_as_they_were_written() {
    let said = "`foo` crashes when `bar`\n\n\n    SELECT * FROM t\n__init__.py fails with **kwargs\n\tindented";
    let r = parse(&answer("", vec![one(1, "acme/.github", "__init__.py  fails", said)], 1)).unwrap();
    assert_eq!(r.issues[0].title, "__init__.py fails");
    assert_eq!(r.issues[0].body, said.replace("\n\n\n", "\n\n").replace('\t', "    "));
}

#[test]
fn an_answer_with_errors_is_not_taken_for_none() {
    let with = |total: Value, kind: &str| json!({ "data": { "repository": { "pullRequest": { "body": "", "closingIssuesReferences": { "totalCount": total, "nodes": [] } } } }, "errors": [{ "type": kind, "message": "No" }] }).to_string();
    assert_eq!(parse(&with(json!(0), "FORBIDDEN")), Err(Trouble::Refused(403, "No".into())));
    assert!(matches!(parse(&with(json!(0), "RATE_LIMITED")), Err(Trouble::Limited(_))));
    assert!(parse(&with(Value::Null, "OTHER")).is_err());
    // One that is there and can't be seen is said as such.
    assert_eq!(parse(&with(json!(1), "FORBIDDEN")).unwrap().more, 1);

    // It says until when in its headers, and nothing is asked before.
    let f = Fake::new("r-spent");
    f.set("request.json", r#"{"data":null,"errors":[{"type":"RATE_LIMITED","message":"No"}]}"#);
    f.set("left-issues", "0");
    let (dir, p, mut paused) = (f.0.join("github"), f.inbox().pulls.remove(0), 0);
    for _ in 0..2 {
        assert_eq!(ask(&dir, &f.gh(), &p, &mut paused).trouble, Some(Trouble::Limited(4_102_444_800)));
    }
    assert_eq!(f.calls().iter().filter(|c| c.contains("closingIssuesReferences")).count(), 1);
}

#[test]
fn a_link_nobody_can_see_is_not_shown() {
    assert!(linear("<!-- https://linear.app/coti/issue/COT-1 --> <!-- https://linear.app/coti/issue/COT-2").is_empty());
    assert_eq!(linear("<!-- x --> https://linear.app/coti/issue/COT-3").len(), 1);
}

fn asked(f: &Fake) -> usize {
    f.calls().iter().filter(|c| c.contains("closingIssuesReferences")).count()
}

#[test]
fn it_is_asked_again_only_when_it_failed_or_is_old() {
    let f = Fake::new("r-again");
    let (dir, p) = (f.0.join("github"), f.inbox().pulls.remove(0));
    f.set("request.json", "{}");
    let line = watched(&f);
    for n in 1..=2 {
        line.want.send(p.clone()).unwrap();
        assert!(next(&line).trouble.is_some());
        assert_eq!(asked(&f), n);
    }
    f.set("request.json", &answer("", vec![one(26, "SebastianV75/twoup", "Long names", "")], 1));
    line.want.send(p.clone()).unwrap();
    assert!(next(&line).request.is_some());
    // Good for a while: it is told from disk, also when another window read it.
    line.want.send(p.clone()).unwrap();
    let t = next(&line);
    assert!(t.request.is_some() && !t.old);
    assert!(line.told.recv_timeout(Duration::from_millis(800)).is_err());
    assert_eq!(asked(&f), 3);
    // Later it is told as old, and read.
    drop(line);
    let age = |empty: bool| {
        let mut k = Kept::load(&dir, &p).unwrap();
        k.read -= AGAIN + 1;
        if empty {
            k.request = Request::default();
        }
        keep(&dir, file(&dir, &p).file_name().unwrap().to_str().unwrap(), &k).unwrap();
    };
    age(false);
    let line = watched(&f);
    line.want.send(p.clone()).unwrap();
    assert!(next(&line).old && !next(&line).old);
    assert_eq!(asked(&f), 4);
    drop(line);
    // One that had no issues says nothing until it is known again.
    age(true);
    let line = watched(&f);
    line.want.send(p).unwrap();
    let t = next(&line);
    assert!(!t.old && t.request.is_some_and(|r| r.issues.len() == 1));
}

#[test]
fn an_old_copy_does_not_take_the_failure_away() {
    let f = Fake::new("r-old");
    f.set("request.json", "{}");
    let mut rt = opened(&f);
    let p = f.inbox().pulls.into_iter().find(|p| p.number == 4).unwrap();
    let issue = parse(&answer("", vec![one(26, "SebastianV75/twoup", "Long names", "")], 1)).unwrap();
    rt.update(|s, _| {
        s.take_asked(Told { pull: Box::new(p.clone()), request: Some(issue), trouble: None, old: true });
    });
    let w = words(&mut rt);
    assert!(w.contains("The linked issues may be out of date.") && w.contains("Asked in issue #26"));
}

#[test]
fn trying_again_says_how_it_went() {
    let f = Fake::new("r-try");
    f.set("request.json", "{}");
    let mut s = f.app();
    s.hear(News::Inbox(f.inbox()));
    s.open(row(&s, 4));
    let p = f.inbox().pulls.into_iter().find(|p| p.number == 4).unwrap();
    s.hear(read_pull(&f, &p));
    let fail = || ask(&f.0.join("github"), &f.gh(), &p, &mut 0);
    s.take_asked(fail());
    assert!(s.news.is_none());
    let at = f.0.join("gh");
    s.github.line = Some(crate::github::watch(&f.0, move || Some(Gh::at(at.clone())), std::sync::Arc::new(|| {})));
    s.try_again();
    s.hear(News::Inbox(f.inbox()));
    assert!(s.trying(), "the issues have no answer yet");
    s.take_asked(fail());
    assert!(!s.trying() && s.news.as_deref().is_some_and(|n| n.starts_with("Tried again. ")));
}
