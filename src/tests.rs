use super::*;
use rune::{Env, Runtime};

type Rt = Runtime<App>;

fn start_at(size: (f32, f32)) -> Rt {
    let mut rt = Runtime::new(App::new(), view::view, size, Env::new(true, 1.0));
    rt.on_key = Some(on_key);
    settle(&mut rt);
    rt
}

fn start() -> Rt {
    start_at((1440.0, 900.0))
}

fn settle(rt: &mut Rt) {
    for _ in 0..90 {
        rt.frame(1.0 / 60.0);
    }
}

fn press(rt: &mut Rt, k: &str) {
    rt.key(KeyEvent::from(Key::Text(k.into())));
    settle(rt);
}

fn click(rt: &mut Rt, key: &str) {
    rt.click(key);
    settle(rt);
}

fn rect(rt: &Rt, key: &str) -> [f32; 4] {
    rt.presented(key).unwrap_or_else(|| panic!("{key} is not on screen")).0
}

fn id(rt: &Rt) -> u32 {
    rt.state.pr().id
}

#[test]
fn keys_walk_the_list_in_the_order_it_is_drawn() {
    let mut rt = start();
    let mut seen = vec![id(&rt)];
    for _ in 0..PRS.len() {
        press(&mut rt, "j");
        if seen.last() != Some(&id(&rt)) {
            seen.push(id(&rt));
        }
    }
    assert_eq!(seen.len(), PRS.len());
    let ys: Vec<f32> = seen.iter().map(|i| rect(&rt, &format!("pr-{i}"))[1]).collect();
    assert!(ys.is_sorted(), "{ys:?}");
    press(&mut rt, "k");
    assert_eq!(id(&rt), seen[seen.len() - 2]);
}

#[test]
fn every_finding_points_somewhere_visible() {
    for (i, p) in PRS.iter().enumerate() {
        for (f, finding) in p.findings.iter().enumerate() {
            let mut s = App::new();
            s.open(i);
            s.point(f);
            assert_eq!((s.focus, s.tab), (f, finding.evidence));
            if let Evidence::Interface(c) = s.evidence() {
                let m = capture::marks(c).iter().find(|m| m.finding == Some(f)).expect("a mark on the capture");
                assert!(s.split <= m.rect[0] / capture::W, "#{} finding {f} is behind the before side", p.id);
            }
        }
        for &(file, line, f) in p.notes {
            assert!(f < p.findings.len() && file < p.code.len());
            assert!((line as usize) <= p.code[file].2.lines().count(), "#{} note is past the end of the file", p.id);
        }
    }
}

#[test]
fn clicking_a_finding_moves_the_focus_to_its_evidence() {
    let mut rt = start();
    click(&mut rt, "pr-317");
    click(&mut rt, "finding-1");
    assert_eq!(rt.state.focus, 1);
    assert!(matches!(rt.state.evidence(), Evidence::Code));
    press(&mut rt, "n");
    assert!(matches!(rt.state.evidence(), Evidence::Performance(_)));
}

#[test]
fn the_divider_follows_the_pointer() {
    let mut rt = start();
    let [x, y, w, h] = rect(&rt, "compare");
    rt.pointer_down(x + w * 0.5, y + h * 0.5);
    rt.frame(1.0 / 60.0);
    rt.pointer_move(x + w * 0.2, y + h * 0.5);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x + w * 0.2, y + h * 0.5);
    settle(&mut rt);
    assert!((rt.state.split - 0.2).abs() < 0.01, "{}", rt.state.split);
}

#[test]
fn merging_with_findings_asks_first_and_can_be_undone() {
    let mut rt = start();
    press(&mut rt, "m");
    assert!(rt.state.confirming);
    assert_eq!(rt.state.count(None), PRS.len());
    press(&mut rt, "m");
    assert_eq!(rt.state.count(None), PRS.len() - 1);
    assert_ne!(id(&rt), 482);
    press(&mut rt, "z");
    assert_eq!((id(&rt), rt.state.count(None)), (482, PRS.len()));
}

#[test]
fn a_ready_pr_merges_at_once() {
    let mut rt = start();
    click(&mut rt, "pr-322");
    click(&mut rt, "merge");
    assert_eq!(rt.state.status[4], Status::Merged);
}

#[test]
fn a_request_carries_only_what_was_ticked() {
    let mut rt = start();
    press(&mut rt, "r");
    assert!(rt.state.composing);
    // Letters go to the note now, not to the shortcuts.
    press(&mut rt, "m");
    assert!(!rt.state.confirming);
    click(&mut rt, "include-1");
    rt.state.note = TextEdit::new("Add a test.");
    click(&mut rt, "send");
    assert_eq!(rt.state.status[0], Status::Agent);
    assert_eq!(rt.state.asked[0], [PRS[0].findings[0].request, "Add a test."]);
}

#[test]
fn an_empty_request_cannot_be_sent() {
    let mut s = App::new();
    s.open(4);
    s.composing = true;
    s.send();
    assert_eq!(s.status[4], Status::Ready);
}

#[test]
fn clearing_the_inbox_leaves_a_calm_window() {
    let mut rt = start();
    for i in 0..PRS.len() {
        rt.state.status[i] = Status::Ready;
    }
    for _ in 0..PRS.len() {
        press(&mut rt, "m");
    }
    assert_eq!(rt.state.count(None), 0);
    for k in ["j", "k", "n", "r", "m"] {
        press(&mut rt, k);
    }
    assert!(!rt.state.composing);
    press(&mut rt, "z");
    assert_eq!(rt.state.count(None), 1);
}

#[test]
fn everything_fits_the_smallest_window() {
    let (w, h) = (960.0, 600.0);
    let mut rt = start_at((w, h));
    for (i, p) in PRS.iter().enumerate() {
        rt.state.open(i);
        for tab in 0..p.evidence.len() {
            rt.state.show(tab);
            settle(&mut rt);
            for key in ["request", "merge", "compare", "sides", "chart", &format!("tab-{tab}")] {
                if let Some(([x, _, ew, _], _)) = rt.presented(key) {
                    assert!(x >= 0.0 && x + ew <= w, "{key} leaves the window on #{}", p.id);
                }
            }
        }
    }
    rt.state.open(0);
    press(&mut rt, "r");
    let [_, y, _, sh] = rect(&rt, "send");
    assert!(y + sh <= h);
}

#[test]
fn the_sidebar_toggle_always_does_something() {
    for (size, shown) in [((1440.0, 900.0), true), ((960.0, 600.0), false)] {
        let mut rt = start_at(size);
        assert_eq!(rt.presented("nav-all").is_some(), shown);
        press(&mut rt, "[");
        assert_eq!(rt.presented("nav-all").is_some(), !shown);
    }
}
