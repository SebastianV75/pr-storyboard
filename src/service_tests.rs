//! The service with windows made of a socket, against a stand-in for `gh`.

use super::*;
use crate::github::tests::Fake;
use crate::inbox::{Decision, Shot, Verdict};
use crate::outbox::Act;
use std::time::Instant;

struct End {
    stream: UnixStream,
    /// The answers that came while looking for something else.
    rest: VecDeque<Frame<Down>>,
}

fn start(f: &Fake) -> Arc<Service> {
    github::private(&place(&f.0)).unwrap();
    let bin = f.0.join("gh");
    Service::start(&f.0, move || Some(Gh::at(bin.clone())), false, true)
}

/// Connects without saying anything.
fn wire_to(s: &Arc<Service>) -> UnixStream {
    let (here, there) = UnixStream::pair().unwrap();
    let s = s.clone();
    thread::spawn(move || s.serve(there));
    here.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    here
}

impl End {
    fn new(s: &Arc<Service>, id: &str) -> End {
        let mut stream = wire_to(s);
        stream.write_all(Hello::new(&["window", id]).line().as_bytes()).unwrap();
        assert_eq!(Hello::read(&mut stream).unwrap(), Hello::new(&[]));
        End { stream, rest: VecDeque::new() }
    }

    fn say(&mut self, v: &Up) {
        self.stream.write_all(&wire::pack(v, UP).unwrap()).unwrap();
    }

    /// The first message that is what is looked for. The others stay for later.
    fn find<T>(&mut self, is: impl Fn(&Frame<Down>) -> Option<T>) -> T {
        if let Some((i, v)) = self.rest.iter().enumerate().find_map(|(i, f)| Some((i, is(f)?))) {
            self.rest.remove(i);
            return v;
        }
        loop {
            let f = wire::read(&mut self.stream, DOWN).expect("the service left");
            if let Some(v) = is(&f) {
                return v;
            }
            self.rest.push_back(f);
        }
    }

    fn inbox(&mut self) -> wire::Inbox {
        self.find(|f| if let Frame::Said(Down::Inbox(i)) = f { Some(i.clone()) } else { None })
    }

    fn fate(&mut self, id: &str) -> Fate {
        self.find(|f| match f {
            Frame::Said(Down::Fate(t)) if t.id == id => Some(t.fate.clone()),
            _ => None,
        })
    }

    /// What came of it in the end.
    fn end(&mut self, id: &str) -> Fate {
        loop {
            match self.fate(id) {
                Fate::Sending => {}
                f => return f,
            }
        }
    }

    fn gone(&mut self) -> bool {
        while let Ok(f) = wire::read::<Down>(&mut self.stream, DOWN) {
            self.rest.push_back(f);
        }
        true
    }
}

fn story(root: &Path, repo: &str, pr: u32, revision: u32) -> Story {
    let s = Story {
        owner: None,
        repo: repo.into(),
        pr,
        title: "A title".into(),
        ask: String::new(),
        agent: "Claude".into(),
        revision,
        added: 1,
        before: None,
        after: Some(Shot { file: format!("after-{revision}.png"), size: [2, 2] }),
        regions: Vec::new(),
        named: false,
        metrics: Vec::new(),
    };
    fs::create_dir_all(inbox::folder(root, repo, pr)).unwrap();
    s.save(root).unwrap();
    s
}

fn answer(repo: &str, pr: u32, revision: u32) -> Order {
    let decision = Decision { revision, verdict: Verdict::Changes, requests: vec!["Make it blue".into()], head: None, repo: None, merged: false, only: Vec::new() };
    Order::Answer { repo: repo.into(), pr, revision, decision: Some(decision) }
}

fn merge(f: &Fake) -> Order {
    let i = f.inbox();
    Order::Send(Box::new(Job::new(i.pulls.iter().find(|p| p.number == 4).unwrap(), &i.login, Act::Merge)))
}

fn sent(f: &Fake) -> usize {
    fs::read_to_string(f.0.join("sent")).unwrap_or_default().lines().count()
}

fn arrived(f: &Fate) -> bool {
    matches!(f, Fate::Sent(d) if d.end.is_ok())
}

/// Waits for something that happens on the other side.
fn until(is: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !is() {
        assert!(Instant::now() < end, "it never happened");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn an_answer_reaches_the_agent_and_the_other_windows() {
    let f = Fake::new("service-answer");
    story(&f.0, "shop", 7, 2);
    let s = start(&f);
    let (mut a, mut b) = (End::new(&s, "window-a"), End::new(&s, "window-b"));
    assert_eq!(a.inbox().stories.len(), 1);
    assert_eq!(b.inbox().stories[0].1, None);
    a.say(&Up::Do { id: "answer-1".into(), order: answer("shop", 7, 2) });
    assert!(matches!(a.fate("answer-1"), Fate::Kept(Ok(()))));
    assert_eq!(b.inbox().stories[0].1.as_ref().unwrap().requests, ["Make it blue"]);
    let args = ["--repo", "shop", "--pr", "7"].map(str::to_owned);
    assert_eq!(crate::cli::reply(&args, &f.0), Ok((0, "changes\nMake it blue".into())));
    // A new revision from the agent is told as well, and nobody has answered it.
    story(&f.0, "shop", 7, 3);
    loop {
        let i = b.inbox();
        if i.stories[0].0.revision == 3 {
            assert_eq!(i.stories[0].1, None);
            break;
        }
    }
}

#[test]
fn an_answer_cannot_leave_the_inbox() {
    let f = Fake::new("service-escape");
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    a.say(&Up::Do { id: "answer-1".into(), order: answer("../../outside", 7, 1) });
    // Its folder would be inside, and there is none.
    assert!(matches!(a.fate("answer-1"), Fate::Kept(Err(_))));
    for file in ["../secret", "/etc/passwd", "story.json", "after-1.png/../../secret", "after-9.png"] {
        story(&f.0, "shop", 7, 1);
        fs::write(f.0.join("secret"), "x").unwrap();
        let name = Name { repo: "shop".into(), pr: 7, file: file.into() };
        a.say(&Up::Shot(name.clone()));
        a.find(|f| matches!(f, Frame::Said(Down::NoShot { name: n, .. }) if *n == name).then_some(()));
    }
}

#[test]
fn a_story_cannot_point_at_another_file() {
    let f = Fake::new("service-link");
    let mut t = story(&f.0, "shop", 7, 1);
    let dir = inbox::folder(&f.0, "shop", 7);
    fs::write(f.0.join("secret"), "x").unwrap();
    std::os::unix::fs::symlink(f.0.join("secret"), dir.join("after-1.png")).unwrap();
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    for file in ["after-1.png", "../secret"] {
        t.after = Some(Shot { file: file.into(), size: [2, 2] });
        t.save(&f.0).unwrap();
        a.say(&Up::Shot(Name { repo: "shop".into(), pr: 7, file: file.into() }));
        a.find(|f| matches!(f, Frame::Said(Down::NoShot { .. })).then_some(()));
    }
}

#[test]
fn a_capture_arrives_whole_with_other_things_in_between() {
    let f = Fake::new("service-shot");
    story(&f.0, "shop", 7, 1);
    let bytes: Vec<u8> = (0..PIECE * 40 + 17).map(|i| (i * 7 % 251) as u8).collect();
    fs::write(inbox::folder(&f.0, "shop", 7).join("after-1.png"), &bytes).unwrap();
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    a.say(&Up::Shot(Name { repo: "shop".into(), pr: 7, file: "after-1.png".into() }));
    let size = a.find(|f| if let Frame::Said(Down::Shot { size, .. }) = f { Some(*size) } else { None });
    assert_eq!(size, bytes.len() as u64);
    a.say(&Up::Ping);
    let (mut got, mut pong) = (Vec::new(), None);
    while got.len() < bytes.len() {
        match wire::read(&mut a.stream, DOWN).unwrap() {
            Frame::Piece(p) => got.extend(p),
            Frame::Said(Down::Pong) => pong = Some(got.len()),
            _ => {}
        }
    }
    assert!(got == bytes);
    // It didn't wait for the whole capture. What fits in the socket was already on its way.
    assert!(pong.is_some_and(|at| at < bytes.len()), "{pong:?}");
}

#[test]
fn a_decision_that_comes_twice_is_sent_once() {
    let f = Fake::new("service-twice");
    f.set("slow", "0.3");
    let order = merge(&f);
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    for _ in 0..3 {
        a.say(&Up::Do { id: "decision-1".into(), order: order.clone() });
    }
    assert!(arrived(&a.end("decision-1")));
    a.say(&Up::Do { id: "decision-1".into(), order: order.clone() });
    assert!(arrived(&a.end("decision-1")));
    assert_eq!(sent(&f), 1);
    // Not even by a service that starts later.
    drop(a);
    drop(s);
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    a.say(&Up::Do { id: "decision-1".into(), order });
    assert!(arrived(&a.end("decision-1")));
    assert_eq!(sent(&f), 1);
}

#[test]
fn a_window_that_was_cut_off_finds_out_what_happened() {
    let f = Fake::new("service-cut");
    f.set("slow", "0.3");
    let order = merge(&f);
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    a.say(&Up::Do { id: "decision-1".into(), order });
    assert!(matches!(a.fate("decision-1"), Fate::Sending));
    a.stream.shutdown(Shutdown::Both).unwrap();
    let mut a = End::new(&s, "window-a");
    a.say(&Up::Ask(vec!["decision-1".into()]));
    assert!(arrived(&a.end("decision-1")));
    assert_eq!(sent(&f), 1);
}

#[test]
fn a_decision_that_never_came_cannot_come_later() {
    let f = Fake::new("service-never");
    let order = merge(&f);
    let s = start(&f);
    let mut old = End::new(&s, "window-a");
    // It is in before the other one comes.
    old.inbox();
    let mut new = End::new(&s, "window-a");
    new.say(&Up::Ask(vec!["decision-1".into()]));
    assert!(matches!(new.fate("decision-1"), Fate::Never(_)));
    // The first connection is closed, and it would not be listened to if it weren't.
    let _ = old.stream.write_all(&wire::pack(&Up::Do { id: "decision-1".into(), order: order.clone() }, UP).unwrap());
    assert!(old.gone());
    new.say(&Up::Do { id: "decision-1".into(), order });
    assert!(matches!(new.fate("decision-1"), Fate::Never(_)));
    assert_eq!(sent(&f), 0);
}

#[test]
fn what_a_closed_window_never_heard_is_told_to_the_next_one() {
    let f = Fake::new("service-unheard");
    f.set("slow", "0.2");
    f.set("write", "405");
    let order = merge(&f);
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    a.say(&Up::Do { id: "decision-1".into(), order });
    assert!(matches!(a.fate("decision-1"), Fate::Sending));
    drop(a);
    until(|| lock(&s.state).sending == 0);
    let mut b = End::new(&s, "window-b");
    assert!(matches!(b.fate("decision-1"), Fate::Sent(d) if d.end.is_err()));
    b.say(&Up::Heard(vec!["decision-1".into()]));
    b.say(&Up::Ping);
    b.find(|f| matches!(f, Frame::Said(Down::Pong)).then_some(()));
    let mut c = End::new(&s, "window-c");
    c.say(&Up::Ping);
    c.find(|f| matches!(f, Frame::Said(Down::Pong)).then_some(()));
    assert!(!c.rest.iter().any(|f| matches!(f, Frame::Said(Down::Fate(_)))));
}

#[test]
fn a_service_that_ended_while_sending_says_that_it_does_not_know() {
    let f = Fake::new("service-lost");
    github::private(&place(&f.0)).unwrap();
    let told = Told { id: "decision-1".into(), repo: "SebastianV75/twoup".into(), number: 4, act: Some(Act::Merge), fate: Fate::Sending };
    Journal::open(Some(place(&f.0))).add("window-a", vec![told]).unwrap();
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    a.say(&Up::Ask(vec!["decision-1".into()]));
    assert!(matches!(a.fate("decision-1"), Fate::Lost));
    assert_eq!(sent(&f), 0);
}

#[test]
fn nothing_is_sent_if_it_cannot_be_written_down() {
    let f = Fake::new("service-full");
    let order = merge(&f);
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    a.inbox();
    fs::remove_dir_all(place(&f.0)).unwrap();
    a.say(&Up::Do { id: "decision-1".into(), order });
    assert!(matches!(a.fate("decision-1"), Fate::Never(why) if !why.is_empty()));
    assert_eq!(sent(&f), 0);
}

/// A disk that works again doesn't bring back what was said to be over.
#[test]
fn what_was_not_sent_stays_that_way() {
    let f = Fake::new("service-recovers");
    let order = merge(&f);
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    a.inbox();
    fs::remove_dir_all(place(&f.0)).unwrap();
    a.say(&Up::Do { id: "decision-1".into(), order: order.clone() });
    assert!(matches!(a.fate("decision-1"), Fate::Never(_)));
    github::private(&place(&f.0)).unwrap();
    a.say(&Up::Do { id: "decision-1".into(), order });
    assert!(matches!(a.fate("decision-1"), Fate::Never(_)));
    assert_eq!(sent(&f), 0);
}

#[test]
fn a_journal_that_cannot_be_read_never_says_that_nothing_was_sent() {
    let f = Fake::new("service-torn");
    github::private(&place(&f.0)).unwrap();
    f.set("service/orders.json", "");
    for _ in 0..2 {
        let s = start(&f);
        let mut a = End::new(&s, "window-a");
        let id = format!("decision-{}", Arc::as_ptr(&s) as usize);
        a.say(&Up::Ask(vec![id.clone()]));
        assert!(matches!(a.fate(&id), Fate::Lost));
    }
}

#[test]
fn what_nobody_heard_is_kept_however_much_comes_after() {
    let f = Fake::new("service-owed");
    github::private(&place(&f.0)).unwrap();
    let told = |id: String, fate| Told { id, repo: "shop".into(), number: 1, act: None, fate };
    let mut j = Journal::open(Some(place(&f.0)));
    j.add("window-a", vec![told("lost".into(), Fate::Lost)]).unwrap();
    inbox::LATER.set(30 * 86_400);
    for i in 0..5 {
        j.add("window-a", (0..64).map(|n| told(format!("{i}-{n}"), Fate::Kept(Ok(())))).collect()).unwrap();
    }
    assert!(matches!(j.of("lost").unwrap().fate, Fate::Lost));
    assert!(j.of("0-0").is_none() && j.of("4-63").is_some());
    j.heard(&["lost".into()]);
    inbox::LATER.set(60 * 86_400);
    j.add("window-a", vec![told("new".into(), Fate::Lost)]).unwrap();
    inbox::LATER.set(0);
    assert!(j.of("lost").is_none() && j.of("new").is_some());
}

#[test]
fn a_window_that_is_behind_cannot_replace_a_newer_answer() {
    let f = Fake::new("service-behind");
    story(&f.0, "shop", 7, 2);
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    a.say(&Up::Do { id: "answer-1".into(), order: answer("shop", 7, 2) });
    assert!(matches!(a.fate("answer-1"), Fate::Kept(Ok(()))));
    a.say(&Up::Do { id: "answer-2".into(), order: answer("shop", 7, 1) });
    assert!(matches!(a.fate("answer-2"), Fate::Kept(Err(_))));
    let back = |revision| Order::Answer { repo: "shop".into(), pr: 7, revision, decision: None };
    a.say(&Up::Do { id: "answer-3".into(), order: back(1) });
    assert!(matches!(a.fate("answer-3"), Fate::Kept(Err(_))));
    let args = ["--repo", "shop", "--pr", "7"].map(str::to_owned);
    assert_eq!(crate::cli::reply(&args, &f.0), Ok((0, "changes\nMake it blue".into())));
    a.say(&Up::Do { id: "answer-4".into(), order: back(2) });
    assert!(matches!(a.fate("answer-4"), Fate::Kept(Ok(()))));
}

#[test]
fn a_decision_that_is_not_understood_ends_the_connection_so_the_window_asks() {
    let f = Fake::new("service-odd");
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    a.stream.write_all(&wire::pack(&serde_json::json!({ "Later": 1 }), UP).unwrap()).unwrap();
    a.say(&Up::Ping);
    a.find(|f| matches!(f, Frame::Said(Down::Pong)).then_some(()));
    a.stream.write_all(&wire::pack(&serde_json::json!({ "Do": { "id": "decision-1", "order": "Later" } }), UP).unwrap()).unwrap();
    assert!(a.gone());
    let mut a = End::new(&s, "window-a");
    a.say(&Up::Ask(vec!["decision-1".into()]));
    assert!(matches!(a.fate("decision-1"), Fate::Never(_)));
}

#[test]
fn a_number_that_is_too_large_hides_only_its_own_story() {
    let f = Fake::new("service-number");
    story(&f.0, "shop", 7, 1);
    let mut odd = story(&f.0, "shop", 8, 1);
    odd.metrics.push(inbox::Number { name: "Size".into(), before: 1.0, after: 7.5, unit: "KB".into(), up: false });
    odd.save(&f.0).unwrap();
    let at = inbox::folder(&f.0, "shop", 8).join("story.json");
    fs::write(&at, fs::read_to_string(&at).unwrap().replace("7.5", "1e300")).unwrap();
    let s = start(&f);
    let i = End::new(&s, "window-a").inbox();
    assert_eq!(i.stories.iter().map(|s| s.0.pr).collect::<Vec<_>>(), [7]);
}

#[test]
fn only_the_last_one_asked_for_waits() {
    let w = Wanted::default();
    let f = Fake::new("service-wanted");
    let pulls = f.inbox().pulls;
    assert!(matches!(w.next(Duration::ZERO), Err(RecvTimeoutError::Timeout)));
    for p in &pulls {
        w.put(Some(p.clone()));
    }
    assert!(w.next(Duration::ZERO).unwrap().same(pulls.last().unwrap()));
    assert!(matches!(w.next(Duration::ZERO), Err(RecvTimeoutError::Timeout)));
    w.put(None);
    assert!(matches!(w.next(Duration::from_secs(20)), Err(RecvTimeoutError::Disconnected)));
}

#[test]
fn one_that_retires_finishes_and_takes_nothing_new() {
    let f = Fake::new("service-retire");
    f.set("slow", "0.4");
    let order = merge(&f);
    let s = start(&f);
    let mut a = End::new(&s, "window-a");
    a.say(&Up::Do { id: "decision-1".into(), order: order.clone() });
    assert!(matches!(a.fate("decision-1"), Fate::Sending));
    let ask = |version: &str| {
        let mut w = wire_to(&s);
        w.write_all(format!("twoup 9 {version} retire\n").as_bytes()).unwrap();
        Hello::read(&mut w).unwrap();
        End { stream: w, rest: VecDeque::new() }.gone();
    };
    ask("0.0.1");
    assert!(!lock(&s.state).closing);
    ask("99.0.0");
    assert!(lock(&s.state).closing);
    a.say(&Up::Do { id: "decision-2".into(), order });
    assert!(matches!(a.fate("decision-2"), Fate::Never(_)));
    s.rest(Duration::from_secs(60));
    assert!(arrived(&a.end("decision-1")));
    assert!(a.gone());
    assert_eq!(sent(&f), 1);
}

#[test]
fn a_window_with_another_protocol_is_told_which_one_this_is() {
    let f = Fake::new("service-protocol");
    let s = start(&f);
    let mut w = wire_to(&s);
    w.write_all(b"twoup 99 9.0.0 window window-a\n").unwrap();
    assert_eq!(Hello::read(&mut w).unwrap().protocol, wire::PROTOCOL);
    assert!(End { stream: w, rest: VecDeque::new() }.gone());
    assert!(lock(&s.state).windows.is_empty());
}

#[test]
fn what_makes_no_sense_ends_only_its_own_connection() {
    let f = Fake::new("service-noise");
    let s = start(&f);
    let mut fine = End::new(&s, "window-a");
    for noise in [&b"GET / HTTP/1.1\r\n\r\n"[..], b"twoup 1 0.1.0 window\n", b"twoup 1 0.1.0 window window-b\n\xff\xff\xff\xffj", b"twoup 1 0.1.0 window window-c\n\0\0\0\x01bx"] {
        let mut w = wire_to(&s);
        w.write_all(noise).unwrap();
        w.shutdown(Shutdown::Write).unwrap();
        assert!(End { stream: w, rest: VecDeque::new() }.gone());
    }
    fine.say(&Up::Ping);
    fine.find(|f| matches!(f, Frame::Said(Down::Pong)).then_some(()));
    until(|| lock(&s.state).windows.len() == 1);
}

#[test]
fn it_reads_github_for_whoever_looks_and_shares_what_was_seen() {
    let f = Fake::new("service-github");
    let s = start(&f);
    let (mut a, mut b) = (End::new(&s, "window-a"), End::new(&s, "window-b"));
    let list = |e: &mut End| e.find(|f| if let Frame::Said(Down::List(i)) = f { Some(i.clone()) } else { None });
    let i = list(&mut a);
    assert_eq!(list(&mut b), i);
    assert_eq!(f.calls().len(), 1, "one look for both");
    let p = i.pulls[0].clone();
    a.say(&Up::Want(Box::new(p.clone())));
    let kept = a.find(|f| if let Frame::Said(Down::Open { pull, kept: Some(k), .. }) = f { Some((pull.number, k.detail().files.len())) } else { None });
    assert_eq!(kept, (p.number, 2));
    let seen = crate::flow::Seen::new(Some(&p), 0, inbox::now());
    a.say(&Up::Mark { key: "a/b#1".into(), seen: seen.clone() });
    b.find(|f| matches!(f, Frame::Said(Down::Seen(m)) if m.get("a/b#1") == Some(&seen)).then_some(()));
    assert_eq!(inbox::seen(&f.0).get("a/b#1"), Some(&seen));
}

#[test]
fn it_rests_only_when_everybody_left() {
    let f = Fake::new("service-rest");
    let s = start(&f);
    let a = End::new(&s, "window-a");
    until(|| lock(&s.state).windows.len() == 1);
    let done = thread::spawn({
        let s = s.clone();
        move || s.rest(Duration::from_millis(50))
    });
    thread::sleep(Duration::from_millis(200));
    assert!(!done.is_finished());
    drop(a);
    done.join().unwrap();
    // One that comes right then is let go of, and starts the next service.
    let mut w = wire_to(&s);
    w.write_all(Hello::new(&["window", "window-b"]).line().as_bytes()).unwrap();
    Hello::read(&mut w).unwrap();
    assert!(End { stream: w, rest: VecDeque::new() }.gone());
}
