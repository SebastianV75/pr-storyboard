//! Pages as agents publish them, and pages made to do harm. Nothing here uses the network.

use super::*;
use crate::github::tests::Fake;
use page::html;
use serde_json::{Value, json};
use std::time::Instant;

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// A picture of one color, so each one is a different file.
pub fn png(w: u32, h: u32, gray: u8) -> String {
    base64(&rune::encode_png_rgba8(w, h, &[gray, gray, gray, 255].repeat((w * h) as usize)).unwrap())
}

fn src(gray: u8) -> String {
    format!("data:image/png;base64,{}", png(80, 60, gray))
}

pub fn artifact(number: u32, kind: &str, commit: &str, body: &str) -> Value {
    json!({ "id": number, "number": number, "type": kind, "name": format!("Report {number}"), "body": body, "commit_oid": commit,
        "creator": { "login": "octocat", "id": 1 }, "created_at": "2026-12-22T10:00:00Z", "updated_at": format!("2026-12-22T10:{number:02}:00Z") })
}

fn publish(f: &Fake, all: &[Value]) {
    f.set("artifacts-1.json", &Value::from(all.to_vec()).to_string());
}

/// Reads what is published on the first pull request of the list.
fn fetched(f: &Fake) -> Result<Found, Trouble> {
    let p = f.inbox().pulls.remove(0);
    fetch(&f.gh(), &p, &folder(&p.file(&f.0.join("github"))), &Found::default()).map(|r| r.0)
}

fn one(f: &Fake, body: &str) -> Document {
    publish(f, &[artifact(1, "embedded_html", "8abb6d5e8866b2bf7c26886b873765e17d4b16c0", body)]);
    fetched(f).unwrap().documents.remove(0)
}

/// Each picture of a page made with `{n}` for the pictures: its name, and whether it has a before.
fn seen(name: &str, body: &str) -> Vec<(String, bool)> {
    let f = Fake::new(name);
    let body = (0..9).fold(body.to_owned(), |b, i| b.replace(&format!("{{{i}}}"), &src(i * 20)));
    one(&f, &body).pictures.into_iter().map(|p| (p.name, p.before.is_some())).collect()
}

fn is(v: &[(String, bool)], want: &[(&str, bool)]) {
    assert_eq!(v.iter().map(|(n, b)| (n.as_str(), *b)).collect::<Vec<_>>(), want);
}

#[test]
fn a_side_is_only_taken_from_words_that_say_so() {
    let side = |after: bool, rest: &str| Say::Side(after, rest.into());
    for (words, want) in [
        ("Before", side(false, "")),
        ("AFTER", side(true, "")),
        ("Antes", side(false, "")),
        ("Después", side(true, "")),
        ("After: the list", side(true, "the list")),
        ("Before, mobile", side(false, "mobile")),
        ("before-en-360", side(false, "en-360")),
        ("Before (main)", side(false, "main")),
        ("After this change", side(true, "")),
        ("Home, antes (móvil)", side(false, "home móvil")),
        ("Settings — after", side(true, "settings")),
        ("Draft recovered after a reload", Say::Nothing),
        ("After a reload the draft is back", Say::Nothing),
        ("The aftermath", Say::Nothing),
        ("Beforehand", Say::Nothing),
        ("Before and after", Say::Both),
        ("The list before the change and after it", Say::Both),
        ("", Say::Nothing),
    ] {
        assert_eq!(say(words), want, "{words}");
    }
}

#[test]
fn a_name_keeps_what_belongs_to_it() {
    assert_eq!(say("After: New quote (/new)"), Say::Side(true, "new quote (/new)".into()));
    assert_eq!(say("Quotes (phone) (before)"), say("Before: quotes (phone)"));
    assert_eq!(rest_of("Quote detail before").as_deref(), Some("Quote detail"));
    assert_eq!(rest_of("Antes Panel").as_deref(), Some("Panel"));
    assert_eq!(rest_of("Before").as_deref(), None);
}

#[test]
fn each_way_agents_label_their_captures_is_understood() {
    is(&seen("a-section", "<h2>List</h2><section><span>Before</span><img src='{0}'></section><section><span>After</span><img src='{1}'></section>"), &[("", true)]);
    is(&seen("a-figure", "<figure><img src='{0}'><figcaption>Before</figcaption></figure><figure><img src='{1}'><figcaption>After</figcaption></figure>"), &[("", true)]);
    is(&seen("a-alt", r#"<img alt="After: The list" src="{1}"><img alt="Before: The list" src="{0}">"#), &[("The list", true)]);
    is(&seen("a-heading", "<h3>Before</h3><div><img src='{0}'></div><h3>After</h3><div><img src='{1}'></div>"), &[("", true)]);
    let phones = "<figure><figcaption>Before, mobile</figcaption><img alt='before: one' src='{0}'><img alt='before: two' src='{1}'></figure>\
        <figure><figcaption>After, mobile</figcaption><img alt='after: one' src='{2}'><img alt='after: two' src='{3}'></figure>";
    is(&seen("a-phones", phones), &[("Mobile", true), ("Mobile", true)]);
    is(&seen("a-script", r#"<script>const D = {"before-en": "{0}", "after-en": "{1}", other: '{2}'}</script>"#), &[("En", true), ("other", false)]);
    // Two sections with the same words are not mixed.
    let two = "<h2>One</h2><img alt=Before src='{0}'><img alt=After src='{1}'><h2>Two</h2><img alt=Before src='{2}'><img alt=After src='{3}'>";
    is(&seen("a-two", two), &[("", true), ("", true)]);
}

#[test]
fn what_is_not_clear_is_never_compared() {
    is(&seen("n-plain", "<img alt='The list' src='{0}'><img alt='The detail' src='{1}'>"), &[("The list", false), ("The detail", false)]);
    is(&seen("n-both", "<img alt='Before and after of the list' src='{0}'><img alt='After' src='{1}'>"), &[("Before and after of the list", false), ("After", false)]);
    // The caption and the description disagree.
    is(&seen("n-conflict", "<figure><figcaption>Before</figcaption><img alt='After' src='{0}'></figure><img alt='After' src='{1}'>"), &[("Before", false), ("After", false)]);
    is(&seen("n-other", "<img alt='Before: sign in' src='{0}'><img alt='After: settings' src='{1}'>"), &[("Before: sign in", false), ("After: settings", false)]);
    is(&seen("n-crowd", "<img alt=Before src='{0}'><img alt=Before src='{1}'><img alt=After src='{2}'><img alt=After src='{3}'>"), &[("Before", false), ("Before", false), ("After", false), ("After", false)]);
    is(&seen("n-apart", "<img alt=Before src='{0}'><img alt='Something else' src='{2}'><img alt=After src='{1}'>"), &[("Before", false), ("Something else", false), ("After", false)]);
    // Words under each picture: read as if they were over the next, every pair would be wrong.
    let under = "<div><img src='{0}'><p>Before</p><img src='{1}'><p>After</p><img src='{2}'><p>Before</p><img src='{3}'><p>After</p></div>";
    assert!(seen("n-under", under).iter().all(|(n, pair)| n.is_empty() && !pair));
    let cards = "<div><div><img src='{0}'><p>Before</p></div><div><img src='{1}'><p>After</p></div></div>";
    assert!(seen("n-cards", cards).iter().all(|(n, pair)| n.is_empty() && !pair));
}

#[test]
fn a_picture_that_cant_be_shown_still_has_its_place() {
    // Without it, the first "before" would look like it goes with the last "after".
    for gone in ["https://evil.example/a.png", "data:image/gif;base64,R0lGODlhAQABAAAAACw=", "data:image/png;base64,AAAA", ""] {
        let body = format!("<img alt=Before src='{{0}}'><img alt=After src='{gone}'><img alt=Before src='{gone}'><img alt=After src='{{1}}'>");
        is(&seen("g-gone", &body), &[("Before", false), ("After", false)]);
        let body = format!("<img alt=Before src='{{0}}'><img src='{gone}'><img alt=After src='{{1}}'>");
        is(&seen("g-between", &body), &[("Before", false), ("After", false)]);
        // Nor is a name that another one has too the only one.
        let body = format!("<img alt='Before: list' src='{{0}}'><img alt='Before: list' src='{gone}'><img alt='After: list' src='{{1}}'>");
        is(&seen("g-named", &body), &[("Before: list", false), ("After: list", false)]);
    }
    let icon = format!("data:image/png;base64,{}", png(20, 20, 9));
    is(&seen("g-icon", &format!("<img alt=Before src='{{0}}'><img alt=After src='{icon}'><img alt=Before src='{icon}'><img alt=After src='{{1}}'>")), &[("Before", false), ("After", false)]);
    // One without a name is decoration.
    is(&seen("g-decor", &format!("<img alt=Before src='{{0}}'><img src='{icon}'><img alt=After src='{{1}}'>")), &[("", true)]);
    is(&seen("g-video", "<img alt=Before src='{0}'><video src=x></video><img alt=After src='{1}'>"), &[("Before", false), ("After", false)]);
    // Past the most that are looked at, nothing is known of the rest.
    let many = "<img src='https://evil.example/a.png'>".repeat(400);
    is(&seen("g-many", &format!("<img alt='Before: a' src='{{0}}'><img alt='After: a' src='{{1}}'>{many}<img alt='After: a' src='{{2}}'>")), &[("Before: a", false), ("After: a", false)]);
}

#[test]
fn words_under_the_pictures_are_not_read_as_if_they_were_over_the_next() {
    let none = |name: &str, md: &str| {
        let f = Fake::new(name);
        let body = (0..9).fold(md.to_owned(), |b, i| b.replace(&format!("{{{i}}}"), &format!("![]({})", src(i * 20))));
        publish(&f, &[artifact(1, "generic", "", &body)]);
        let d = fetched(&f).unwrap().documents.remove(0);
        assert!(d.pictures.iter().all(|p| p.before.is_none() && !matches!(say(&p.name), Say::Side(..))), "{name}: {:?}", d.pictures);
    };
    none("u-heading", "## Home\n\n{0}\n\nBefore\n\n{1}\n\nAfter\n\nTested on Linux.");
    none("u-intro", "It works now.\n\n{0}\n\nBefore\n\n{1}\n\nAfter\n\nTested on Linux.");
    none("u-last", "It works now.\n\n{0}\n\nBefore\n\n{1}\n\nTested on Linux.");
    none("u-long", &format!("{}\n\n{{0}}\n\nBefore\n\n{{1}}\n\nTested on Linux.", "Long words. ".repeat(20)));
    none("u-two", "## Home\n\n{0}\n\nBefore\n\n{1}\n\nAfter\n\n## Settings\n\n{2}\n\nBefore\n\n{3}\n\nAfter\n\nBye.");
    // Over them, with words around, it is still clear.
    is(&seen("u-over", "<h2>Home</h2><p>It works.</p><p>Before</p><img src='{0}'><p>After</p><img src='{1}'><p>Tested on Linux.</p>"), &[("", true)]);
}

#[test]
fn a_bare_side_doesnt_go_with_one_that_says_more() {
    is(&seen("b-bare", "<img alt='Before: login' src='{0}'><img alt=After src='{1}'>"), &[("Before: login", false), ("After", false)]);
    // Nor do two objects of a script that are about something else.
    is(&seen("b-objects", r#"<script>D={login:{before:"{0}"},settings:{after:"{1}"}}</script>"#), &[("before", false), ("after", false)]);
    is(&seen("b-flat", r#"<script>D={before:"{0}",after:"{1}"}</script>"#), &[("before", false), ("after", false)]);
    let two = r#"<script>D={en:{"before-list":"{0}","after-list":"{1}"},es:{"before-list":"{2}","after-list":"{3}"}}</script>"#;
    is(&seen("b-two", two), &[("List", true), ("List", true)]);
}

#[test]
fn what_else_is_said_of_the_two_has_to_agree() {
    let none = |name: &str, body: &str| {
        let v = seen(name, body);
        assert!(v.len() == 2 && v.iter().all(|p| !p.1), "{name}: {v:?}");
    };
    none("d-cards", "<section><p>Login</p><p>Before</p><img src='{0}'></section><section><p>Settings</p><p>After</p><img src='{1}'></section>");
    none("d-second", "<section><p>Before</p><img src='{0}'></section><section><p>Settings</p><p>After</p><img src='{1}'></section>");
    none("d-named", "<section><p>Login</p><p>Before: phone</p><img src='{0}'></section><section><p>Settings</p><p>After: phone</p><img src='{1}'></section>");
    none("d-rests", "<figure><figcaption>Before: mobile</figcaption><img alt='Before: login' src='{0}'></figure><figure><figcaption>After: mobile</figcaption><img alt='After: settings' src='{1}'></figure>");
    none("d-alts", "<figure><figcaption>Before</figcaption><img alt='Login' src='{0}'></figure><figure><figcaption>After</figcaption><img alt='Settings' src='{1}'></figure>");
    // However far the words are from the picture.
    let cards = |a: &str, b: &str, wrap: fn(&str, &str) -> String| format!("<section><p>{a}</p>{}</section><section><p>{b}</p>{}</section>", wrap("Before", "{0}"), wrap("After", "{1}"));
    let div = |side: &str, src: &str| format!("<div><p>{side}</p><img src='{src}'></div>");
    let fig = |side: &str, src: &str| format!("<figure><img src='{src}'><figcaption>{side}</figcaption></figure>");
    none("d-div", &cards("Login", "Settings", div));
    none("d-fig", &cards("Login", "Settings", fig));
    none("d-loose", &format!("<p>Login</p>{}<p>Settings</p>{}", fig("Before", "{0}"), fig("After", "{1}")));
    none("d-alt", "<img alt=Before src='{0}'><p>Settings</p><img alt=After src='{1}'>");
    // Not even with a logo in between, which has a place or not.
    for (i, logo) in ["https://evil.example/a.png".to_owned(), format!("data:image/png;base64,{}", png(20, 20, 9))].iter().enumerate() {
        let logo = format!("<section><p>Login</p><div><p>Before: phone</p><img src='{{0}}'></div></section><section><p>Settings</p><img src='{logo}'><div><p>After: phone</p><img src='{{1}}'></div></section>");
        none(&format!("d-logo-{i}"), &logo);
    }
    is(&seen("d-div-same", &cards("Login", "Login", div)), &[("", true)]);
    is(&seen("d-over-both", &format!("<section><p>Login</p><div>{}{}</div></section>", div("Before", "{0}"), fig("After", "{1}"))), &[("", true)]);
    is(&seen("d-styled", "<img alt=Before style='background:url(x)' src='{0}'><img alt=After style='background:url(x)' src='{1}'>"), &[("", true)]);
    is(&seen("d-same", "<figure><figcaption>Before</figcaption><img alt='Login' src='{0}'></figure><figure><figcaption>After</figcaption><img alt='Login' src='{1}'></figure>"), &[("Login", true)]);
    is(&seen("d-cards-same", "<section><p>Login</p><p>Before</p><img src='{0}'></section><section><p>Login</p><p>After</p><img src='{1}'></section>"), &[("", true)]);
}

#[test]
fn what_is_drawn_without_a_picture_has_its_place_too() {
    let fig = |side: &str, what: &str| format!("<figure><figcaption>{side}</figcaption>{what}</figure>");
    let img = |i: u8| format!("<img src='{{{i}}}'>");
    let (svg, back) = ("<svg><path d=''/></svg>", "<div style=\"background-image:url('x.png')\"></div>");
    let body = [fig("Before", &img(0)), fig("After", svg), fig("Before", back), fig("After", &img(1))].concat();
    is(&seen("s-svg", &body), &[("Before", false), ("After", false)]);
    let f = Fake::new("s-refs");
    publish(&f, &[artifact(1, "generic", "", &format!("![Before]({})\n![After][b]\n![Before][c] and ![After]({})\n\n[b]: https://evil.example/a.png", src(1), src(2)))]);
    let d = fetched(&f).unwrap().documents.remove(0);
    assert_eq!((d.pictures.len(), d.pictures.iter().any(|p| p.before.is_some()), d.elsewhere), (2, false, 2));
}

#[test]
fn a_table_doesnt_name_a_picture_with_its_lines() {
    let f = Fake::new("t-table");
    publish(&f, &[artifact(1, "generic", "", &format!("| ![]({}) | ![]({}) |", src(1), src(2)))]);
    let d = fetched(&f).unwrap().documents.remove(0);
    assert!(d.pictures.len() == 2 && d.pictures.iter().all(|p| p.name.is_empty()));
}

#[test]
fn a_text_of_nothing_doesnt_grow() {
    assert!(page::markdown(&"\n".repeat(1 << 20)).is_empty());
    for bad in ["a\n", "```\n&\n```\n", "![](&)", "![]", "#  \n"] {
        let body = bad.repeat((4 << 20) / bad.len());
        assert!(page::markdown(&body).len() < 6 * body.len(), "{bad}");
    }
    let link = format!("![]({})", "&".repeat(4 << 20));
    assert!(page::markdown(&link).len() < 1 << 20);
}

#[test]
fn one_that_is_too_large_doesnt_hide_the_others() {
    let f = Fake::new("l-large");
    f.set("artifacts-1.huge", "");
    f.set("artifacts-1.json", "[]");
    let one = |i: u32| Value::from(vec![artifact(i, "embedded_html", "", &format!("<img alt=One src='{}'>", src(i as u8)))]).to_string();
    f.set("artifact-1.json", &one(1));
    f.set("artifact-2.json", "[]");
    f.set("artifact-2.huge", "");
    f.set("artifact-3.json", &one(3));
    let all = fetched(&f).unwrap();
    assert_eq!((all.documents.iter().map(|d| d.number).collect::<Vec<_>>(), all.more), (vec![3, 1], true));
    assert_eq!(f.calls().iter().filter(|c| c.contains("/artifacts?")).count(), 5, "the page, three, and that there are no more");
}

#[test]
fn the_same_one_in_two_answers_is_shown_once() {
    let f = Fake::new("l-twice");
    let some = |from: u32, n: u32| Value::from((from..from + n).map(|i| artifact(i, "generic", "", "x")).collect::<Vec<_>>()).to_string();
    f.set("artifacts-1.json", &some(1, 5));
    f.set("artifacts-2.json", &some(5, 2));
    assert_eq!(fetched(&f).unwrap().documents.len(), 6);
}

#[test]
fn what_failed_is_not_asked_for_at_each_read_of_the_list() {
    let f = Fake::new("l-failed");
    f.set("artifacts-1.json", "[{");
    let p = f.inbox().pulls.remove(0);
    let bin = f.0.join("gh");
    let line = watch(&f.0, move || Some(Gh::at(bin.clone())), std::sync::Arc::new(|| {}));
    let hear = |ms| line.told.recv_timeout(Duration::from_millis(ms)).ok().map(|t| t.trouble.is_some());
    line.want.send(Want::Open(p.clone())).unwrap();
    assert_eq!(hear(8_000), Some(true));
    line.want.send(Want::Open(p.clone())).unwrap();
    assert_eq!(hear(1_500), None);
    // Unless the person asks, or there is something new.
    line.want.send(Want::Again).unwrap();
    assert_eq!(hear(8_000), Some(true));
    line.want.send(Want::Open(Pull { updated: p.updated + 1, ..p.clone() })).unwrap();
    assert_eq!(hear(8_000), Some(true));
}

#[test]
fn the_picture_of_the_row_is_from_the_first_document() {
    let f = Fake::new("c-cover");
    let now = "8abb6d5e8866b2bf7c26886b873765e17d4b16c0";
    let old = format!("<img alt=Before src='{}'><img alt=After src='{}'>", src(1), src(2));
    publish(&f, &[artifact(1, "embedded_html", now, &format!("<img alt=One src='{}'>", src(3))), artifact(2, "embedded_html", "1111111111", &old)]);
    let g = Gallery::new(fetched(&f).unwrap(), Path::new("/x"));
    assert!(matches!(g.cover(), Some(Capture::Shots(s)) if s.before.is_none()));
}

#[test]
fn markdown_is_read_too() {
    let f = Fake::new("a-markdown");
    let body = format!(
        "# Report\n\nIt works & it is `<fast>`.\n\n**Before**\n\n![]({})\n\n**After**\n\n![]({} \"title\")\n\n```\n![no]({})\n```\n![there](https://github.com/user-attachments/assets/x) ![here](./shot.png)",
        src(0),
        src(20),
        src(40)
    );
    publish(&f, &[artifact(1, "generic", "8abb6d5e", &body)]);
    let d = fetched(&f).unwrap().documents.remove(0);
    assert_eq!((d.pictures.len(), d.pictures[0].before.is_some(), d.pictures[0].heading.as_str()), (1, true, "Report"));
    assert_eq!((d.elsewhere, d.odd), (2, 0));
    assert!(d.words.starts_with("Report\nIt works & it is"), "{}", d.words);
}

#[test]
fn nothing_in_a_page_runs_or_is_opened() {
    let f = Fake::new("a-scripts");
    fs::write(f.0.join("secret.png"), "secret").unwrap();
    let there = f.0.join("secret.png").display().to_string();
    let body = format!(
        "<style>.x{{}}</style><script>fetch('https://evil.example/')</script><h1>Hi\u{202e}</h1><iframe src='https://evil.example/'><img src='{0}'></iframe>\
         <img src='https://evil.example/a.png'><img src='//evil.example/a.png'><img src='file://{there}'><img src='{there}'><img src='../../secret.png'>\
         <img src='data:image/svg+xml;base64,PHN2Zy8+'><img src='javascript:alert(1)'><img src=x onerror='alert(1)'><img alt='Real' src='{0}'><p>Bye</p>",
        src(1)
    );
    let d = one(&f, &body);
    assert_eq!((d.pictures.len(), d.pictures[0].name.as_str(), d.elsewhere, d.odd), (1, "Real", 7, 1));
    assert_eq!(d.words, "Hi\nBye");
    // Only the picture and nothing else was written, under a name made up here.
    let p = f.inbox().pulls.remove(0);
    let files: Vec<_> = fs::read_dir(folder(&p.file(&f.0.join("github")))).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
    assert_eq!(files, [d.pictures[0].after.file.clone()]);
    // And the only thing GitHub was asked is what is published.
    assert_eq!(f.calls().iter().filter(|c| !c.contains("graphql") && !c.contains("/artifacts?")).count(), 0);
}

#[test]
fn a_damaged_page_gives_what_can_be_read() {
    let f = Fake::new("a-damaged");
    let cut = &src(3)[..60];
    let d = one(&f, &format!("<div><figure><img alt='Good' src='{}'><img src='{cut}@@'><img src='data:image/png;base64,AAAA'><img src='data:image/png;base64,", src(2)));
    assert_eq!((d.pictures.len(), d.pictures[0].name.as_str(), d.odd), (1, "Good", 3));
    // A text that isn't a page, and one with nothing in it.
    assert!(one(&f, "").pictures.is_empty());
    assert_eq!(one(&f, "<<<>>><img <img src= >&#xfffffff; & &bogus; </nothing>").pictures.len(), 0);
    f.set("artifacts-1.json", "[{\"number\": 1, ");
    assert!(matches!(fetched(&f), Err(Trouble::Other(_))));
}

#[test]
fn a_huge_page_has_a_limit() {
    // The size is in the first bytes, so a picture too large is known before it is drawn.
    let mut big = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    big.extend(60_000u32.to_be_bytes());
    big.extend(60_000u32.to_be_bytes());
    big.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    let f = Fake::new("a-huge");
    let many = (0..PICTURES).map(|i| format!("<img src='data:image/png;base64,{}'>", png(80, 60 + i as u32, 1))).collect::<String>();
    let d = one(&f, &format!("<img src='data:image/png;base64,{}'>{many}", base64(&big)));
    assert_eq!((d.pictures.len(), d.odd), (60 - 1, 1 + PICTURES as u32 - 59));
    assert!(d.words.len() < 3_000);
    // A file larger than any capture is not even written down.
    let dir = f.0.join("none");
    let mut s = Store { dir: &dir, known: HashSet::new(), sizes: HashMap::new(), left: 10, room: 1 };
    assert!(matches!(s.keep(&png(80, 60, 1)), Err(Bad::Picture)) && !dir.exists());
}

#[test]
fn a_page_made_to_be_slow_is_not() {
    // Counts bytes scanned and frames visited instead of wall time, so a busy machine does not
    // fail a linear parser while going over the page again for each piece still fails at once.
    for bad in ["<", "<a", "<!--", "</", "<div>", "<p>", "&", "<img src='", "<script>", "![", "![](", "<figure>Before", "<b =", "\"", "data:image/", "<script>data:image/", "</x>", "<h1>"] {
        let body = bad.repeat(400_000 / bad.len());
        let len = body.len() as u64;
        page::work(len * 20, || {
            html(&body);
        });
        // Markdown looks up to LABEL * 8 bytes ahead for `]` after each `![`, so work stays linear
        // with a higher constant than plain HTML.
        page::work(len * 400, || {
            html(&page::markdown(&body));
        });
    }
    let headings = "<i>".repeat(198) + "<img src=x>" + &"<h1>x</h1>".repeat(200_000);
    page::work(headings.len() as u64 * 30, || {
        html(&headings);
    });
    let deep = "<div>".repeat(40_000) + &"<img src='data:image/png;base64,AAAA'>".repeat(20_000) + &"</div>".repeat(40_000);
    page::work(deep.len() as u64 * 20, || {
        html(&deep);
    });
}

#[test]
fn it_is_known_which_commit_each_one_is_from() {
    let f = Fake::new("a-commits");
    let old = "1111111111111111111111111111111111111111";
    publish(&f, &[artifact(1, "embedded_html", "8abb6d5e8866b2bf7c26886b873765e17d4b16c0", "x"), artifact(2, "embedded_html", old, "x"), artifact(3, "embedded_html", "not a commit", "x")]);
    let all = fetched(&f).unwrap();
    // What is about this commit goes first, even if something else is newer.
    assert_eq!(all.documents.iter().map(|d| (d.number, d.commit.as_str())).collect::<Vec<_>>(), [(1, "8abb6d5e8866b2bf7c26886b873765e17d4b16c0"), (3, ""), (2, old)]);
    assert_eq!((all.documents[0].by.as_str(), all.documents[0].name.as_str()), ("octocat", "Report 1"));
}

#[test]
fn many_are_read_in_parts() {
    let f = Fake::new("a-parts");
    let some = |from: u32, n: u32| Value::from((from..from + n).map(|i| artifact(i, "generic", "", "x")).collect::<Vec<_>>()).to_string();
    f.set("artifacts-1.json", &some(1, 5));
    f.set("artifacts-2.json", &some(6, 2));
    let all = fetched(&f).unwrap();
    assert_eq!((all.documents.len(), all.more), (7, false));
    (2..=6).for_each(|i| f.set(&format!("artifacts-{i}.json"), &some(i * 5, 5)));
    assert_eq!(fetched(&f).map(|a| (a.documents.len(), a.more)), Ok((30, true)));
}

#[test]
fn each_way_it_can_fail_is_told_apart() {
    let f = Fake::new("a-trouble");
    // GitHub says the same when there are none and when it doesn't have them.
    assert_eq!(fetched(&f).map(|a| a.documents.len()), Ok(0));
    f.set("no-artifacts", "403");
    assert!(matches!(fetched(&f), Err(Trouble::Refused(403, _))));
    let p = f.inbox().pulls.remove(0);
    f.set("mode", "offline");
    let get = || fetch(&f.gh(), &p, &f.0.join("x"), &Found::default()).map(|_| ());
    assert_eq!(get(), Err(Trouble::Offline));
    f.set("mode", "signed-out");
    assert_eq!(get(), Err(Trouble::SignedOut));
}

#[test]
fn the_extension_is_never_needed() {
    let f = Fake::new("a-extension");
    one(&f, "x");
    // `gh api` is part of gh itself.
    assert!(f.calls().iter().all(|c| c.starts_with("api ") && !c.contains("pr-artifact")));
}

/// Everything the background says about one pull request, until it is quiet.
fn told(f: &Fake, p: &Pull) -> Vec<Told> {
    let bin = f.0.join("gh");
    let line = watch(&f.0, move || Some(Gh::at(bin.clone())), std::sync::Arc::new(|| {}));
    line.want.send(Want::Open(p.clone())).unwrap();
    std::iter::from_fn(|| line.told.recv_timeout(Duration::from_millis(1_500)).ok()).collect()
}

#[test]
fn what_was_read_is_kept_and_not_asked_for_again() {
    let f = Fake::new("a-kept");
    publish(&f, &[artifact(1, "embedded_html", "", &format!("<img alt=One src='{}'>", src(5)))]);
    let p = f.inbox().pulls.remove(0);
    let first = told(&f, &p);
    assert_eq!(first.len(), 1);
    let g = first[0].found.as_ref().unwrap();
    assert!(g.all.len() == 1 && g.all[0].2.after.0.is_file() && g.all[0].2.after.1 == [80, 60]);
    let asked = || f.calls().iter().filter(|c| c.contains("/artifacts?")).count();
    assert_eq!(asked(), 1);
    // It opens from disk, without network, and asks nothing while it is recent.
    f.set("mode", "offline");
    let again = told(&f, &p);
    assert!(again.len() == 1 && again[0].trouble.is_none() && again[0].found.as_ref().unwrap().all.len() == 1);
    assert_eq!(asked(), 1);
    // One that failed a moment ago still says so when it is opened from disk again.
    f.set("mode", "");
    f.set("artifacts-1.json", "[{");
    let (bin, other) = (f.0.join("gh"), f.inbox().pulls.remove(1));
    let line = watch(&f.0, move || Some(Gh::at(bin.clone())), std::sync::Arc::new(|| {}));
    let newer = Pull { updated: p.updated + 1, ..p.clone() };
    line.want.send(Want::Open(newer.clone())).unwrap();
    let hear = || line.told.recv_timeout(Duration::from_secs(8)).unwrap();
    assert!(hear().trouble.is_none() && hear().trouble.is_some());
    line.want.send(Want::Open(other)).unwrap();
    hear();
    line.want.send(Want::Open(newer)).unwrap();
    let back = hear();
    assert!(back.found.is_some() && back.trouble.is_some());
    f.set("mode", "offline");
    // A push asks again. If it fails, what there was stays.
    let pushed = Pull { head_sha: "2222222222222222222222222222222222222222".into(), ..p.clone() };
    let after = told(&f, &pushed);
    assert_eq!((after.len(), after[0].found.is_some(), after[1].found.is_none(), after[1].trouble.clone()), (2, true, true, Some(Trouble::Offline)));
    // What was replaced goes away the next time it is opened.
    f.set("mode", "");
    publish(&f, &[artifact(1, "embedded_html", "", &format!("<img alt=Two src='{}'>", src(6)))]);
    told(&f, &pushed);
    told(&f, &pushed);
    let dir = folder(&p.file(&f.0.join("github")));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    // A file that was changed by hand can't name another place.
    let index = fs::read_to_string(dir.join("index.json")).unwrap();
    let name = kept(&f.0, &pushed).unwrap().all[0].2.after.0.file_name().unwrap().to_str().unwrap().to_owned();
    fs::write(dir.join("index.json"), index.replace(&name, "../../secret.png")).unwrap();
    assert!(kept(&f.0, &pushed).is_none());
}

/// Reads real ones, saved with `gh api` in the folder `TWOUP_REAL` names. For trying it by hand.
#[test]
#[ignore]
fn real_pages() {
    let mut all: Vec<_> = fs::read_dir(std::env::var("TWOUP_REAL").unwrap()).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    all.sort();
    for at in all {
        let f = Fake::new("a-real");
        let start = Instant::now();
        let raw: Vec<Raw> = serde_json::from_slice(&fs::read(&at).unwrap()).unwrap();
        let mut store = Store { dir: &f.0, known: HashSet::new(), sizes: HashMap::new(), left: ALL, room: PICTURES };
        for r in raw {
            let d = store.document(r).ok().unwrap();
            println!("{} | {} | {} pictures, {} elsewhere, {} odd, {:?}", at.file_stem().unwrap().display(), d.name, d.pictures.len(), d.elsewhere, d.odd, start.elapsed());
            for p in d.pictures {
                println!("    {} [{}] {}", if p.before.is_some() { "PAIR" } else { "one " }, p.heading, p.name);
            }
        }
    }
}
