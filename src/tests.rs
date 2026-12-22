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
                let m = capture::marks(c).iter().find(|m| m.spot == Spot::Finding(f)).expect("a mark on the capture");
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

/// A folder of its own for a test, removed at the end.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("pr-storyboard-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn add(&self, more: &[&str]) -> Result<String, String> {
        cli::add(&strings(&[&["--repo", "acme/shop", "--pr", "7", "--title", "Bigger button"], more].concat()), &self.0)
    }

    fn reply(&self) -> (i32, String) {
        cli::reply(&strings(&["--repo", "acme/shop", "--pr", "7"]), &self.0).unwrap()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn page(w: u32, h: u32, boxes: &[[u32; 4]]) -> shoot::Pixels {
    let mut rgba = vec![255; (w * h * 4) as usize];
    for &[x, y, bw, bh] in boxes {
        for yy in y..y + bh {
            for xx in x..x + bw {
                let i = ((yy * w + xx) * 4) as usize;
                rgba[i..i + 3].fill(30);
            }
        }
    }
    shoot::Pixels { size: [w, h], rgba }
}

#[test]
fn comparing_finds_each_part_that_changed() {
    let a = page(400, 300, &[[10, 10, 40, 20]]);
    assert!(shoot::changed(&a, &a, 1.0).is_empty());
    let b = page(400, 300, &[[10, 10, 40, 20], [200, 100, 80, 40], [20, 250, 16, 16]]);
    assert_eq!(shoot::changed(&a, &b, 1.0), [[200.0, 96.0, 80.0, 48.0], [16.0, 248.0, 24.0, 24.0]]);
    // A page that grew changed where it grew.
    let c = page(400, 400, &[[10, 10, 40, 20], [100, 340, 50, 30]]);
    assert_eq!(shoot::changed(&a, &c, 1.0).len(), 1);
}

#[test]
fn a_repository_name_cannot_leave_the_folder() {
    let root = PathBuf::from("/data");
    for repo in ["../../etc", "/etc", "a/../..", ".."] {
        assert_eq!(inbox::folder(&root, repo, 1).parent(), Some(root.as_path()), "{repo}");
    }
}

#[test]
fn an_answer_reaches_the_agent_and_a_new_revision_asks_again() {
    let dir = Dir::new("answer");
    dir.add(&["--metric", "Load,900,300,ms", "--ask", "Make it faster"]).unwrap();
    assert_eq!(dir.reply(), (2, "waiting".into()));

    let mut rt = start();
    rt.state.root = dir.0.clone();
    assert!(rt.state.receive(inbox::load_all(&dir.0)));
    assert!(!rt.state.receive(inbox::load_all(&dir.0)));
    settle(&mut rt);
    click(&mut rt, "pr-acme/shop-7");
    assert!(rt.presented("metric-0").is_some() && rt.presented("chart").is_none());

    press(&mut rt, "a");
    assert_eq!(dir.reply(), (0, "approved".into()));
    press(&mut rt, "z");
    assert_eq!(dir.reply().0, 2);

    press(&mut rt, "r");
    rt.state.note = TextEdit::new("Try 200 ms.");
    click(&mut rt, "send");
    assert_eq!(dir.reply(), (0, "changes\nTry 200 ms.".into()));
    // Opening the app again remembers it.
    let mut again = App::new();
    again.root = dir.0.clone();
    again.receive(inbox::load_all(&dir.0));
    assert_eq!(again.status.last(), Some(&Status::Agent));
    assert_eq!(again.asked.last().unwrap(), &["Try 200 ms."]);

    dir.add(&["--metric", "Load,900,200,ms"]).unwrap();
    assert_eq!(dir.reply().0, 2);
    assert!(rt.state.receive(inbox::load_all(&dir.0)));
    assert_eq!((rt.state.stories.len(), rt.state.status.last()), (1, Some(&Status::New)));
}

/// Everything the window says, for checking that nothing stale stays on screen.
fn words(rt: &mut Rt) -> String {
    settle(rt);
    rt.accessibility_json().to_string()
}

#[test]
fn a_story_never_shows_what_another_one_said() {
    let dir = Dir::new("stale");
    let send = |pr: &str, name: &str| {
        cli::add(&strings(&["--repo", "acme/shop", "--pr", pr, "--title", "Faster", "--agent", name, "--metric", &format!("{name} load,900,300,ms")]), &dir.0).unwrap();
    };
    send("7", "Ada");
    send("8", "Bob");
    let mut rt = start();
    rt.state.root = dir.0.clone();
    rt.state.receive(inbox::load_all(&dir.0));
    click(&mut rt, "pr-acme/shop-7");
    assert!(words(&mut rt).contains("Ada load"));
    click(&mut rt, "pr-acme/shop-8");
    let said = words(&mut rt);
    assert!(said.contains("Bob load") && !said.contains("Ada load"));

    // The same PR again, as a new revision with the same title.
    send("8", "Cleo");
    let (tx, rx) = channel();
    rt.state.arrivals = Some(rx);
    rt.poll = Some(poll);
    tx.send(inbox::load_all(&dir.0)).unwrap();
    let said = words(&mut rt);
    assert!(said.contains("Cleo load") && !said.contains("Bob"), "{said}");
}

#[test]
fn a_new_pr_never_takes_the_place_of_the_one_being_read() {
    let dir = Dir::new("arrive");
    let (tx, rx) = channel();
    let mut rt = start();
    rt.state.root = dir.0.clone();
    rt.state.arrivals = Some(rx);
    rt.poll = Some(poll);
    tx.send(inbox::load_all(&dir.0)).unwrap();
    settle(&mut rt);
    let reading = id(&rt);
    dir.add(&["--metric", "Load,900,300,ms"]).unwrap();
    tx.send(inbox::load_all(&dir.0)).unwrap();
    settle(&mut rt);
    assert_eq!((rt.state.stories.len(), id(&rt)), (1, reading));
}

#[test]
fn a_failed_save_keeps_the_pr_open() {
    let dir = Dir::new("failed");
    dir.add(&["--metric", "Load,900,300,ms"]).unwrap();
    let mut s = App::new();
    s.root = dir.0.clone();
    s.receive(inbox::load_all(&dir.0));
    s.open(PRS.len());
    s.root = dir.0.join("gone");
    s.merge();
    assert_eq!(s.status[PRS.len()], Status::New);
    assert!(s.problem.is_some());
}

#[test]
fn wrong_input_is_refused_with_a_reason() {
    let dir = Dir::new("wrong");
    for (args, says) in [
        (&["--before", "a.png"][..], "--after is missing"),
        (&["--metric", "Load,fast"], "--metric takes"),
        (&["--after", "x.png", "--mark", "1,2,3,label"], "--mark takes"),
        (&["--after", "/no/such.png"], "can't read"),
        (&["--after", "x.html", "--size", "9x9"], "--size takes"),
        (&["--nope", "1"], "unknown option"),
    ] {
        let e = dir.add(args).unwrap_err();
        assert!(e.contains(says), "{e}");
    }
    assert!(inbox::load_all(&dir.0).is_empty());
}

fn key(rt: &mut Rt, k: Key) {
    rt.key(KeyEvent::from(k));
    settle(rt);
}

/// The key of the element with the focus, as a screen reader is told.
fn focused(rt: &Rt) -> String {
    fn find(v: &serde_json::Value) -> Option<String> {
        if v["states"].as_array().is_some_and(|s| s.iter().any(|s| s == "focused")) {
            return Some(v["key"].as_str().unwrap_or_default().to_owned());
        }
        v["children"].as_array()?.iter().find_map(find)
    }
    find(&serde_json::from_str(&rt.accessibility_json().to_string()).unwrap()).unwrap_or_default()
}

/// Tab until `want` has the focus.
fn tab_to(rt: &mut Rt, want: &str) {
    let mut seen = Vec::new();
    for _ in 0..60 {
        key(rt, Key::Tab);
        let at = focused(rt);
        if at == want {
            return;
        }
        seen.push(at);
    }
    panic!("Tab never reached {want}: {seen:?}");
}

#[test]
fn return_presses_what_has_the_focus() {
    let mut rt = start();
    tab_to(&mut rt, "request");
    key(&mut rt, Key::Enter);
    assert!(rt.state.composing);
    // One Escape is enough, even from the note, and it goes back where it came from.
    key(&mut rt, Key::Escape);
    assert!(!rt.state.composing);
    assert_eq!(focused(&rt), "request");
}

#[test]
fn a_second_return_does_not_merge_over_the_findings() {
    let mut rt = start();
    tab_to(&mut rt, "merge");
    key(&mut rt, Key::Enter);
    assert!(rt.state.confirming);
    key(&mut rt, Key::Enter);
    assert!(!rt.state.confirming);
    assert_eq!(rt.state.count(None), PRS.len());
}

#[test]
fn the_list_and_the_findings_are_one_stop_each_with_arrows_inside() {
    let mut rt = start();
    tab_to(&mut rt, "pr-482");
    key(&mut rt, Key::Down);
    let second = id(&rt);
    assert_ne!(second, 482);
    assert_eq!(focused(&rt), format!("pr-{second}"));
    key(&mut rt, Key::Up);
    tab_to(&mut rt, "finding-0");
    key(&mut rt, Key::Down);
    assert_eq!((rt.state.focus, focused(&rt).as_str()), (1, "finding-1"));
}

#[test]
fn the_divider_moves_with_the_arrows() {
    let mut rt = start();
    tab_to(&mut rt, "compare");
    let at = rt.state.split;
    key(&mut rt, Key::Left);
    assert!((at - rt.state.split - 0.05).abs() < 0.001, "{} {}", at, rt.state.split);
    key(&mut rt, Key::Home);
    assert_eq!(rt.state.split, 0.0);
}

#[test]
fn picking_a_view_closes_the_sidebar_that_covers_the_page() {
    let mut rt = start_at((960.0, 600.0));
    press(&mut rt, "[");
    click(&mut rt, "nav-Ready to merge");
    assert!(rt.presented("nav-all").is_none());
    assert!(rt.state.filter == Filter::Only(Status::Ready));
}

#[test]
fn a_new_pr_moves_into_the_list_unless_motion_is_reduced() {
    for reduced in [false, true] {
        let dir = Dir::new(if reduced { "still" } else { "moves" });
        let (tx, rx) = channel();
        let mut rt = start();
        rt.set_system_reduced_motion(reduced);
        rt.state.root = dir.0.clone();
        rt.state.arrivals = Some(rx);
        rt.poll = Some(poll);
        tx.send(inbox::load_all(&dir.0)).unwrap();
        settle(&mut rt);
        let was = rect(&rt, "pr-482")[1];
        dir.add(&["--metric", "Load,900,300,ms"]).unwrap();
        tx.send(inbox::load_all(&dir.0)).unwrap();
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
        let mid = rect(&rt, "pr-482")[1];
        settle(&mut rt);
        let end = rect(&rt, "pr-482")[1];
        assert!(end > was);
        assert_eq!(mid < end - 1.0, !reduced, "{was} {mid} {end}");
    }
}

#[test]
fn a_new_pr_does_not_move_a_list_scrolled_down() {
    let dir = Dir::new("below");
    let (tx, rx) = channel();
    let mut rt = start_at((960.0, 400.0));
    rt.state.root = dir.0.clone();
    rt.state.arrivals = Some(rx);
    rt.poll = Some(poll);
    tx.send(inbox::load_all(&dir.0)).unwrap();
    settle(&mut rt);
    let last = format!("pr-{}", PRS.iter().find(|p| p.title.starts_with("Upgrade")).unwrap().id);
    rt.update(|_, tx| tx.scroll_to_bottom("list"));
    settle(&mut rt);
    let was = rect(&rt, &last)[1];
    assert!(!rt.state.list_top.get());
    dir.add(&["--metric", "Load,900,300,ms"]).unwrap();
    tx.send(inbox::load_all(&dir.0)).unwrap();
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
        assert!((rect(&rt, &last)[1] - was).abs() < 1.0, "{was} {:?}", rect(&rt, &last));
    }
}

#[test]
fn every_text_can_be_read_in_both_themes() {
    let light = |c: rune::Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    let ratio = |a, b| {
        let (a, b) = (light(a), light(b));
        (f32::max(a, b) + 0.05) / (f32::min(a, b) + 0.05)
    };
    for t in [theme::theme(true), theme::theme(false)] {
        for under in [t.ground, t.panel, t.raised, t.popover, t.hover, t.active] {
            for (name, c, least) in [("text", t.text, 4.5), ("text_2", t.text_2, 4.5), ("text_3", t.text_3, 4.5), ("red", t.red, 4.5), ("green", t.green, 4.5), ("ring", t.ring, 3.0)] {
                let r = ratio(c, under);
                assert!(r >= least, "dark {}: {name} is {r:.2} on {under:?}", t.dark);
            }
        }
        assert!(ratio(t.on_button, t.button) >= 4.5);
    }
}

fn white_png(w: u32, h: u32) -> Vec<u8> {
    rune::encode_png_rgba8(w, h, &vec![255; (w * h * 4) as usize]).unwrap()
}

/// A window that reads `dir`, with its first story open.
fn start_with(dir: &Dir) -> Rt {
    let mut rt = start();
    rt.state.root = dir.0.clone();
    rt.state.receive(inbox::load_all(&dir.0));
    rt.state.open(PRS.len());
    settle(&mut rt);
    rt
}

#[test]
fn a_request_being_written_survives_leaving_and_coming_back() {
    let mut rt = start();
    press(&mut rt, "r");
    click(&mut rt, "include-1");
    rt.state.note = TextEdit::new("Add a test.");
    // Pressing the button or the open row again is not starting over.
    click(&mut rt, "request");
    click(&mut rt, "pr-482");
    assert!(rt.state.composing);
    assert_eq!(&*rt.state.note.text, "Add a test.");
    click(&mut rt, "pr-317");
    assert!(!rt.state.composing);
    press(&mut rt, "r");
    assert_eq!(&*rt.state.note.text, "");
    key(&mut rt, Key::Escape);
    click(&mut rt, "pr-482");
    press(&mut rt, "r");
    assert_eq!((&*rt.state.note.text, &rt.state.include[..]), ("Add a test.", &[true, false][..]));
    // Taking back a request that was sent gives it back too.
    click(&mut rt, "send");
    press(&mut rt, "z");
    press(&mut rt, "r");
    assert_eq!(&*rt.state.note.text, "Add a test.");
}

#[test]
fn stray_letters_do_not_decide_while_a_request_is_written() {
    let dir = Dir::new("stray");
    dir.add(&["--metric", "Load,900,300,ms", "--metric", "Size,9,3,kB"]).unwrap();
    let mut rt = start_with(&dir);
    press(&mut rt, "r");
    // Looking at the evidence takes the focus off the note.
    click(&mut rt, "tab-0");
    for k in ["a", "m", "z"] {
        press(&mut rt, k);
    }
    assert!(rt.state.composing);
    assert_eq!(dir.reply().0, 2);
}

#[test]
fn holding_a_key_or_a_modifier_does_not_decide() {
    let mut rt = start();
    click(&mut rt, "pr-322");
    let m = KeyEvent::from(Key::Text("m".into()));
    let mut alt = m.clone();
    alt.mods.alt = true;
    rt.key(alt);
    rt.repeat_key(m.clone());
    settle(&mut rt);
    assert_eq!(rt.state.count(None), PRS.len());
    rt.key(m.clone());
    for _ in 0..5 {
        rt.repeat_key(m.clone());
    }
    settle(&mut rt);
    assert_eq!(rt.state.count(None), PRS.len() - 1);
}

#[test]
fn control_return_sends_from_anywhere_in_the_composer() {
    let mut rt = start();
    press(&mut rt, "r");
    click(&mut rt, "include-1");
    let mut send = KeyEvent::from(Key::Enter);
    (send.mods.cmd, send.mods.ctrl) = (true, true);
    rt.key(send);
    settle(&mut rt);
    assert_eq!(rt.state.asked[0], [PRS[0].findings[0].request]);
}

#[test]
fn a_request_that_could_not_be_saved_says_so() {
    let dir = Dir::new("unsent");
    dir.add(&["--metric", "Load,900,300,ms"]).unwrap();
    let mut rt = start_with(&dir);
    press(&mut rt, "r");
    rt.state.note = TextEdit::new("Faster.");
    rt.state.root = dir.0.join("gone");
    click(&mut rt, "send");
    assert!(rt.state.composing);
    assert!(rt.presented("send-problem").is_some());
}

#[test]
fn an_empty_view_offers_the_inbox_and_nothing_to_decide() {
    let mut rt = start();
    click(&mut rt, "nav-Ready to merge");
    press(&mut rt, "m");
    press(&mut rt, "m");
    assert!(rt.presented("merge").is_none() && rt.presented("show-all").is_some());
    for k in ["m", "r", "n"] {
        press(&mut rt, k);
    }
    assert!(!rt.state.composing && rt.state.count(None) == PRS.len() - 2);
    click(&mut rt, "show-all");
    assert!(rt.presented("merge").is_some());
}

#[test]
fn a_repository_filter_shows_and_clears_without_the_sidebar() {
    let mut rt = start_at((960.0, 600.0));
    assert!(rt.presented("clear-repo").is_none());
    press(&mut rt, "[");
    click(&mut rt, "nav-harbor-api");
    let n = PRS.iter().filter(|p| p.repo == "harbor-api").count();
    assert_eq!((rt.state.visible().len(), rt.state.count_in(None, rt.state.repo)), (n, n));
    click(&mut rt, "clear-repo");
    assert_eq!(rt.state.visible().len(), PRS.len());
}

#[test]
fn a_revision_keeps_the_evidence_being_read_and_says_it_changed() {
    let dir = Dir::new("live");
    let png = dir.0.join("x.png");
    std::fs::write(&png, white_png(1, 1)).unwrap();
    let args = ["--after", png.to_str().unwrap(), "--metric", "Load,900,300,ms"];
    dir.add(&args).unwrap();
    let mut rt = start_with(&dir);
    click(&mut rt, "tab-1");
    dir.add(&args).unwrap();
    let now = inbox::load_all(&dir.0);
    rt.update(move |s, _| {
        s.receive(now);
    });
    settle(&mut rt);
    assert!(matches!(rt.state.evidence(), Evidence::Performance(_)));
    assert!(words(&mut rt).contains("revision 2"));
    // Damaged since it was sent: it says so instead of showing a blank page.
    std::fs::write(inbox::folder(&dir.0, "acme/shop", 7).join("after-2.png"), "junk").unwrap();
    rt.update(|s, _| {
        s.open(0);
        s.open(PRS.len());
    });
    let _ = rt.state.shots[1].as_ref().unwrap().wait();
    settle(&mut rt);
    assert!(rt.presented("no-capture").is_some());
}

#[test]
fn a_long_page_keeps_a_readable_width() {
    let shots = |w, h| Capture::Shots(Box::leak(Box::new(data::Shots { before: None, after: (PathBuf::new(), [w, h]), marks: Vec::new() })));
    for (w, h, width) in [(1280, 800, 1024.0), (1280, 5000, 480.0), (390, 1600, 390.0)] {
        let c = shots(w, h);
        assert!((capture::tallest(c) / h as f32 * w as f32 - width).abs() < 1.0, "{w}x{h}");
    }
    assert!(capture::tallest(shots(1280, 90_000)) <= 4000.0);
}

#[test]
fn a_mistyped_command_is_refused_and_a_long_wait_is_fine() {
    assert_eq!(cli::run(&strings(&["replay"])), Some(1));
    assert_eq!(cli::run(&strings(&["--scene", "code"])), None);
    let dir = Dir::new("wait");
    dir.add(&["--metric", "Load,900,300,ms"]).unwrap();
    let s = inbox::load_all(&dir.0).remove(0);
    s.decide(&dir.0, Some((Verdict::Changes, vec!["One\ntwo".into(), "Three".into()]))).unwrap();
    let said = cli::reply(&strings(&["--repo", "acme/shop", "--pr", "7", "--wait", &u64::MAX.to_string()]), &dir.0).unwrap();
    assert_eq!(said.1, "changes\nOne\n  two\nThree");
}

#[test]
fn a_capture_taller_than_the_decoder_takes_by_default_opens() {
    let dir = Dir::new("tall");
    let png = dir.0.join("tall.png");
    std::fs::write(&png, white_png(64, 9000)).unwrap();
    dir.add(&["--after", png.to_str().unwrap(), "--mark", "0,8800,60,60,Footer"]).unwrap();
    let mut rt = start_with(&dir);
    assert!(rt.state.shots[1].as_ref().unwrap().wait().is_ok());
    settle(&mut rt);
    assert!(rt.presented("mark-spot-0").is_none(), "it is far below");
    press(&mut rt, "n");
    let [_, y, _, h] = rect(&rt, "mark-spot-0");
    assert!(y > 48.0 && y + h < 900.0, "{y}");
}
