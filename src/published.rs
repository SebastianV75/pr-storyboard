//! What an agent published on the pull request in GitHub: its captures one at a time, compared only
//! when the page says which one is from before, and where each document comes from.

use crate::App;
use crate::artifacts::{Document, Gallery};
use crate::data::{Evidence, age};
use crate::evidence;
use crate::github::{Pull, SITE};
use crate::theme::*;
use crate::ui::*;
use crate::view::{ago, open_page};
use rune::tok::motion;
use rune::{El, LiveRegion, Tx, col, el, row, text};

/// Goes to the next (1) or the previous (-1) capture.
pub fn walk(s: &mut App, by: i32, tx: &mut Tx) {
    if s.step_picture(by) {
        tx.motion(motion::SNAP);
        let Some((g, at)) = s.gallery() else { return };
        tx.announce(format!("{} of {}. {}", at + 1, g.all.len(), said(g, at)), LiveRegion::Polite);
    }
}

/// What a capture is called, with the heading it is under if that adds something.
fn said(g: &Gallery, at: usize) -> String {
    let (doc, i, shots) = g.all[at];
    let p = &g.documents[doc].pictures[i];
    let (name, head) = (p.name.as_str(), p.heading.as_str());
    match (name.is_empty(), head.is_empty()) {
        (true, true) if shots.before.is_some() => "Before and after".into(),
        (true, true) => "Capture".into(),
        (true, false) => head.into(),
        (false, true) => name.into(),
        _ if name.to_lowercase().starts_with(&head.to_lowercase()) => name.into(),
        _ if head.to_lowercase().starts_with(&name.to_lowercase()) => head.into(),
        _ => format!("{head}: {name}"),
    }
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// Whether it was published for another commit than the one the pull request is at.
fn old(d: &Document, g: &Pull) -> bool {
    !d.commit.is_empty() && !g.head_sha.starts_with(&d.commit)
}

/// The captures, and the documents they came in.
pub fn panel(s: &App, t: &Theme, g: &'static Gallery, w: f32) -> El {
    let mut e = col().w_full().gap(12.0);
    if let Some(c) = g.capture(s.picture) {
        e = e.child(bar(s, t, g, w)).child(evidence::interface(s, t, c, w));
    }
    let docs = g.documents.iter().enumerate().map(|(i, d)| document(s, t, d, i, w));
    let more = g.more.then(|| text("There are more on GitHub").font(BODY).color(t.text_2));
    e.child(col().key("documents").role("list").label("Published on GitHub").w_full().children(docs)).children(more)
}

/// Which capture this is, and the way to the others.
fn bar(s: &App, t: &Theme, g: &Gallery, w: f32) -> El {
    let (at, n) = (s.picture, g.all.len());
    let step = |key: &str, label: &str, hint: &str, d: &str, by: i32| {
        let there = at.checked_add_signed(by as isize).is_some_and(|i| i < n);
        icon_button(t, key, label, d).size(26.0, 26.0).disabled(!there).opacity(if there { 1.0 } else { 0.4 }).shortcut_hint(hint).on_press(move |s: &mut App, tx: &mut Tx| walk(s, by, tx))
    };
    let mut e = row().key("pictures").w_full().min_h(28.0).gap(10.0).items_center();
    if n > 1 {
        e = e.child(
            row()
                .role("group")
                .label("Captures")
                .h(28.0)
                .items_center()
                .radius(8.0)
                .fill(t.raised)
                .border(1.0, t.line)
                .child(step("picture-back", "Previous capture (←)", "Left", "M9.500 4.500 6 8l3.500 3.500", -1))
                .child(text(format!("{} of {n}", at + 1)).font(SMALL_MEDIUM).color(t.text_2).single_line().px(4.0))
                .child(step("picture-next", "Next capture (→)", "Right", "M6.500 4.500 10 8l-3.500 3.500", 1)),
        );
    }
    let name = said(g, at);
    let e = e.child(text(name.clone()).key("picture-name").font(MEDIUM).color(t.text).truncate().help_when_truncated(name).min_w(0.0).shrink()).child(el().grow(1.0));
    let from = &g.documents[g.all[at].0];
    // It is under the capture too, but this can't be missed.
    let late = s.pr().github.is_some_and(|p| old(from, p)).then(|| if w < 700.0 { "Earlier commit".into() } else { format!("From an earlier commit, {}", short(&from.commit)) });
    e.children(late.map(|l| text(l).key("picture-old").font(BODY).color(t.text_2).single_line()))
}

fn document(s: &App, t: &Theme, d: &Document, i: usize, w: f32) -> El {
    let g = s.pr().github;
    let commit = match g {
        _ if d.commit.is_empty() => "It doesn't say for which commit".to_owned(),
        Some(g) if old(d, g) => format!("For an earlier commit, {}. The pull request is at {} now", short(&d.commit), short(&g.head_sha)),
        _ => format!("For the current commit, {}", short(&d.commit)),
    };
    let when = if d.at == 0 { String::new() } else { format!(" {}", ago(&age(d.at))) };
    let count = |n: u32, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 picture {one}")),
        n => Some(format!("{n} pictures {many}")),
    };
    let left = [count(d.elsewhere, "is on another server, and isn't loaded here", "are on another server, and aren't loaded here"), count(d.odd, "can't be shown here", "can't be shown here")];
    let small = |x: String| text(x).font(SMALL).color(t.text_2).wrap();
    let words = (d.pictures.is_empty() && !d.words.is_empty()).then(|| text(d.words.clone()).font(BODY).color(t.text_2).wrap().max_lines(8).max_w(760.0).mt(6.0));
    let about = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(d.name.clone()).font(MEDIUM).color(t.text).truncate().help_when_truncated(d.name.clone()))
        .child(small(format!("Published on GitHub by {}{when}. {commit}", d.by)))
        .children(left.into_iter().flatten().map(small))
        .children(words);
    let mut e = row().key(format!("document-{}", d.number)).role("listitem").w_full().gap(12.0).py(10.0).items_start().child(about);
    if i > 0 {
        e = e.border_sides([1.0, 0.0, 0.0, 0.0], t.line);
    }
    let url = g.and_then(|g| address(g, d.number));
    let label = if w < 700.0 { "Open" } else { "Open on GitHub" };
    e.children(url.map(|u| button(t, &format!("open-document-{}", d.number), label, None, false).label(format!("Open {} on GitHub", d.name)).on_press(move |s: &mut App, tx: &mut Tx| open_page(s, &u, tx))))
}

/// Where a document is. Made here from what GitHub calls the pull request, never taken from the document.
fn address(g: &Pull, number: u32) -> Option<String> {
    let at = g.api()?;
    Some(format!("{SITE}{}/pull/{}/artifacts/{number}", at.strip_prefix("repos/")?, g.number))
}

/// What is being read or could not be, said beside the tabs so it never moves the evidence.
pub fn note(s: &App, t: &Theme) -> Option<El> {
    s.on_github(s.sel)?;
    let d = s.github.details.get(&s.sel);
    let there = d.is_some_and(|d| d.published.is_some());
    let too_much = d.and_then(|d| d.published).is_some_and(|g| g.more && g.documents.is_empty());
    let said = match d.and_then(|d| d.unread.as_ref()) {
        // The code and the checks already say so.
        Some(why) if d.is_some_and(|d| d.trouble.as_ref() == Some(why)) => return None,
        Some(why) if there => format!("These captures may be out of date. {}", why.say()),
        Some(why) => format!("Can't read the captures on GitHub. {}", why.say()),
        None if too_much => "What is published on GitHub is too large to show here".into(),
        None if there || !s.reads_published() => return None,
        None => "Looking for captures on GitHub".into(),
    };
    Some(text(said.clone()).key("published-note").role("status").live_region(LiveRegion::Polite).font(SMALL).color(t.text_2).truncate().help_when_truncated(said).max_w(420.0).min_w(0.0))
}

/// Where what an agent sent to Twoup comes from.
pub fn sent(s: &App, t: &Theme) -> Option<El> {
    let story = s.story(s.sel).filter(|_| s.pr().github.is_some())?;
    if matches!(s.pr().evidence[s.tab], Evidence::Artifacts(_) | Evidence::Code | Evidence::Checks | Evidence::Comments | Evidence::Results) {
        return None;
    }
    Some(text(format!("Sent to Twoup by {}, revision {}. It doesn't say for which commit", crate::inbox::mid_sentence(s.pr().agent), story.revision)).key("sent-by").font(SMALL).color(t.text_2).wrap())
}

#[cfg(test)]
#[path = "published_tests.rs"]
mod tests;
