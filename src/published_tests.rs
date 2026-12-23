//! The window, with what a stand-in for GitHub has published on a pull request.

use super::*;
use crate::artifacts::tests::{artifact, png};
use crate::artifacts::{Told, Want, watch};
use crate::github::News;
use crate::github::tests::{Fake, Rt, press, read_pull, row, settled, window, words};
use rune::{Key, KeyEvent};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The commit #4 is at in the recorded list.
const NOW: &str = "8abb6d5e8866b2bf7c26886b873765e17d4b16c0";
const THEN: &str = "1111111222222233333334444444555555566666";

fn publish(f: &Fake, all: &[Value]) {
    f.set("artifacts-1.json", &Value::from(all.to_vec()).to_string());
}

/// A page with a heading, a comparison and a capture that says nothing.
fn page() -> String {
    let img = |alt: &str, gray: u8| format!("<figure><img alt='{alt}' src='data:image/png;base64,{}'></figure>", png(800, 500, gray));
    format!("<h1>Report</h1><section><h2>The list</h2>{}{}</section><section><h2>Settings</h2>{}</section>", img("Before", 40), img("After", 200), img("The settings page", 120))
}

/// #4 open in the window, before anything is known of what is published.
fn opened(f: &Fake) -> Rt {
    let mut s = f.app();
    s.scale.set(1.0);
    s.hear(News::Inbox(f.inbox()));
    s.open(row(&s, 4));
    s.github.published = Some(watch(&s.root, || None, Arc::new(|| {})));
    window(s, (1200.0, 900.0))
}

/// What the background says about #4, one answer after another.
fn read(f: &Fake, answers: usize) -> Vec<Told> {
    let p = f.inbox().pulls.into_iter().find(|p| p.number == 4).unwrap();
    let gh = f.0.join("gh");
    let line = watch(&f.0, move || Some(crate::github::Gh::at(gh.clone())), Arc::new(|| {}));
    line.want.send(Want::Open(p)).unwrap();
    (0..answers).map(|_| line.told.recv_timeout(Duration::from_secs(20)).unwrap()).collect()
}

fn hear(rt: &mut Rt, told: Vec<Told>) {
    rt.update(|s, _| {
        for t in told {
            s.take_published(t);
        }
    });
    settled(rt);
}

fn arrow(rt: &mut Rt, k: Key) {
    rt.key(KeyEvent::from(k));
    settled(rt);
}

fn open_name(rt: &Rt) -> &'static str {
    rt.state.pr().evidence[rt.state.tab].name()
}

#[test]
fn a_pr_with_only_published_captures_shows_them() {
    let f = Fake::new("p-shows");
    publish(&f, &[artifact(3, "embedded_html", NOW, &page())]);
    let mut rt = opened(&f);
    assert!(words(&mut rt).contains("Looking for captures on GitHub"));
    hear(&mut rt, read(&f, 1));
    assert_eq!(open_name(&rt), "Artifacts", "it is what there is to look at");
    let w = words(&mut rt);
    for said in ["1 of 2", "The list", "Captures before and after", "Published on GitHub by octocat", "For the current commit, 8abb6d5", "Open Report 3 on GitHub"] {
        assert!(w.contains(said), "{said}");
    }
    for no in ["Looking for captures", "did not exist before", "look the same", "earlier commit"] {
        assert!(!w.contains(no), "{no}");
    }
    assert!(rt.state.shots.iter().all(Option::is_some));

    // The next one says nothing about a before, so it is only a capture.
    arrow(&mut rt, Key::Right);
    let w = words(&mut rt);
    assert!(w.contains("2 of 2") && w.contains("The settings page"), "{w}");
    assert!(!w.contains("Captures before and after") && !w.contains("did not exist before") && !w.contains("Side by side"));
    assert!(rt.state.shots[0].is_none() && rt.state.shots[1].is_some());
    // There is nothing after the last.
    arrow(&mut rt, Key::Right);
    assert_eq!(rt.state.picture, 1);
    arrow(&mut rt, Key::Left);
    assert_eq!(rt.state.picture, 0);
    assert!(rt.state.shots[0].is_some());
    // And the code is still one key away.
    let code = rt.state.tabs().iter().position(|&i| matches!(rt.state.pr().evidence[i], Evidence::Code)).unwrap();
    press(&mut rt, &(code + 1).to_string());
    assert_eq!(open_name(&rt), "Code");
}

#[test]
fn captures_from_an_earlier_commit_say_so() {
    let f = Fake::new("p-old");
    publish(&f, &[artifact(1, "embedded_html", THEN, &page()), artifact(2, "generic", "", "# Notes\n\nOnly words here.")]);
    let mut rt = opened(&f);
    hear(&mut rt, read(&f, 1));
    let w = words(&mut rt);
    for said in ["From an earlier commit, 1111111", "For an earlier commit, 1111111. The pull request is at 8abb6d5 now", "It doesn't say for which commit", "Only words here."] {
        assert!(w.contains(said), "{said}");
    }
}

#[test]
fn what_an_agent_sent_here_comes_first() {
    let f = Fake::new("p-first");
    publish(&f, &[artifact(1, "embedded_html", NOW, &page())]);
    crate::github::tests::send(&f, "SebastianV75/twoup", "4");
    let mut rt = opened(&f);
    let stories = crate::inbox::load_all(&f.0);
    rt.update(|s, _| {
        s.receive(stories);
    });
    settled(&mut rt);
    let before = open_name(&rt);
    let had: Vec<_> = rt.state.pr().evidence.iter().map(Evidence::name).collect();
    hear(&mut rt, read(&f, 1));
    assert_eq!(open_name(&rt), before, "what is being read stays");
    let now: Vec<_> = rt.state.pr().evidence.iter().map(Evidence::name).collect();
    let at = now.iter().position(|n| *n == "Artifacts").unwrap();
    assert_eq!(now[..at], had[..at], "and nothing before it moves");
    assert!(at > 0);
    assert!(words(&mut rt).contains("Sent to Twoup by"));
}

#[test]
fn not_being_able_to_read_them_leaves_the_rest_as_it_was() {
    for (name, how, want) in [("p-403", ("no-artifacts", "403"), "Can't read the captures on GitHub."), ("p-offline", ("mode", "offline"), "Can't read the captures on GitHub.")] {
        let f = Fake::new(name);
        let mut rt = opened(&f);
        let p = f.inbox().pulls.into_iter().find(|p| p.number == 4).unwrap();
        let news = read_pull(&f, &p);
        rt.update(|s, _| {
            s.hear(news);
        });
        settled(&mut rt);
        let tabs = rt.state.tabs().len();
        // The list was already read when it stops answering.
        let pull = Box::new(p.clone());
        f.set(how.0, how.1);
        let gh = f.0.join("gh");
        let line = watch(&f.0, move || Some(crate::github::Gh::at(gh.clone())), Arc::new(|| {}));
        line.want.send(Want::Open(*pull)).unwrap();
        let told = line.told.recv_timeout(Duration::from_secs(20)).unwrap();
        assert!(told.trouble.is_some() && told.found.is_none());
        hear(&mut rt, vec![told]);
        assert!(words(&mut rt).contains(want), "{name}");
        assert_eq!((rt.state.tabs().len(), open_name(&rt)), (tabs, "Code"), "{name}");
    }
}

#[test]
fn a_pr_without_any_says_nothing_about_it() {
    let f = Fake::new("p-none");
    let mut rt = opened(&f);
    hear(&mut rt, read(&f, 1));
    let w = words(&mut rt);
    assert!(!w.contains("Artifacts") && !w.contains("captures on GitHub"), "{w}");
}

#[test]
fn newer_captures_replace_the_ones_that_are_open() {
    let f = Fake::new("p-newer");
    publish(&f, &[artifact(1, "embedded_html", NOW, &page())]);
    let mut rt = opened(&f);
    hear(&mut rt, read(&f, 1));
    arrow(&mut rt, Key::Right);
    let was = rt.state.captures().unwrap().after.0.clone();
    // The same again changes nothing, not even which one is open.
    let kept = read(&f, 1);
    hear(&mut rt, kept);
    assert_eq!((rt.state.picture, &rt.state.captures().unwrap().after.0), (1, &was));
    let body = format!("<img alt='New' src='data:image/png;base64,{}'>", png(640, 400, 77));
    publish(&f, &[artifact(2, "embedded_html", NOW, &body)]);
    std::fs::remove_dir_all(crate::artifacts::folder(&f.inbox().pulls.iter().find(|p| p.number == 4).unwrap().file(&f.0.join("github")))).unwrap();
    hear(&mut rt, read(&f, 1));
    assert_eq!((open_name(&rt), rt.state.picture), ("Artifacts", 0));
    assert_ne!(rt.state.captures().unwrap().after.0, was);
    assert!(words(&mut rt).contains("New"));
}

/// What the background says about #4 when `all` is published, read from nothing.
fn anew(f: &Fake, all: &[Value]) -> Vec<Told> {
    publish(f, all);
    let _ = std::fs::remove_dir_all(crate::artifacts::folder(&f.inbox().pulls.iter().find(|p| p.number == 4).unwrap().file(&f.0.join("github"))));
    read(f, 1)
}

#[test]
fn captures_that_go_away_while_the_evidence_is_closed_leave_it_closed() {
    let f = Fake::new("p-away");
    let mut rt = opened(&f);
    let p = f.inbox().pulls.into_iter().find(|p| p.number == 4).unwrap();
    let news = read_pull(&f, &p);
    rt.update(|s, _| {
        s.hear(news);
    });
    let told = anew(&f, &[artifact(1, "embedded_html", NOW, &page())]);
    hear(&mut rt, told);
    // The last one, so there is nothing in its place later.
    rt.update(|s, _| {
        let last = s.pr().evidence.len() - 1;
        s.show(last);
        s.flip_tab(last);
    });
    settled(&mut rt);
    let name = open_name(&rt);
    let told = anew(&f, &[]);
    hear(&mut rt, told);
    assert!(rt.state.shut && open_name(&rt) == name);
    let _ = (rt.state.gallery().is_none(), rt.state.evidence());
    // And they don't open it when they are back.
    let told = anew(&f, &[artifact(1, "embedded_html", NOW, &page())]);
    hear(&mut rt, told);
    assert!(rt.state.shut && open_name(&rt) == name);
    // Even if what was closed is what goes away.
    rt.update(|s, _| {
        let at = s.pr().evidence.iter().position(|e| e.name() == "Artifacts").unwrap();
        s.show(at);
        s.flip_tab(at);
    });
    let told = anew(&f, &[]);
    hear(&mut rt, told);
    assert!(rt.state.shut && rt.state.tab < rt.state.pr().evidence.len());
}

#[test]
fn the_capture_that_is_open_stays_when_another_document_comes() {
    let f = Fake::new("p-stays");
    let first = artifact(1, "embedded_html", NOW, &page());
    let mut rt = opened(&f);
    let told = anew(&f, &[first.clone()]);
    hear(&mut rt, told);
    arrow(&mut rt, Key::Right);
    rt.update(|s, _| s.zoom = 2.0);
    let was = rt.state.captures().unwrap().after.0.clone();
    let new = format!("<img alt='New' src='data:image/png;base64,{}'>", png(640, 400, 77));
    let told = anew(&f, &[first, artifact(2, "embedded_html", NOW, &new)]);
    hear(&mut rt, told);
    // The newest goes first, so this one is the third now.
    assert_eq!((rt.state.picture, &rt.state.captures().unwrap().after.0, rt.state.zoom), (2, &was, 2.0));
}

#[test]
fn only_words_dont_open_before_the_code() {
    let f = Fake::new("p-words");
    let mut rt = opened(&f);
    let told = anew(&f, &[artifact(1, "generic", NOW, "# Notes\n\nOnly words here.")]);
    hear(&mut rt, told);
    assert_eq!(open_name(&rt), "Code");
    assert!(rt.state.pr().evidence.iter().any(|e| e.name() == "Artifacts"));
    let told = anew(&f, &[artifact(1, "embedded_html", NOW, &page())]);
    hear(&mut rt, told);
    assert_eq!(open_name(&rt), "Artifacts");
}

#[test]
fn the_way_to_github_is_never_taken_from_the_page() {
    let f = Fake::new("p-link");
    publish(&f, &[artifact(7, "embedded_html", NOW, "<base href='https://evil.example'><a href='https://evil.example'>Open</a><p>Hi</p>")]);
    let mut rt = opened(&f);
    hear(&mut rt, read(&f, 1));
    assert_eq!(address(rt.state.pr().github.unwrap(), 7).as_deref(), Some("https://github.com/SebastianV75/twoup/pull/4/artifacts/7"));
    assert!(!words(&mut rt).contains("evil.example"));
}

/// Fills `TWOUP_LIVE` from the real GitHub, reading only, and says how long each step took. The
/// scenes `github-1` and on can then be drawn with `TWOUP_DIR` set to it.
#[test]
#[ignore = "uses the network and the account of gh"]
fn live() {
    let root = std::path::PathBuf::from(std::env::var("TWOUP_LIVE").unwrap());
    let github = root.join("github");
    std::fs::create_dir_all(&github).unwrap();
    let (list, _) = crate::github::find().unwrap().inbox().unwrap();
    std::fs::write(github.join("inbox.json"), json!(list).to_string()).unwrap();
    let line = watch(&root, crate::github::find, Arc::new(|| {}));
    for p in list.pulls.iter().take(12) {
        let start = Instant::now();
        line.want.send(Want::Open(p.clone())).unwrap();
        let told = loop {
            let t = line.told.recv_timeout(Duration::from_secs(60)).unwrap();
            if t.pull.number == p.number && t.pull.repo == p.repo {
                break t;
            }
        };
        println!("#{} in {:?}: {:?} captures, trouble {}", p.number, start.elapsed(), told.found.map(|g| g.all.len()), told.trouble.is_some());
    }
}

/// How long a frame takes while going down a list read by [`live`], with what is published and without.
#[test]
#[ignore = "needs what `live` leaves in TWOUP_LIVE"]
fn perf_walk() {
    let root = std::path::PathBuf::from(std::env::var("TWOUP_LIVE").unwrap());
    for run in 0..6 {
        for with in [false, true] {
            let f = Fake::new("p-perf");
            let mut s = f.app();
            s.scale.set(1.0);
            for news in crate::github::kept(&root, 20) {
                s.hear(news);
            }
            let pulls: Vec<_> = (0..s.prs.len()).filter_map(|at| s.on_github(at).cloned()).collect();
            for p in pulls.iter().filter(|_| with) {
                let found = crate::artifacts::kept(&root, p);
                s.take_published(Told { pull: Box::new(p.clone()), found, trouble: None });
            }
            s.open(row(&s, pulls[0].number));
            let mut rt = window(s, (1440.0, 900.0));
            let mut took = Vec::new();
            for i in 0..40 {
                let mut time = |f: &mut dyn FnMut(&mut Rt)| {
                    let start = Instant::now();
                    f(&mut rt);
                    took.push(start.elapsed().as_secs_f64() * 1000.0);
                };
                time(&mut |rt| {
                    rt.key(KeyEvent::from(Key::Text(if i / 10 % 2 == 0 { "j" } else { "k" }.into())));
                    rt.frame(1.0 / 60.0);
                });
                // The captures are read in the background meanwhile, as when someone looks at it.
                for _ in 0..12 {
                    std::thread::sleep(Duration::from_millis(5));
                    time(&mut |rt| {
                        rt.frame(1.0 / 60.0);
                    });
                }
            }
            let mut keys: Vec<f64> = took.iter().step_by(13).copied().collect();
            keys.sort_by(f64::total_cmp);
            took.sort_by(f64::total_cmp);
            println!("run {run}, published {with}: a key takes p50 {:.2} ms, p95 {:.2} ms; the slowest frame {:.2} ms", keys[20], keys[37], took[took.len() - 1]);
        }
    }
}
