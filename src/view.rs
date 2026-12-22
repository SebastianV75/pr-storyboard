//! The window: views on the left, the list, and the open pull request.

use crate::capture;
use crate::data::{Capture, Evidence, Met, Status};
use crate::github::Ci;
use crate::theme::*;
use crate::ui::*;
use crate::{App, Filter, ListEntry, evidence, group_label};
use rune::tok::motion;
use rune::{Align, Anim, Current, Curve, Cx, Edge, Effect, El, FocusGroupAxis, FocusGroupMove, GrowthSpec, Key, KeyEvent, LiveRegion, ScrollSpec, Span, Spring, Transition, Tx, col, el, memo, rich, row, text};
use rune_kit::diff::{Annotation, DiffView, LineRef, Side};
use rune_kit::{Kit, TextArea};

const SIDEBAR: f32 = 216.0;
const LIST: f32 = 316.0;
const PAD: f32 = 32.0;
/// A finding's row, and the step from one to the next.
const FINDING: f32 = 36.0;
const FINDING_STEP: f32 = FINDING + 2.0;

/// For what happens a hundred times a day: the change lands whole, in the next frame.
pub fn swap(tx: &mut Tx) {
    tx.instant();
    tx.color_motion(Spring::NONE);
}

/// Opens the next or previous PR, with no motion.
pub fn walk(s: &mut App, by: i32, tx: &mut Tx) {
    swap(tx);
    // Focus goes along if it was on the list, so Return never opens the row left behind.
    let along = tx.focus_within("list");
    s.step(by);
    if along {
        tx.focus_when_shown(format!("pr-{}", s.pr().key()), tx.focus_visible());
    }
    tx.scroll_into_view_in("list", format!("pr-{}", s.pr().key()));
}

/// Points at a finding and takes the view to the spot that shows it.
pub fn point(s: &mut App, f: usize, tx: &mut Tx) {
    s.point(f);
    tx.motion(motion::SNAP);
    // Faster than the outline moves: text is never caught between two colours.
    tx.color_motion(motion::INSTANT);
    aim(s, tx);
    travel(s, tx);
}

/// Puts the keyboard on `key` if the keyboard is what's in use. What it was on is about to go.
fn hand_focus(tx: &mut Tx, key: String) {
    if tx.focus_visible() || tx.text_focused() {
        tx.focus_when_shown(key, true);
    }
}

fn open_row(s: &App) -> String {
    format!("pr-{}", s.pr().key())
}

pub fn merge(s: &mut App, tx: &mut Tx) {
    let was = s.confirming;
    s.merge();
    if s.confirming && !was {
        // Never on "Merge anyway": a second press must be meant.
        hand_focus(tx, "cancel-merge".into());
    } else if !s.confirming {
        hand_focus(tx, open_row(s));
    }
}

pub fn send_it(s: &mut App, tx: &mut Tx) {
    s.send();
    if !s.composing {
        hand_focus(tx, open_row(s));
    }
}

/// Looks closer (1), from further away (-1) or at the whole capture (0), around the same point.
pub fn zoom(s: &mut App, by: i32, tx: &mut Tx) {
    let was = s.zoom;
    if !s.zoom(by) {
        return;
    }
    tx.motion(motion::SNAP);
    tx.announce(if s.zoom == 1.0 { "Whole capture".into() } else { zoom_label(s.zoom) }, LiveRegion::Polite);
    aim(s, tx);
    // A long page is scrolled by the window when fitted, and inside its frame up close.
    if s.zoomable().is_some_and(|c| capture::tallest(c) > 640.0) {
        let page = format!("detail-{}", s.pr().key());
        if s.zoom == 1.0 {
            tx.scroll_center_in_instant(page, "here");
        } else if was == 1.0 {
            tx.scroll_center_in_instant(page, "compare");
        }
    }
}

pub fn pan(s: &mut App, by: [f32; 2], tx: &mut Tx) {
    tx.motion(motion::SNAP);
    s.pan(by);
    aim(s, tx);
}

/// Tells the wheel where the capture is now. What it scrolls has no picture of its own.
pub fn aim(s: &App, tx: &mut Tx) {
    if let Some(c) = s.zoomable().filter(|_| s.zoom > 1.0) {
        let [x, y] = s.fit(c).offset(s.at);
        tx.scroll_to_instant("pan", x, y);
    }
}

fn zoom_label(z: f32) -> String {
    if z == 1.0 { "Fit".into() } else { format!("{z}×") }
}

/// Goes to the next part that changed.
pub fn next_change(s: &mut App, tx: &mut Tx) {
    if s.listed()
        && let Some(i) = s.next_change()
    {
        tx.motion(motion::SNAP);
        aim(s, tx);
        tx.scroll_center_unless_visible_in(format!("detail-{}", s.pr().key()), format!("mark-spot-{i}"));
    }
}

/// Starts a request about captures that never came or can't be opened.
pub fn ask_captures(s: &mut App, tx: &mut Tx) {
    compose(s, tx);
    // A finding already asks for them. Without one, the words are here.
    if s.pr().findings.is_empty() && s.note.text.trim().is_empty() {
        s.note = rune::TextEdit::new("Send the captures again. The image can't be opened.");
    }
}

/// Opens the PR on GitHub, in the browser.
pub fn open_there(s: &mut App, tx: &mut Tx) {
    let Some(url) = s.pr().github.map(|g| g.url.as_str()).filter(|u| u.starts_with("https://github.com/")) else { return };
    let failed = move |s: &mut App, e: String| s.problem = Some(format!("Can't open {url}: {e}"));
    if let Err(e) = tx.open_url_then(url, move |s: &mut App, done, _| {
        if let Err(e) = done {
            failed(s, e.to_string());
        }
    }) {
        failed(s, e.to_string());
    }
}

pub fn undo(s: &mut App, tx: &mut Tx) {
    let some = s.undo.is_some();
    s.undo();
    if some && s.undo.is_none() {
        tx.announce(format!("Restored #{}", s.pr().id), LiveRegion::Polite);
        hand_focus(tx, open_row(s));
    }
}

/// Closes the notice that is up. Undo stays on `z`.
fn dismiss(s: &mut App, tx: &mut Tx) {
    leave_toast(s, tx);
    if s.problem.take().is_none() && s.news.take().is_none() {
        s.notice = false;
    }
}

/// The notice is about to go: if the keyboard is on it, it moves to the list.
pub fn leave_toast(s: &mut App, tx: &mut Tx) {
    s.held = false;
    if tx.focus_within("toast") {
        hand_focus(tx, open_row(s));
    }
}

/// Backs out of writing or confirming, to the button it started from.
pub fn cancel(s: &mut App, tx: &mut Tx) {
    hand_focus(tx, if s.composing { "request" } else { "merge" }.into());
    s.put_away();
    s.confirming = false;
    s.problem = None;
}

pub fn toggle_sidebar(s: &mut App, tx: &mut Tx) {
    if s.wide.get() {
        // Every line of the page would rewrap on the way.
        swap(tx);
    }
    s.toggle_sidebar();
}

pub fn compose(s: &mut App, tx: &mut Tx) {
    let was = s.composing;
    s.compose(tx);
    if s.composing && !was {
        // The composer takes the bottom of the window, so keep the spot above it.
        travel(s, tx);
    }
}

/// Scrolls the least it takes to see the focused finding on its evidence.
fn travel(s: &mut App, tx: &mut Tx) {
    let (p, f) = (s.pr(), s.focus);
    let page = format!("detail-{}", p.key());
    let spot = match s.evidence() {
        Evidence::Interface(_) => format!("mark-{f}"),
        Evidence::Performance(d) => match d.metrics.iter().position(|m| m.finding == Some(f)) {
            Some(i) => format!("metric-{i}"),
            None => return,
        },
        Evidence::Behavior => "lane-after".into(),
        Evidence::NoCapture(_) => "no-capture".into(),
        Evidence::Code => {
            if let Some(&(file, line, _)) = p.notes.iter().find(|n| n.2 == f) {
                let i = s.sel;
                s.diffs[i].scroll_to_line(file, LineRef::new(Side::New, line), tx);
            }
            "code".into()
        }
    };
    tx.scroll_center_unless_visible_in(page, spot);
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let dark = s.dark.unwrap_or(cx.system_dark());
    let t = theme(dark);
    let k = &s.kits[dark as usize];
    let (w, h) = cx.window_size();
    s.scale.set(cx.env().scale);
    cx.press_on_return();
    cx.focus_ring(2.0, 2.0, t.ring);
    let wide = w >= 1200.0;
    s.wide.set(wide);
    s.list_top.set(cx.window_layout_with("list-rows", |r| r[1] >= 34.0).unwrap_or(true));
    let shown = s.sidebar.unwrap_or(wide);
    s.sidebar_shown.set(shown);
    let side = shown && wide;
    let detail_w = w - if side { SIDEBAR } else { 8.0 } - 8.0 - LIST;
    let inner = (detail_w - PAD * 2.0).min(((h - 360.0) * 2.0).clamp(1040.0, 1320.0));

    s.room.set([inner, (h - 200.0).clamp(320.0, 640.0)]);
    if let Some(c) = s.zoomable().filter(|_| s.zoom == 1.0) {
        // In steps, so scrolling a long page doesn't draw the window again every frame.
        const STEPS: f32 = 48.0;
        let long = capture::tallest(c) > 640.0;
        let seen = long.then(|| cx.window_layout_with("compare", move |r| (((h * 0.5 - r[1]) / r[3].max(1.0)).clamp(0.0, 1.0) * STEPS).round() as u32)).flatten();
        s.seen.set(seen.map_or(0.5, |n| n as f32 / STEPS));
    }

    let panel = row()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .radius(10.0)
        .clip_rounded(10.0)
        .fill(t.panel)
        .child(list(s, &t))
        .child(detail(s, &t, k, detail_w, inner));
    let framed = row().grow(1.0).min_w(0.0).h_full().radius(10.0).border(1.0, t.line).child(panel);
    let mut body = row().w_full().h_full().fill(t.ground).on_window_focus(|s: &mut App, on, tx| s.look(tx.window_visible(), !on));
    if side {
        let side_fp = s.list_fingerprint();
        let stories = (s.stories.len(), s.samples, s.github.version);
        body = body.child(el().key("sidebar-place").h_full().child(memo("sidebar", (dark, side_fp, stories), || sidebar(s, &t))));
    }
    body = body.child(row().key("panel").grow(1.0).min_w(0.0).h_full().py(8.0).pr(8.0).pl(if side { 0.0 } else { 8.0 }).child(framed));
    if let Some(b) = toast(s, &t, 8.0 + (detail_w - inner) / 2.0, inner).filter(|_| !s.composing) {
        body = body.child(b);
    }
    if shown && !wide {
        // No room beside the list: it comes out over it, and goes back once it has been used.
        body = body.child(
            el().key("drawer")
                .pin(Some(0.0), Some(0.0), None, Some(0.0))
                .fill(t.ground)
                .border_sides([0.0, 1.0, 0.0, 0.0], t.line_strong)
                .shadow(0.0, 24.0, rune::Color::BLACK.alpha(if t.dark { 0.5 } else { 0.14 }))
                .modal(true, |s: &mut App| s.sidebar = None)
                .transition(Transition::move_edge(Edge::Leading).fade_last(0.01))
                .transition_motion(motion::SNAP, motion::SNAP_EXIT)
                .child(sidebar(s, &t)),
        );
    }
    body
}

/// Lists and tabs jump to the one whose name starts with what is typed. Here letters are the app's
/// shortcuts, wherever the focus is.
fn letters_are_shortcuts(list: El) -> El {
    list.on_key_preview(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
        let m = &ev.mods;
        let letter = matches!(&ev.key, Key::Text(t) if !t.trim().is_empty()) && !(m.ctrl || m.alt || m.cmd || m.logo);
        if letter {
            crate::on_key(s, ev, tx);
        }
        letter
    })
}

/// Something in the sidebar was chosen. Over the list, it has to get out of the way.
fn picked(s: &mut App) {
    if !s.wide.get() {
        s.sidebar = None;
    }
}

fn sidebar(s: &App, t: &Theme) -> El {
    let item = |key: &str, lead: El, label: &str, n: usize, on: bool| {
        // The callers say what `on` means: a view is the current one, a repository is pressed.
        let mut e = row()
            .key(format!("nav-{key}"))
            .role("button")
            .label(format!("{label}, {n}"))
            .focusable(true)
            .w_full()
            .h(30.0)
            .px(9.0)
            .gap(9.0)
            .items_center()
            .radius(7.0)
            .hover_fill(t.active)
            .child(lead)
            .child(text(label.to_owned()).font(MEDIUM).color(if on { t.text } else { t.text_2 }).truncate().min_w(0.0).grow(1.0))
            .child(text(n.to_string()).font(SMALL).color(t.text_3).a11y_hidden());
        if on {
            e = e.fill(t.active);
        }
        e
    };
    let view = |key: &str, lead: El, label: &str, n: usize, on: bool| {
        let e = item(key, lead, label, n, on);
        if on { e.current(Current::Page) } else { e }
    };
    let on = |f| s.filter == f;
    let mut e = col().key("sidebar").role("navigation").label("Views").focus_group().focus_group_axis(FocusGroupAxis::Vertical).w(SIDEBAR).h_full().px(10.0).pt(14.0).pb(12.0).gap(2.0);
    e = e
        .child(
            row().h(30.0).px(9.0).mb(10.0).gap(9.0).items_center().child(
                // The logo: before in outline, after raised and solid. Whole pixels at this size.
                el().size(16.0, 16.0)
                    .child(el().absolute(1.0, 6.0).size(6.0, 9.0).radius(2.0).border(1.4, t.text))
                    .child(el().absolute(8.0, 1.0).size(6.0, 9.0).radius(2.0).fill(t.text)),
            )
            .child(text("Twoup").font(MEDIUM.tracking(-0.1)).color(t.text)),
        )
        .child(
            view("all", icon("M2.500 9 4 3.500h8L13.500 9v3.500h-11zM2.500 9h3l1 1.500h3l1-1.500h3", 16.0, t.text_2), "Inbox", s.count_in(None, s.repo), on(Filter::All))
                .on_press(|s: &mut App, tx: &mut Tx| {
                    swap(tx);
                    s.set_filter(Filter::All);
                    picked(s);
                }),
        );
    // Only there when an agent has sent something.
    let new = s.count(Some(Status::New)) > 0 || s.filter == Filter::Only(Status::New);
    for (st, label) in new.then_some((Status::New, "To review")).into_iter().chain([(Status::Decision, "Needs decision"), (Status::Ready, "Ready to merge"), (Status::Agent, "With the agent")]) {
        e = e.child(
            swaps(view(label, status(t, st, 15.0), label, s.count_in(Some(st), s.repo), on(Filter::Only(st))))
                .enter_delay(0.12)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    swap(tx);
                    s.set_filter(Filter::Only(st));
                    picked(s);
                }),
        );
    }
    e = e.child(text("Repositories").key("repositories").role("heading").level(2).font(SMALL).color(t.text_3).pl(9.0).mt(20.0).mb(4.0));
    let only = if let Filter::Only(st) = s.filter { Some(st) } else { None };
    // However many there are, the lines under them stay in the window.
    let mut repos = col().key("repos").w_full().h_full().gap(2.0).scroll(ScrollSpec::default());
    for r in s.repos() {
        let n = s.count_in(only, Some(r));
        let lead = icon("M4 2.500v11M4 10.500c0-3 8-1.500 8-5.500M12 5V2.500", 16.0, t.text_3);
        repos = repos.child(item(r, lead, short_name(s, r), n, s.repo == Some(r)).help(r).checked(s.repo == Some(r)).on_press(move |s: &mut App, tx: &mut Tx| {
            swap(tx);
            s.repo = if s.repo == Some(r) { None } else { Some(r) };
            s.settle_selection();
            picked(s);
        }));
    }
    let hidden: u32 = (0..s.prs.len()).filter(|&i| s.status[i] != Status::Merged).map(|i| s.prs[i].nitpicks).sum();
    e.child(el().grow(1.0).min_h(0.0).w_full().child(repos))
        .children((hidden > 0).then(|| text(format!("{hidden} nitpicks hidden")).key("hidden").font(SMALL).color(t.text_3).pl(9.0).help("Naming, formatting and style comments from bots. They never change a decision.")))
        .children(source(s).map(|said| text(said).key("sample").font(SMALL).color(t.text_3).pl(9.0).truncate()))
}

/// Where the PRs in the list come from.
fn source(s: &App) -> Option<String> {
    match &s.github.inbox {
        _ if s.samples => Some(if s.stories.is_empty() { "Sample data" } else { "Includes sample data" }.into()),
        Some(i) => Some(format!("GitHub: {}", i.login)),
        None => s.github.connecting.then(|| "Reading GitHub".into()),
    }
}

fn list(s: &App, t: &Theme) -> El {
    let title = match s.filter {
        Filter::All => "Inbox",
        Filter::Only(Status::New) => "To review",
        Filter::Only(Status::Decision) => "Needs decision",
        Filter::Only(Status::Ready) => "Ready to merge",
        Filter::Only(_) => "With the agent",
    };
    let head = row()
        .w_full()
        .h(48.0)
        .pl(18.0)
        .pr(10.0)
        .items_center()
        .gap(2.0)
        .child(text(title).font(MEDIUM).color(t.text).single_line().pr(8.0))
        .child(row().grow(1.0).min_w(0.0).children(s.repo.map(|r| repo_chip(t, r, short_name(s, r)))))
        .child(
            icon_button(t, "theme", if t.dark { "Switch to light theme" } else { "Switch to dark theme" }, "M8 2.500a5.500 5.500 0 1 0 0 11zM8 2.500a5.500 5.500 0 0 1 0 11")
                .on_press({
                    let dark = t.dark;
                    move |s: &mut App, tx: &mut Tx| {
                        swap(tx);
                        s.dark = Some(!dark);
                        if let Some(Err(e)) = s.prefs.as_ref().map(|at| crate::inbox::keep_theme(at, !dark)) {
                            s.problem = Some(format!("The theme will not be remembered: {e}"));
                        }
                    }
                }),
        )
        .child({
            let shown = s.sidebar_shown.get();
            let b = icon_button(t, "toggle-side", "Show or hide the sidebar", "M2.500 3.500h11v9h-11zM6.500 3.500v9").shortcut_hint("[").expanded(shown).on_press(toggle_sidebar);
            if shown { b.controls("sidebar") } else { b }
        });
    let (list_fp, count) = s.ensure_list_cache();
    let dark = t.dark;
    let positions = s.list_positions();
    let total = positions.iter().flatten().count();
    let rows = if count == 0 {
        col().w_full().px(8.0).pb(12.0).gap(1.0).child(text("Nothing here").font(BODY).color(t.text_3).pl(10.0).mt(8.0))
    } else {
        letters_are_shortcuts(col())
            .key("list-rows")
            .role("listbox")
            .label(title)
            // F6 lands on the open PR, not on the buttons over the list.
            .landmark_entry()
            .w_full()
            // Every group leaves the same room above, so a new first group doesn't resize the next.
            .mt(-14.0)
            .px(8.0)
            .pb(12.0)
            .gap(1.0)
            .growth(GrowthSpec::default())
            .focus_group()
            .focus_group_axis(FocusGroupAxis::Vertical)
            .on_focus_group_move(|s: &mut App, to: FocusGroupMove, tx: &mut Tx| {
                if let Some(i) = to.key.and_then(|k| s.visible().into_iter().find(|&i| k == format!("pr-{}", s.prs[i].key()))) {
                    swap(tx);
                    s.open(i);
                }
            })
            .virtual_rows(
                count,
                56.0,
                |s: &App, idx| s.list_entry_key(idx).into(),
                move |s: &App, idx| {
                    let t = theme(dark);
                    match s.list_entry(idx) {
                        ListEntry::Group(st) => {
                            let label = group_label(st);
                            let key = format!("group-{label}");
                            memo(&key, dark, || {
                                text(label)
                                    .key(key.clone())
                                    .role("heading")
                                    .level(2)
                                    .font(SMALL)
                                    .color(t.text_3)
                                    .pl(10.0)
                                    .mt(16.0)
                                    .mb(5.0)
                            })
                        }
                        ListEntry::Pr(i) => {
                            let p = s.prs[i];
                            let on = s.sel == i;
                            let st = s.status[i];
                            let age = p.age();
                            let key = format!("pr-{}", p.key());
                            memo(&key, (dark, on, st as u8, age.as_str(), p.uid(), s.arrived.contains(&i)), || list_row(s, &t, i))
                        }
                    }
                },
            )
            .virtual_rows_version(list_fp)
            .virtual_row_set_pos(move |i| positions.get(i).copied().flatten().map(|at| (at, Some(total))))
    };
    col()
        .role("region")
        .label("Pull requests")
        .w(LIST)
        .h_full()
        .border_sides([0.0, 1.0, 0.0, 0.0], t.line)
        .child(head)
        .child(el().grow(1.0).min_h(0.0).w_full().child(col().key("list").w_full().h_full().scroll(ScrollSpec::default()).child(rows)))
        .children(s.github_note().map(|said| {
            text(said).key("github-note").role("status").live_region(LiveRegion::Polite).font(SMALL).color(t.text_2).wrap().w_full().px(18.0).py(10.0).border_sides([1.0, 0.0, 0.0, 0.0], t.line)
        }))
}

/// Without the owner, unless another repository in the list has the same name.
fn short_name(s: &App, repo: &'static str) -> &'static str {
    let name = |r: &'static str| r.rsplit('/').next().unwrap_or(r);
    if s.prs.iter().any(|p| p.repo != repo && name(p.repo) == name(repo)) { repo } else { name(repo) }
}

/// Says the list is held to one repository, also while the sidebar is away, and lifts it.
fn repo_chip(t: &Theme, repo: &'static str, short: &'static str) -> El {
    pressable(row())
        .key("clear-repo")
        .role("button")
        .label(format!("Only {repo}. Show every repository"))
        .help("Show every repository")
        .focusable(true)
        .max_w(150.0)
        .h(24.0)
        .pl(8.0)
        .pr(4.0)
        .gap(4.0)
        .items_center()
        .radius(6.0)
        .border(1.0, t.line_strong)
        .hover_fill(t.active)
        .on_press(|s: &mut App, tx: &mut Tx| {
            swap(tx);
            s.repo = None;
            s.settle_selection();
        })
        .child(text(short).font(SMALL).color(t.text_2).truncate().min_w(0.0).shrink())
        .child(icon(CROSS, 14.0, t.text_3))
}

pub fn ago(age: &str) -> String {
    if age == "now" { "just now".into() } else { format!("{age} ago") }
}

/// What the list says about a PR: the worst thing found, or what happens next.
fn summary(s: &App, i: usize) -> String {
    let p = s.prs[i];
    match s.status[i] {
        Status::Agent if p.added.is_some() => format!("Waiting for {}", p.agent),
        Status::Agent => format!("{} is working on it", p.agent),
        _ => p.findings.first().map_or_else(|| p.facts(), |f| f.title.into()),
    }
}

fn list_row(s: &App, t: &Theme, i: usize) -> El {
    let p = s.prs[i];
    let on = s.sel == i;
    let mut e = row()
        .key(format!("pr-{}", p.key()))
        .role("option")
        .label(format!("{}. {}", p.title, summary(s, i)))
        .description(format!("{}, {}", group_label(s.status[i]), ago(&p.age())))
        .checked(on)
        .focusable(true)
        .focus_selected(on)
        .w_full()
        .px(10.0)
        .py(9.0)
        .gap(10.0)
        .radius(8.0)
        .hover_fill(if on { t.active } else { t.hover })
        .press_fill(t.active)
        // A decided PR leaves toward the decision, and Undo brings it back the same way. One from
        // an agent drops into the place the list opens for it.
        .transition(Transition {
            insertion: if s.arrived.contains(&i) { Transition::offset(0.0, -14.0) } else { Transition::offset(20.0, 0.0) }.combined(Transition::opacity()).insertion,
            ..Transition::offset(20.0, 0.0).combined(Transition::opacity())
        })
        .transition_motion(motion::SETTLE, motion::SNAP_EXIT)
        .on_press(move |s: &mut App, tx: &mut Tx| {
            tx.color_motion(Spring::NONE);
            // Pressing the open one again must not close what is being written or read.
            if s.sel != i {
                s.open(i);
            }
        })
        .child(el().pt(1.500).child(status(t, s.status[i], 15.0)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(text(p.title).font(MEDIUM).color(t.text).truncate().grow(1.0))
                        .child(text(p.age()).font(SMALL.lh(19.0)).color(t.text_3).a11y_hidden()),
                )
                .child(text(summary(s, i)).font(SMALL.lh(17.0)).color(t.text_2).truncate()),
        );
    if on {
        e = e.fill(t.active);
    }
    e
}

/// Another PR takes the place of the last one: nearly whole from its first frame.
fn arrive() -> Transition {
    Transition { insertion: Effect::opacity(0.7), ..Transition::opacity() }
}

fn detail(s: &App, t: &Theme, k: &Kit, w: f32, inner: f32) -> El {
    let left = s.count(None);
    if !s.listed() && left > 0 {
        let n = if left == 1 { "1 pull request is".to_owned() } else { format!("{left} pull requests are") };
        return col()
            .role("main")
            .label("Nothing in this view")
            .grow(1.0)
            .h_full()
            .center()
            .gap(6.0)
            .child(text("Nothing in this view").role("heading").level(1).font(TITLE).color(t.text))
            .child(text(format!("{n} still in the inbox.")).font(BODY).color(t.text_2))
            .child(el().h(10.0))
            .child(button(t, "show-all", "Open the inbox", None, false).on_press(|s: &mut App, tx: &mut Tx| {
                swap(tx);
                s.repo = None;
                s.set_filter(Filter::All);
                hand_focus(tx, open_row(s));
            }));
    }
    if !s.listed() && s.github.connecting {
        return col()
            .role("main")
            .label("Reading GitHub")
            .grow(1.0)
            .h_full()
            .center()
            .child(text("Reading your pull requests from GitHub").role("heading").level(1).font(BODY).color(t.text_2));
    }
    if !s.listed() {
        return col()
            .role("main")
            .label("All clear")
            .grow(1.0)
            .h_full()
            .center()
            .gap(6.0)
            .child(text("All clear").role("heading").level(1).font(TITLE).color(t.text))
            .child(text("New pull requests show up here.").font(BODY).color(t.text_2));
    }
    let p = s.pr();
    let st = s.status[s.sel];
    let age = p.age();
    let inner_bits = inner.to_bits();
    let mut page = col()
        .key(format!("page-{}", p.key()))
        .w(inner)
        .pt(26.0)
        .pb(if s.composing { 28.0 } else { 72.0 })
        .child(text(p.title).role("heading").level(1).font(TITLE).color(t.text).wrap())
        .child(memo("detail-meta", (t.dark, p.uid(), age.as_str(), s.github.version), || meta(s, t).mt(8.0)));
    if let Some(g) = p.github.filter(|g| p.prompt.is_empty() && !g.body.is_empty()) {
        // Whoever opened it wrote this, so it doesn't pass for the person's request.
        page = page.child(text("Description").role("heading").level(2).font(SMALL).color(t.text_3).mt(18.0)).child(text(g.body.as_str()).font(BODY).color(t.text_2).wrap().max_w(760.0).mt(4.0));
    }
    if !p.prompt.is_empty() || !s.asked[s.sel].is_empty() {
        page = page.child(memo("detail-ask", (t.dark, p.uid(), st as u8, &s.asked[s.sel]), || ask(s, t).mt(18.0)));
    }
    if !p.findings.is_empty() {
        page = page.child(memo("detail-findings", (t.dark, p.uid(), s.focus), || findings(s, t).mt(18.0)));
    }
    page = page.child(evidence_panel(s, t, k, inner).mt(26.0));
    if s.github.details.get(&s.sel).is_some_and(|d| !d.notes.is_empty()) {
        page = page.child(memo("detail-notes", (t.dark, p.uid(), s.github.version), || notes(s, t).mt(32.0)));
    }
    if !p.results.is_empty() {
        page = page.child(memo("detail-results", (t.dark, p.uid(), inner_bits), || results(t, s, inner).mt(32.0)));
    }

    let scroll = col()
        .key(format!("detail-{}", p.key()))
        .w_full()
        .h_full()
        .items_center()
        .transition(arrive())
        .transition_motion(Curve::tween(0.1, OUT), Anim::INSTANT)
        .scroll(ScrollSpec::default())
        .child(page);
    let mut e = col()
        .role("main")
        .label(p.title)
        .w(w)
        .h_full()
        .child(top_bar(s, t, inner))
        .child(el().grow(1.0).min_h(0.0).w_full().child(scroll));
    if s.composing {
        e = e.child(composer(s, t, k, inner));
    }
    e
}

fn toast(s: &App, t: &Theme, right: f32, room: f32) -> Option<El> {
    let said = s.problem.as_ref().or(s.news.as_ref()).or(s.undo.as_ref().filter(|_| s.notice).map(|u| &u.2))?;
    let undo = (s.problem.is_none() && s.news.is_none()).then(|| button(t, "undo", "Undo", Some("Z"), false).on_press(undo));
    Some(
        row().key("toast").role("status").live_region(LiveRegion::Polite).on_hover_change(|s: &mut App, over, _| s.held = over).pin(None, None, Some(right), Some(28.0)).transition(Transition::offset(0.0, 12.0).combined(Transition::opacity())).transition_motion(motion::SETTLE, motion::SNAP_EXIT).child(
            row()
                .h(38.0)
                .pl(14.0)
                .pr(5.0)
                .gap(6.0)
                .items_center()
                .radius(10.0)
                .fill(t.popover)
                .border(1.0, t.line_strong)
                .shadow(8.0, 24.0, rune::Color::BLACK.alpha(if t.dark { 0.5 } else { 0.12 }))
                .max_w(room)
                .child(text(said.clone()).font(MEDIUM).color(t.text).truncate().min_w(0.0).shrink().pr(8.0))
                .children(undo)
                .child(icon_button(t, "dismiss", "Dismiss", CROSS).on_press(dismiss)),
        ),
    )
}

/// Lined up with the page under it, however wide the window is.
fn top_bar(s: &App, t: &Theme, inner: f32) -> El {
    row().w_full().h(48.0).justify_center().border_sides([0.0, 0.0, 1.0, 0.0], t.line).child(actions(s, t, inner).w(inner))
}

fn actions(s: &App, t: &Theme, inner: f32) -> El {
    let p = s.pr();
    let mut e = row()
        .h_full()
        .gap(8.0)
        .items_center()
        // The question needs the room in a small window, and the number says enough.
        .children((!s.confirming || inner >= 640.0).then(|| swaps(text(p.repo).key("repo").font(BODY).color(t.text_2).truncate().min_w(0.0).shrink())))
        .children((!s.confirming || inner >= 640.0).then(|| swaps(icon("M6.500 4.500 10 8l-3.500 3.500", 12.0, t.text_3).key("repo-arrow"))))
        .child(text(format!("#{}", p.id)).key("number").font(NUMBER).color(t.text))
        .child(el().grow(1.0));
    if s.status[s.sel] == Status::Agent {
        return e.child(status(t, Status::Agent, 15.0)).child(text(if p.added.is_some() { format!("Your answer is ready for {}", p.agent) } else { format!("{} is working on your request", p.agent) }).font(BODY).color(t.text_2).truncate().max_w(inner * 0.6));
    }
    if s.read_only() {
        return e.child(text("Read only").font(BODY).color(t.text_3).single_line()).child(button(t, "open-there", "Open on GitHub", Some("O"), false).on_press(open_there).transition_motion(motion::SNAP, Anim::INSTANT));
    }
    let n = p.findings.len();
    if s.confirming {
        let what = if n == 1 { "this finding".to_owned() } else { format!("{n} findings") };
        e = e
            .child(text(format!("Merge with {what} open?")).key("merge-question").role("alert").font(MEDIUM).color(t.text).pr(4.0).transition(Transition::offset(8.0, 0.0).combined(Transition::opacity())).transition_motion(motion::SNAP, Anim::INSTANT))
            .child(button(t, "cancel-merge", "Cancel", Some("Esc"), false).on_press(cancel).transition_motion(motion::SNAP, Anim::INSTANT))
            .child(button(t, "merge", "Merge anyway", Some("M"), true).on_press(merge).transition_motion(motion::SNAP, Anim::INSTANT));
        return e;
    }
    if s.status[s.sel] == Status::New {
        // Nobody has judged this one, so neither answer is suggested.
        return e
            .child(button(t, "request", "Request changes", Some("R"), false).on_press(|s: &mut App, tx: &mut Tx| compose(s, tx)).transition_motion(motion::SNAP, Anim::INSTANT))
            .child(button(t, "merge", "Approve", Some("A"), false).on_press(merge).transition_motion(motion::SNAP, Anim::INSTANT));
    }
    // The likely next step is the filled one.
    let ready = n == 0;
    e.child(button(t, "request", "Request changes", Some("R"), !ready).on_press(|s: &mut App, tx: &mut Tx| compose(s, tx)).transition_motion(motion::SNAP, Anim::INSTANT))
        .child(button(t, "merge", "Merge", Some("M"), ready).on_press(merge).transition_motion(motion::SNAP, Anim::INSTANT))
}

fn meta(s: &App, t: &Theme) -> El {
    let p = s.pr();
    let d = s.diffs[s.sel].files();
    let (a, r) = d.iter().fold((0, 0), |(a, r), f| (a + f.additions(), r + f.deletions()));
    let small = |x: String| text(x).font(SMALL).color(t.text_2).single_line();
    let mut e = row().w_full().flex_wrap().gap(16.0).items_center().child(small(format!("{}, {}", p.agent, ago(&p.age()))));
    if let Some(r) = s.story(s.sel).map(|p| p.revision).filter(|r| *r > 1) {
        e = e.child(small(format!("Revision {r}")));
    }
    // The code may still be on its way, or not be all of it.
    let (a, r) = p.github.map_or((a, r), |g| (g.additions as usize, g.deletions as usize));
    if !d.is_empty() || p.github.is_some() {
        e = e.child(row().gap(6.0).child(small(format!("+{a}"))).child(small(format!("−{r}"))));
    }
    if let Some(g) = p.github {
        let checks = s.github.details.get(&s.sel).filter(|d| d.checked == g.head_sha).map_or(&[][..], |d| &d.checks);
        let (mark, c, said) = match g.ci {
            Ci::None => (None, t.text_2, "No checks".into()),
            Ci::Running => (None, t.text_2, "Checks are running".into()),
            Ci::Pass => (Some(CHECK), t.green, "Checks pass".into()),
            Ci::Fail => {
                let names: Vec<_> = checks.iter().filter(|c| c.passed == Some(false)).map(|c| c.name.as_str()).collect();
                (Some("M5 5l6 6M11 5l-6 6"), t.red, if names.is_empty() { "Checks fail".into() } else { format!("Failed: {}", names.join(", ")) })
            }
        };
        let words = text(said).key("ci").font(SMALL).color(if g.ci == Ci::Fail { t.red } else { t.text_2 }).truncate().min_w(0.0).shrink();
        e = e.child(row().min_w(0.0).max_w(420.0).gap(5.0).items_center().children(mark.map(|d| icon(d, 14.0, c))).child(words));
        for said in g.facts().into_iter().filter(|f| !f.contains("hecks")) {
            e = e.child(small(said.into()));
        }
    }
    for (name, result, ok) in p.checks {
        let c = if *ok { t.green } else { t.red };
        e = e.child(
            row()
                .gap(5.0)
                .items_center()
                .child(icon(if *ok { CHECK } else { "M5 5l6 6M11 5l-6 6" }, 14.0, c))
                .child(text(format!("{name} {result}")).font(SMALL).color(if *ok { t.text_2 } else { t.red })),
        );
    }
    e
}

/// The request in the person's words, with the part that was missed marked.
fn ask(s: &App, t: &Theme) -> El {
    let p = s.pr();
    let (mut full, mut spans) = (String::new(), Vec::new());
    for (part, met) in p.prompt {
        let from = full.len();
        full.push_str(part);
        if !met {
            spans.push(Span::new(from, full.len()).color(t.text).underline(t.red));
        }
    }
    let mut e = col().w_full().gap(8.0);
    if !full.is_empty() {
        e = e.child(rich(full, spans).font(LEAD).color(t.text_2).max_w(760.0));
    }
    if s.status[s.sel] == Status::Agent {
        for a in &s.asked[s.sel] {
            e = e.child(
                row()
                    .gap(10.0)
                    .pl(12.0)
                    .border_sides([0.0, 0.0, 0.0, 2.0], t.line_strong)
                    .child(text("You asked").font(BODY).color(t.text_3))
                    .child(text(a.clone()).font(BODY).color(t.text).wrap().shrink()),
            );
        }
    }
    e
}

fn findings(s: &App, t: &Theme) -> El {
    // One highlight that moves to the finding pointed at, in step with its mark on the evidence.
    let total = s.pr().findings.len();
    let mut e = letters_are_shortcuts(col()).role("listbox").label("Findings").w_full().gap(FINDING_STEP - FINDING).focus_group().focus_group_axis(FocusGroupAxis::Vertical).on_focus_group_move(|s: &mut App, to: FocusGroupMove, tx: &mut Tx| point(s, to.index, tx)).child(
        el().key("finding-focus")
            .pin(Some(0.0), Some(s.focus as f32 * FINDING_STEP), Some(0.0), None)
            .h(FINDING)
            .radius(8.0)
            .fill(t.red_soft)
            .a11y_hidden(),
    );
    for (i, f) in s.pr().findings.iter().enumerate() {
        let on = s.focus == i;
        let r = row()
            .key(format!("finding-{i}"))
            .role("option")
            .label(f.title)
            .description(f.place)
            .position_in_set(i + 1, total)
            .checked(on)
            .focusable(true)
            .focus_selected(on)
            .w_full()
            .h(FINDING)
            .px(10.0)
            .gap(10.0)
            .items_center()
            .radius(8.0)
            .hover_fill(if on { t.red.alpha(0.0) } else { t.hover })
            .on_press(move |s: &mut App, tx: &mut Tx| point(s, i, tx))
            .child(evidence::pin(t, i, on))
            .child(text(f.title).font(MEDIUM).color(t.text).truncate().grow(1.0))
            .child(text(f.place).font(MONO).color(if on { t.text_2 } else { t.text_3 }).single_line().a11y_hidden());
        e = e.child(r);
    }
    e
}

fn evidence_panel(s: &App, t: &Theme, k: &Kit, w: f32) -> El {
    let p = s.pr();
    let mut tabs = letters_are_shortcuts(row()).role("tablist").label("Evidence").focus_group().focus_group_axis(FocusGroupAxis::Horizontal).gap(6.0).items_center();
    for (i, ev) in p.evidence.iter().enumerate() {
        let n = p.findings.iter().filter(|f| f.evidence == i).count();
        tabs = tabs.child(tab(t, &format!("tabs-{}", p.key()), format!("tab-{i}"), ev.name(), s.tab == i, Some(n)).shortcut_hint((i + 1).to_string()).controls("evidence-body").on_press(move |s: &mut App| s.show(i)));
    }
    // In a small window the controls take a line of their own.
    let narrow = w < 700.0;
    let mut tools = row().gap(8.0).items_center();
    if let Some(c) = s.zoomable() {
        if matches!(c, Capture::Shots(_)) && capture::tallest(c) > 640.0 && capture::has_before(c) && !capture::marks(c).is_empty() {
            // On a long page the change can be far below.
            tools = tools.child(button(t, "next-change", "Next change", Some("N"), false).on_press(next_change));
        }
        tools = tools.child(swaps(zoom_control(s, t)));
    }
    if let Evidence::Interface(c) = s.evidence()
        && capture::has_before(c)
        && !s.broken(1)
    {
        let group = format!("mode-{}", p.key());
        tools = tools.child(swaps(
            switch(t)
                .key("mode")
                .child(option(t, &group, "mode-slide", "Slider", !s.side_by_side).on_press(|s: &mut App, tx: &mut Tx| {
                    tx.motion(motion::SNAP);
                    s.side_by_side = false;
                }))
                .child(option(t, &group, "mode-sides", "Side by side", s.side_by_side).on_press(|s: &mut App, tx: &mut Tx| {
                    tx.motion(motion::SNAP);
                    s.side_by_side = true;
                })),
        ));
    }
    let tabs = row().w_full().items_center().child(tabs).child(el().grow(1.0));
    let (tabs, below) = if narrow && s.zoomable().is_some() { (tabs, Some(row().w_full().justify_end().child(tools))) } else { (tabs.child(tools), None) };
    let body = match s.evidence() {
        Evidence::Interface(c) => evidence::interface(s, t, c, w),
        Evidence::NoCapture(f) => evidence::no_capture(t, f),
        Evidence::Performance(d) => evidence::performance(s, t, d, w),
        Evidence::Behavior => evidence::behavior(s, t, w),
        Evidence::Code => code_there(s, t, k, w).unwrap_or_else(|| code(s, t, k, w)),
    };
    col().w_full().gap(12.0).child(tabs).children(below).child(
        col().key("evidence-body").role("tabpanel").labelled_by(format!("tab-{}", s.tab)).w_full().child(swaps(col().key(format!("evidence-{}", s.tab)).w_full().child(body))),
    )
}

fn zoom_control(s: &App, t: &Theme) -> El {
    // One with nowhere to go stays where it is and keeps the focus, only fainter.
    let step = |key: &str, label: &str, d: &str, by: i32| {
        icon_button(t, key, label, d).size(26.0, 26.0).opacity(if s.next_zoom(by).is_some() { 1.0 } else { 0.4 }).on_press(move |s: &mut App, tx: &mut Tx| zoom(s, by, tx))
    };
    row()
        .key("zoom")
        .role("group")
        .label("Zoom")
        .h(28.0)
        .items_center()
        .radius(8.0)
        .fill(t.raised)
        .border(1.0, t.line)
        .child(step("zoom-out", "Zoom out (−)", "M4 8h8", -1))
        .child(
            pressable(row())
                .key("zoom-fit")
                .role("button")
                .label(format!("Zoom {}. Fit the capture", zoom_label(s.zoom)))
                .help("Fit the capture (0)")
                .focusable(true)
                .size(36.0, 26.0)
                .center()
                .radius(6.0)
                .hover_fill(t.active)
                .on_press(|s: &mut App, tx: &mut Tx| zoom(s, 0, tx))
                .child(text(zoom_label(s.zoom)).font(SMALL_MEDIUM).color(if s.zoom > 1.0 { t.text } else { t.text_2 }).single_line()),
        )
        .child(step("zoom-in", "Zoom in (+)", "M8 4v8M4 8h8", 1))
}

/// What people and bots wrote about it on GitHub, newest first.
fn notes(s: &App, t: &Theme) -> El {
    const MOST: usize = 8;
    let all = s.github.details.get(&s.sel).map_or(&[][..], |d| &d.notes);
    let mut e = col().w_full().child(text("Said on GitHub").role("heading").level(2).font(MEDIUM).color(t.text).mb(8.0));
    for n in all.iter().take(MOST) {
        e = e.child(
            row()
                .w_full()
                .min_h(38.0)
                .py(9.0)
                .gap(10.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], t.line)
                .child(text(n.who.clone()).font(BODY).color(t.text_2).truncate().w(150.0))
                .child(text(n.said.clone()).font(BODY).color(t.text).wrap().grow(1.0).min_w(0.0))
                .children((!n.place.is_empty()).then(|| text(n.place.clone()).font(MONO.lh(19.0)).color(t.text_3).truncate().max_w(240.0))),
        );
    }
    let more = all.len().saturating_sub(MOST);
    e.children((more > 0).then(|| text(format!("{more} more on GitHub")).font(SMALL).color(t.text_3).pt(10.0)))
}

/// The code of a PR on GitHub, or why it isn't here.
fn code_there(s: &App, t: &Theme, k: &Kit, w: f32) -> Option<El> {
    let g = s.pr().github?;
    let d = s.github.details.get(&s.sel);
    let trouble = d.and_then(|d| d.trouble.as_ref());
    let files = s.diffs[s.sel].files().len();
    let head = d.and_then(|d| d.head.as_deref());
    let said = match (head, trouble) {
        (None, None) => Some("Reading the code from GitHub".to_owned()),
        (None, Some(why)) => Some(format!("The code isn't here. {}", why.say())),
        (Some(h), why) if h != g.head_sha => Some(format!("This is the code before the last push. {}", why.map_or("Reading the new one".into(), |w| w.say()))),
        (Some(_), Some(why)) => Some(format!("This may be out of date. {}", why.say())),
        _ if g.files as usize > files => Some(format!("{files} of {} files. The rest are on GitHub", g.files)),
        _ if files == 0 => Some("No files changed".into()),
        _ => None,
    };
    let said = said.map(|w| text(w).key("code-note").role("status").live_region(LiveRegion::Polite).font(BODY).color(t.text_2).wrap());
    Some(if files == 0 {
        col().key("code").w_full().h(150.0).px(16.0).center().radius(9.0).fill(t.raised).border(1.0, t.line).children(said)
    } else {
        col().w_full().gap(10.0).children(said).child(code(s, t, k, w))
    })
}

fn code(s: &App, t: &Theme, k: &Kit, w: f32) -> El {
    let t2 = *t;
    let there = || s.diffs[s.sel].files().iter().map(|f| f.hunks.iter().map(|h| h.lines.len() + 1).sum::<usize>() + 3).sum();
    let lines: usize = if s.pr().github.is_some() { there() } else { s.pr().code.iter().map(|(_, a, b)| a.lines().count().max(b.lines().count()) + 5).sum() };
    let h = (lines as f32 * 21.0 + s.pr().notes.len() as f32 * 44.0).clamp(150.0, 460.0);
    let diff = DiffView::new(|s: &App| &s.diffs[s.sel], |s: &mut App| {
        let i = s.sel;
        &mut s.diffs[i]
    })
    .key(format!("diff-{}", s.pr().key()))
    .annotation(move |s: &App, a: &Annotation| {
        let i: usize = a.id.parse().unwrap_or(0);
        let f = &s.pr().findings[i];
        row()
            .w_full()
            .h(40.0)
            .px(12.0)
            .gap(10.0)
            .items_center()
            .fill(t2.red_soft)
            .child(evidence::pin(&t2, i, true))
            .child(text(f.title).font(MEDIUM).color(t2.text).truncate())
    })
    .build(s, k);
    el().key("code").w(w).h(h).clip_rounded(9.0).child(diff).child(el().absolute(0.0, 0.0).size(w, h).radius(9.0).border(1.0, t.line_strong))
}

fn results(t: &Theme, s: &App, w: f32) -> El {
    let p = s.pr();
    let ask_w = (w * 0.27).min(240.0);
    let mut e = col().w_full().child(text("What you asked, what you got").role("heading").level(2).font(MEDIUM).color(t.text).mb(8.0));
    for (met, asked, got, place) in p.results {
        let (d, c, said) = match met {
            Met::Yes => (CHECK, t.green, "Done"),
            Met::No => ("M5 5l6 6M11 5l-6 6", t.red, "Missed"),
            Met::Extra => ("M8 4.500v7M4.500 8h7", t.red, "Not asked for"),
        };
        e = e.child(
            row()
                .w_full()
                .min_h(38.0)
                .py(9.0)
                .gap(10.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], t.line)
                // Nothing else in the row says how it went.
                .child(el().role("image").label(said).pt(1.500).child(icon(d, 16.0, c)))
                .child(text(*asked).font(BODY).color(if *met == Met::Extra { t.text_3 } else { t.text_2 }).wrap().w(ask_w))
                .child(text(*got).font(BODY).color(t.text).wrap().grow(1.0).min_w(0.0))
                .child(text(*place).font(MONO.lh(19.0)).color(t.text_3).align(Align::End).single_line()),
        );
    }
    e.child(
        row()
            .w_full()
            .pt(10.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], t.line)
            .child(text(format!("{} {} nitpicks hidden.", p.undo, p.nitpicks)).font(SMALL).color(t.text_3)),
    )
}

fn composer(s: &App, t: &Theme, k: &Kit, w: f32) -> El {
    let p = s.pr();
    let mut c = col().w(w).gap(2.0);
    for (i, f) in p.findings.iter().enumerate() {
        let on = s.include.get(i).copied().unwrap_or(false);
        let mut box_ = el().size(16.0, 16.0).radius(5.0).center();
        box_ = if on { box_.fill(t.button).child(icon(CHECK, 16.0, t.on_button).key("tick").transition(Transition::scale(0.6).allow_small_scale()).transition_motion(Curve::tween(0.14, OUT), Curve::tween(0.1, OUT))) } else { box_.border(1.2, t.text_3) };
        c = c.child(
            row()
                .key(format!("include-{i}"))
                .role("checkbox")
                .checked(on)
                .label(f.request)
                .focusable(true)
                .w_full()
                .min_h(32.0)
                .py(6.0)
                .gap(10.0)
                .items_center()
                .on_press(move |s: &mut App| {
                    if let Some(b) = s.include.get_mut(i) {
                        *b = !*b;
                    }
                })
                .child(box_)
                .child(text(f.request).font(BODY).color(if on { t.text } else { t.text_3 }).wrap().shrink()),
        );
    }
    let send = button(t, "send", "Send", Some(if cfg!(target_os = "macos") { "⌘ ↵" } else { "Ctrl ↵" }), true);
    let send = if s.can_send() { send.on_press(send_it) } else { send.disabled(true).opacity(0.4) };
    let field = TextArea::new(&s.note)
        .plain()
        .auto_grow(1, 6)
        .width(None)
        .label("Add your own words")
        .placeholder(if p.findings.is_empty() { "What should change?" } else { "Add anything else" })
        .return_inserts_newline(true)
        .on_edit(|s: &mut App| &mut s.note)
        .on_submit(send_it)
        .build(k);
    c = c
        .child(el().key("note").w_full().mt(8.0).radius(8.0).fill(t.panel).border(1.0, t.line_strong).focus_within_ring(2.0, 0.0, t.ring).child(field))
        .child(
            row()
                .w_full()
                .mt(8.0)
                .gap(8.0)
                .items_center()
                .child(el().grow(1.0).min_w(0.0).children(s.problem.as_ref().map(|p| text(p.clone()).key("send-problem").role("alert").font(BODY).color(t.red).truncate())))
                .child(button(t, "cancel", "Cancel", Some("Esc"), false).on_press(cancel))
                .child(send),
        );
    col()
        .key("composer")
        // Before the field hears it: one Escape closes, not two.
        .on_key_preview(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key == Key::Escape {
                cancel(s, tx);
            } else if ev.key == Key::Enter && ev.mods.cmd {
                // From the ticks and the buttons too, not only from the field.
                send_it(s, tx);
            } else {
                return false;
            }
            true
        })
        .w_full()
        .items_center()
        .py(14.0)
        .fill(t.raised)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.line_strong)
        // A solid sheet from the bottom edge and back into it.
        .transition(Transition::move_edge(Edge::Bottom).fade_last(0.01))
        .transition_motion(motion::GLIDE, motion::SNAP)
        .child(c)
}
