//! What is asked of the system. Nothing here shows a notification.

use super::*;
use crate::github::{Ci, Fits, Inbox, News, Pull};
use crate::github::tests::{Fake, Rt, press, row, settled, window};
use crate::inbox::{self, Story};

fn blank() -> Story {
    serde_json::from_str(r#"{"repo":"","pr":0,"title":"","ask":"","agent":"","revision":0,"added":0,"metrics":[{"name":"Load","before":2,"after":1,"unit":"s","up":false}]}"#).unwrap()
}

struct Desk {
    fake: Fake,
    rt: Rt,
    said: Receiver<Say>,
    tell: Sender<Heard>,
}

impl Desk {
    /// The window, open on a list that was read before and with another window in front.
    fn new(name: &str) -> Desk {
        let fake = Fake::new(name);
        let mut s = fake.app();
        let (say, said) = channel();
        let (tell, heard) = channel();
        s.notices = Notices { on: true, line: Some(Line { say, heard }), ..Notices::default() };
        s.loaded = true;
        tell.send(Heard::Works(true)).unwrap();
        s.hear(News::Inbox(fake.inbox()));
        let mut d = Desk { fake, rt: window(s, (1440.0, 900.0)), said, tell };
        d.hide();
        d
    }

    fn hide(&mut self) {
        self.rt.window_focus(false);
        self.rt.set_live_visible(false);
        self.pass();
    }

    fn show(&mut self) {
        self.rt.set_live_visible(true);
        self.rt.window_focus(true);
        self.pass();
    }

    /// Long enough for what is gathered to be said.
    fn pass(&mut self) {
        for _ in 0..5 {
            settled(&mut self.rt);
        }
    }

    fn said(&self) -> Vec<Say> {
        self.said.try_iter().filter(|s| !matches!(s, Say::Later | Say::Here(_))).collect()
    }

    fn posted(&self) -> Vec<Note> {
        self.said().into_iter().filter_map(|s| if let Say::Post(n) | Say::Fewer(n) = s { Some(n) } else { None }).collect()
    }

    /// Reads the list again, with a change.
    fn read(&mut self, change: impl FnOnce(&mut Inbox)) {
        let mut i = self.fake.inbox();
        change(&mut i);
        self.rt.update(move |s, _| {
            s.hear(News::Inbox(i));
        });
        self.pass();
    }

    fn story(&mut self, pr: u32, revision: u32, title: &str) {
        let story = Story { repo: "ana/shop".into(), pr, title: title.into(), revision, agent: "Claude Code".into(), added: inbox::now(), ..blank() };
        self.rt.update(move |s, _| {
            let mut all: Vec<Story> = s.stories.iter().filter(|o| o.pr != pr).cloned().collect();
            all.push(story);
            s.receive(all);
        });
        self.pass();
    }
}

fn needing(d: &Desk) -> Vec<u32> {
    let s = &d.rt.state;
    (PRS.len()..s.prs.len()).filter(|&at| s.group(at) == Some(Group::Decide)).map(|at| s.prs[at].id).collect()
}

fn pushed(p: &mut Pull, sha: &str) {
    p.head_sha = sha.into();
}

#[test]
fn each_revision_that_needs_someone_is_said_once() {
    let mut d = Desk::new("notify-once");
    assert_eq!(d.said(), [], "what was there when it opened is no news");
    d.story(901, 1, "Show the <b>total</b>\n");
    assert_eq!(d.posted(), [Note { title: "shop #901 needs you".into(), body: "Show the <b>total</b>".into(), opens: d.rt.state.prs.last().unwrap().key() }]);
    // Reading the same again says nothing.
    d.story(901, 1, "Show the <b>total</b>\n");
    d.read(|_| {});
    assert_eq!(d.posted(), []);
    d.story(901, 2, "Show the total");
    assert_eq!(d.posted().len(), 1);
}

#[test]
fn what_is_being_looked_at_is_not_said_then_or_later() {
    let mut d = Desk::new("notify-here");
    d.show();
    d.said();
    d.story(901, 1, "One");
    d.hide();
    assert_eq!(d.posted(), []);

    // The one that is open is on screen even if another window is in use.
    d.rt.update(|s, _| {
        let at = s.prs.len() - 1;
        s.open(at);
    });
    d.rt.set_live_visible(true);
    d.story(901, 2, "One");
    assert_eq!(d.posted(), []);
    d.story(902, 1, "Two");
    assert_eq!(d.posted().len(), 1);

    // Coming back takes the notification away.
    d.show();
    assert_eq!(d.said(), [Say::Clear]);
    d.hide();
    assert_eq!(d.said(), []);
}

#[test]
fn those_that_come_together_are_one_and_the_next_one_counts_them() {
    let mut d = Desk::new("notify-many");
    let story = |pr: u32| Story { repo: "ana/shop".into(), pr, title: format!("Number {pr}"), revision: 1, added: inbox::now(), ..blank() };
    d.rt.update(move |s, _| {
        s.receive((901..=904).map(story).collect());
    });
    d.pass();
    let all = d.posted();
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].title.as_str(), all[0].body.as_str()), ("4 pull requests need you", "shop #904: Number 904\nshop #903: Number 903\nshop #902: Number 902\nand 1 more"));
    d.story(905, 1, "Number 905");
    assert_eq!(d.posted()[0].title, "5 pull requests need you");
}

#[test]
fn one_that_stops_waiting_is_said_and_one_that_no_longer_needs_anyone_is_not() {
    let mut d = Desk::new("notify-checks");
    let number = needing(&d)[0];
    let at = row(&d.rt.state, number);
    let of = |i: &mut Inbox, f: &dyn Fn(&mut Pull)| i.pulls.iter_mut().filter(|p| p.number == number).for_each(f);
    // A push whose checks are running waits, and needs someone when they end.
    d.read(|i| of(i, &|p| {
        pushed(p, "new");
        (p.ci, p.fits) = (Ci::Running, Fits::Yes);
    }));
    d.said();
    let waits = d.rt.state.group(at) == Some(Group::Waiting);
    d.read(|i| of(i, &|p| pushed(p, "new")));
    assert_eq!(d.posted().len(), usize::from(waits));
    assert!(waits);
    // Closed on GitHub: nothing to come back for.
    d.read(|i| i.pulls.retain(|p| p.number != number));
    assert_eq!(d.said(), [Say::Clear]);
}

#[test]
fn they_can_be_turned_off_and_it_is_remembered() {
    let mut d = Desk::new("notify-off");
    let root = d.fake.0.clone();
    assert!(chosen(&root));
    d.show();
    d.rt.update(|s, _| s.toggle_notices());
    assert!(!chosen(&root) && !d.rt.state.notices.on());
    d.hide();
    assert_eq!(d.rt.state.github.look, Look::Away, "nobody would hear of what is read");
    d.story(901, 1, "One");
    d.show();
    d.rt.update(|s, _| s.toggle_notices());
    d.hide();
    assert_eq!((d.said(), d.rt.state.github.look), (vec![Say::Off, Say::Ask], Look::Aside));
    assert!(chosen(&root));

    // The system has the last word.
    d.tell.send(Heard::Denied).unwrap();
    d.pass();
    assert!(!d.rt.state.notices.on() && d.rt.state.problem.is_some());
    d.rt.update(|s, _| {
        s.problem = None;
        s.toggle_notices();
    });
    d.tell.send(Heard::Works(false)).unwrap();
    d.pass();
    assert!(!d.rt.state.notices.on() && d.rt.state.problem.is_some());
}

#[test]
fn pressing_it_opens_that_one_and_keeps_what_was_being_written() {
    let mut d = Desk::new("notify-press");
    d.story(901, 1, "One");
    d.show();
    let at = d.rt.state.prs.len() - 1;
    let key = d.rt.state.prs[at].key();
    let before = d.rt.state.sel;
    assert_ne!(before, at);
    press(&mut d.rt, "r");
    d.rt.update(move |s, _| {
        s.note = rune::TextEdit::new("Half a thought");
        assert!(!s.open_noticed("not there") && !s.open_noticed("hop-901"));
        assert_eq!(s.sel, before);
        assert!(s.open_noticed(key.strip_prefix("ana/").unwrap()), "it was said before its owner was known");
        assert_eq!(s.sel, at);
        assert!(s.drafts.contains_key(&before));
    });
}

#[test]
fn a_press_waits_for_the_list_but_not_forever() {
    let mut d = Desk::new("notify-early");
    d.story(901, 1, "One");
    let key = d.rt.state.prs.last().unwrap().key().replace("901", "950");
    let wait = |d: &mut Desk, key: String| d.rt.update(move |s, _| s.notices.wanted = Some((key, f64::MAX)));
    wait(&mut d, key.clone());
    d.pass();
    assert!(d.rt.state.notices.wanted.is_some(), "it isn't in the list yet");
    d.story(950, 1, "Late");
    assert_eq!((d.rt.state.sel, d.rt.state.notices.wanted.is_none()), (d.rt.state.prs.iter().position(|p| p.id == 950).unwrap(), true));

    let sel = d.rt.state.sel;
    // The one of before is in the list by now, but too late.
    let first = key.replace("950", "901");
    assert!(d.rt.state.prs.iter().any(|p| p.key() == first));
    d.rt.update(move |s, _| s.notices.wanted = Some((first, 0.0)));
    d.pass();
    assert_eq!((d.rt.state.sel, d.rt.state.notices.wanted.is_none()), (sel, true));
}

#[test]
fn the_first_read_of_github_does_not_hide_a_new_revision() {
    let mut d = Desk::new("notify-first");
    d.story(901, 1, "One");
    d.story(902, 1, "Two");
    d.show();
    d.rt.update(|s, _| s.github.inbox = None);
    d.hide();
    d.said();
    let inbox = d.fake.inbox();
    let of = |pr, revision| Story { repo: "ana/shop".into(), pr, title: "One".into(), revision, agent: "Claude Code".into(), added: inbox::now(), ..blank() };
    let all = vec![of(901, 2), of(902, 1)];
    d.rt.update(move |s, _| {
        s.receive(all);
        s.hear(News::Inbox(inbox));
    });
    d.pass();
    let said = d.posted();
    assert_eq!(said.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(), ["shop #901 needs you"]);
}

#[test]
fn what_is_on_the_desktop_stops_counting_one_that_was_dealt_with() {
    let mut d = Desk::new("notify-fewer");
    let story = |pr: u32| Story { repo: "ana/shop".into(), pr, title: format!("Number {pr}"), revision: 1, added: inbox::now(), ..blank() };
    let some = move |d: &mut Desk, prs: std::ops::RangeInclusive<u32>| {
        d.rt.update(move |s, _| {
            s.receive(prs.map(story).collect());
        });
        d.pass();
    };
    some(&mut d, 901..=903);
    assert_eq!(d.posted()[0].title, "3 pull requests need you");
    some(&mut d, 901..=902);
    assert!(matches!(&d.said()[..], [Say::Fewer(n)] if n.title == "2 pull requests need you"), "it doesn't come back if it was dismissed");
    // One is opened on screen without the window being in use.
    d.rt.update(|s, _| {
        let at = s.prs.iter().position(|p| p.id == 902).unwrap();
        s.open(at);
    });
    d.rt.set_live_visible(true);
    d.pass();
    assert_eq!(d.posted().iter().map(|n| n.title.as_str()).collect::<Vec<_>>(), ["shop #901 needs you"]);
}

#[test]
fn one_window_is_enough() {
    let fake = Fake::new("notify-two");
    let first = alone(&fake.0);
    assert!(first.is_some() && alone(&fake.0).is_none());
    drop(first);
    assert!(alone(&fake.0).is_some());
}

#[test]
fn the_evidence_and_the_commit_of_one_delivery_are_said_once() {
    let mut d = Desk::new("notify-delivery");
    let (number, repo) = {
        let i = d.fake.inbox();
        (needing(&d)[0], i.pulls.iter().find(|p| p.number == needing(&d)[0]).unwrap().repo.clone())
    };
    let sent = |d: &mut Desk, revision: u32| {
        let story = Story { repo: repo.clone(), pr: number, title: "Total".into(), revision, added: inbox::now(), ..blank() };
        d.rt.update(move |s, _| {
            s.receive(vec![story]);
        });
        d.pass();
    };
    let head = |sha: &'static str| move |i: &mut Inbox| i.pulls.iter_mut().filter(|p| p.number == number).for_each(|p| pushed(p, sha));
    sent(&mut d, 1);
    assert_eq!(d.posted().len(), 1);
    // GitHub tells of the push minutes later.
    d.read(head("two"));
    assert_eq!(d.said(), []);
    sent(&mut d, 2);
    assert_eq!(d.posted().len(), 1);
    d.read(head("three"));
    assert_eq!(d.said(), []);
    // Merged there, or out of its list, and back.
    d.read(|i| i.pulls.retain(|p| p.number != number));
    assert_eq!(d.said(), []);
    d.read(head("three"));
    assert_eq!(d.said(), []);
}

#[test]
fn checks_that_start_late_are_said_when_they_end() {
    let mut d = Desk::new("notify-late-checks");
    let number = needing(&d)[0];
    let ci = |ci: Ci| move |i: &mut Inbox| i.pulls.iter_mut().filter(|p| p.number == number).for_each(|p| {
        pushed(p, "new");
        (p.ci, p.fits) = (ci, Fits::Yes);
    });
    d.read(ci(Ci::None));
    assert_eq!(d.posted().len(), 1);
    d.read(ci(Ci::Running));
    assert_eq!(d.said(), [Say::Clear]);
    d.read(ci(Ci::Pass));
    assert_eq!(d.posted().len(), 1);
}

#[test]
fn what_came_before_the_service_is_said_when_it_is_there() {
    let mut d = Desk::new("notify-service");
    d.tell.send(Heard::Works(false)).unwrap();
    d.pass();
    assert_eq!(d.rt.state.github.look, Look::Away);
    d.story(901, 1, "One");
    assert_eq!(d.said(), []);
    d.tell.send(Heard::Works(true)).unwrap();
    d.pass();
    assert_eq!((d.posted().len(), d.rt.state.github.look), (1, Look::Aside));
}

#[test]
fn another_window_can_have_seen_it_or_turned_them_off() {
    let mut d = Desk::new("notify-others");
    let root = d.fake.0.clone();
    assert!(!in_use(&root));
    let (one, two) = (using(&root), using(&root));
    assert!(one.is_some() && two.is_some() && in_use(&root));
    drop((one, two));
    assert!(!in_use(&root));

    d.story(901, 1, "One");
    d.said();
    d.tell.send(Heard::Seen).unwrap();
    d.pass();
    assert_eq!((d.said(), d.rt.state.notices.unseen.len()), (vec![], 0));
    d.tell.send(Heard::Off).unwrap();
    d.story(902, 1, "Two");
    assert!(d.said().is_empty() && !d.rt.state.notices.on());
}

#[test]
fn a_program_being_started_does_not_keep_a_window_in_use() {
    let d = Desk::new("notify-copies");
    let root = &d.fake.0;
    // What a program has between being started and running: a copy of every file that was open.
    let copy = |h: &Option<Hold>| h.as_ref().unwrap().0.try_clone().unwrap();
    let (one, two) = (using(root), using(root));
    let copies = (copy(&one), copy(&two));
    drop(one);
    assert!(in_use(root), "the other window still is");
    drop(two);
    assert!(!in_use(root));
    // The turn to notify goes to the next window right away too.
    let mine = alone(root);
    let turn = copy(&mine);
    assert!(alone(root).is_none());
    drop(mine);
    assert!(alone(root).is_some());
    drop((copies, turn));
}

#[test]
fn a_denied_permission_shows_on_the_bell_without_an_interruption() {
    let mut d = Desk::new("notify-denied");
    d.tell.send(Heard::Denied).unwrap();
    d.pass();
    assert!(!d.rt.state.notices.on() && d.rt.state.problem.is_none());
    // Allowed since, in the settings of the system.
    d.tell.send(Heard::Works(true)).unwrap();
    d.pass();
    assert!(d.rt.state.notices.on());
}

#[test]
fn evidence_that_was_deleted_and_sent_again_is_said_once() {
    let mut d = Desk::new("notify-deleted");
    for revision in [2, 1] {
        d.story(901, revision, "One");
        assert_eq!(d.posted().len(), 1);
        d.rt.update(|s, _| {
            s.receive(vec![]);
        });
        d.pass();
        d.said();
        d.story(901, 1, "One");
        assert_eq!(d.posted().len(), 1);
        for _ in 0..3 {
            d.pass();
        }
        assert_eq!(d.said(), []);
        // Another revision without deleting it, lower than the last one.
        d.story(901, 3, "One");
        d.story(901, 1, "One");
        assert_eq!(d.posted().len(), 2);
        d.pass();
        assert_eq!(d.said(), []);
        d.rt.update(|s, _| {
            s.receive(vec![]);
        });
        d.pass();
        d.said();
    }
}

#[test]
fn a_request_solved_without_a_push_is_said() {
    let mut d = Desk::new("notify-solved");
    let mut i = d.fake.inbox();
    let mut now = |d: &mut Desk, ci: Ci| {
        i.pulls[0].ci = ci;
        let i = i.clone();
        d.rt.update(move |s, _| {
            s.hear(News::Inbox(i.clone()));
        });
        d.pass();
    };
    now(&mut d, Ci::Fail);
    d.rt.update(|s, _| {
        s.open(row(s, 4));
        s.start_request();
        s.send();
    });
    d.pass();
    d.said();
    now(&mut d, Ci::Running);
    assert!(d.posted().is_empty());
    // As reading the list does when it says so.
    let dir = inbox::folder(&d.fake.0, "SebastianV75/twoup", 4);
    inbox::retire(&dir, &inbox::read(&dir.join("decision.json")).unwrap()).unwrap();
    now(&mut d, Ci::Pass);
    assert_eq!(d.posted().iter().map(|n| n.title.as_str()).collect::<Vec<_>>(), ["twoup #4 needs you"]);
}
