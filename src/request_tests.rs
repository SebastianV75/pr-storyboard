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
    assert!(w.contains("No issue is linked. This is what the pull request says about itself:") && w.contains("Description"));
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
    let nodes = vec![Value::Null, one(1, "../../evil", "Bad", ""), one(2, "acme/shop", "Up\u{202e}side\ndown", &long)];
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
    // Under the description when there is one, and never two that do the same.
    let key = if rt.presented("description-more").is_some() { "description-more" } else { "issue-more" };
    assert_eq!(words(&mut rt).matches("Show all").count(), 1);
    rt.click(key);
    settled(&mut rt);
    assert!(rt.state.whole && top(&rt) > before + 100.0, "{before} {}", top(&rt));
}
