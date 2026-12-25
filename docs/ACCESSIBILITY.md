# Twoup (Native Rune App) — Accessibility & Layout Audit

Audited against the uncommitted native Rust/Rune source copied from `/home/sebas/Projects/pr-storyboard`, pinned to `rune` / `rune-kit` commit `550ca642919196201365062962d9fa8fbc84b3e0` (`Cargo.toml`).

Verification methods used in an isolated build copy:
- Headless runtime tests exercising `Tab`, `Enter`, `Space`, arrow keys, `Escape`, `Ctrl+Enter`, `Runtime::accessibility_json()`, and `Runtime::a11y_audit_with(A11yAuditOptions::default().enable(A11yAuditRule::LowTextContrast))`.
- Accessibility tree dumps (`--tree`) across all 13 scenes (`default` + the 12 `--list-scenes` scenes).
- Headless snapshots (`--snap`) at `960x600` (sidebar hidden and toggled open) and `2560x1440`, in both `--theme dark` and `--theme light`.
- Exact WCAG 2.1 contrast calculations using linear-sRGB compositing matching `rune-core` (`Color::srgb`, `Color::mix`, `Color::alpha`) and `rune-runtime-a11y` (`a11y/audit/contrast.rs`).

Findings are ordered by severity (12 total).

---

## Status of finding 1

Fixed for the keyboard and in the accessibility tree. The finding below keeps the original text, with the line numbers of the audited source. Every control it names answers to the keyboard on every sample PR that has it, at 1440x900 and 960x600.

| Control | Now | Test in `src/tests.rs` |
| --- | --- | --- |
| Before and after divider (`compare`) | A slider that `Tab` reaches. Arrows move it by 5, Page Up and Page Down by 50, `Home` and `End` to the ends. It exposes its value as a number from 0 to 100 and in words, and assistive technology can step it or set it. | `the_divider_says_where_it_is_and_goes_where_it_is_told` |
| Finding callouts (`chip-*`) | Named buttons that `Tab` reaches and `Enter` or `Space` presses. | `every_callout_and_flagged_metric_is_reached_with_tab_and_pressed` |
| Metrics with a finding (`metric-*`) | The same, with both values and the change in the name. The other metrics do nothing when pressed, so they are text and not a `Tab` stop. | `every_callout_and_flagged_metric_is_reached_with_tab_and_pressed` |
| Chart points (`chart-hit`) | A slider that goes point by point with the arrows, `Home` and `End`. The point it reads out is marked on the chart from the moment the keyboard reaches it, and the chart goes back to the last values when the keyboard leaves. | `a_chart_is_read_point_by_point_from_the_keyboard` |

Side by side there is no divider, so `compare` is not a slider there. The callouts still work.

Not verified: nobody has listened to these controls with a real screen reader (Orca or VoiceOver). The callouts sit inside the divider in the tree, and some screen readers skip what is inside a slider: check that first. The list of findings above the evidence leads to the same places.

---

## Status of findings 7, 8, 10 and 11

Fixed. The findings below keep the original text, with the line numbers of the audited source. The audit went from 258 `LabelInNameMismatch` and 17 `UnnamedImage` to none, over every sample PR and tab, both window sizes, side by side, and the confirm, merged and composing states.

| Finding | Now | Test in `src/tests.rs` |
| --- | --- | --- |
| 7. Figures without words | The chart, both timelines and the captures are figures described in words. The drawing inside them is hidden from assistive technology. | `figures_say_in_words_what_they_draw`, `the_audit_finds_nothing_on_any_page` |
| 8. Wrong roles | PRs and findings are options of a listbox with their position. Views use `current`. Tabs control a tab panel. | `lists_views_and_tabs_have_their_own_roles` |
| 10. Incomplete names | Names carry the count, shortcuts are exposed as such, rows describe their state and age, findings their place. The theme and sidebar buttons say what they will do or their state. | `names_carry_the_counts_and_shortcuts_that_are_seen` |
| 11. No landmarks or headings | Navigation, region and main landmarks that `F6` moves between, headings on two levels, and the toast and the merge question are announced. | `the_page_has_landmarks_and_headings` |

A listbox takes typed letters to jump between its options, which would swallow `j`, `k`, `r` and `m`. The app's shortcuts go first (`letters_stay_shortcuts_while_a_list_has_the_focus`).

Not done: nobody has listened to the app with a real screen reader (Orca or VoiceOver). All of this was checked in the accessibility tree.

---

## 1. [Critical] Interactive evidence controls are unreachable by keyboard, and the before/after slider exposes no numeric value or arrow/AT stepping

**Locations**
- `src/evidence.rs:107-121` (`compare` slider)
- `src/evidence.rs:47` (`chip-{id}` finding callout buttons on captures)
- `src/evidence.rs:308` (flagged `metric-{i}` rows with `.on_press(...)`)
- `src/evidence.rs:264-272` (`chart-hit` pointer-only hover inspection)

**How to reproduce**
1. Run the app on the default scene (`#482`) and press `Tab` through the entire window (23 stops at `1440x900`). Focus skips `compare`, `chip-0`, and `chip-1`.
2. Switch to `#317` (`--scene sessions`) or `#493` (`--scene bundle`) and `Tab` through the window: focus skips flagged `metric-2` / `metric-1` and `chart-hit`.
3. Inspect `--tree` (`default.json`) or run `rt.a11y_audit()`:
   - `compare` reports `role: "slider"`, `name: "Compare before and after"`, with no `focus` action, no `numericValue`/`minNumericValue`/`maxNumericValue`, no `value`, and triggers `A11yAuditRule::FocusRoleMismatch` (`"interactive slider is not focusable"`).
   - `tx.focus("compare", true)`, `tx.focus("chip-0", true)`, and `tx.focus("metric-2", true)` all leave focus as `None`.
   - While `b` toggles full before/after (`src/main.rs:290`), keyboard users cannot drag/step the divider incrementally, activate callout chips, activate flagged metric rows, or inspect intermediate points on the performance chart.

**Fix (pinned Rune APIs)**
- On `compare` (`src/evidence.rs:107`), add keyboard focus, ARIA range metadata, step/limit/set-value handlers, and orientation:
  ```rust
  let pct = (s.split * 100.0).round();
  el().key("compare")
      .role("slider")
      .label("Compare before and after")
      .orientation(rune::Orientation::Horizontal)
      .range_value(pct as f64, 0.0, 100.0)
      .range_step(5.0)
      .a11y_value(format!("{pct:.0}% before"))
      .focusable(true)
      .on_step(|s: &mut App, by: i32, tx: &mut Tx| {
          tx.instant();
          s.split = (s.split + by as f32 * 0.05).clamp(0.0, 1.0);
      })
      .on_step_limit(|s: &mut App, to_end: bool, tx: &mut Tx| {
          tx.instant();
          s.split = if to_end { 1.0 } else { 0.0 };
      })
      .on_set_value(|s: &mut App, v: f64, tx: &mut Tx| {
          tx.instant();
          s.split = (v as f32 / 100.0).clamp(0.0, 1.0);
      })
  ```
- On `chip-{id}` (`src/evidence.rs:47`), add `.focusable(true)` alongside `.role("button").on_press(...)`.
- On flagged `metric-{i}` rows (`src/evidence.rs:308`), add `.role("button").label(format!("{}, {} to {}", m.name, with_unit(m.before, m.unit), with_unit(m.after, m.unit))).focusable(true)`.
- On `chart-hit` (`src/evidence.rs:264`), make it keyboard-steppable with `.focusable(true).role("slider").label(format!("{} sample point", p.title)).range_value(at as f64, 0.0, (n - 1) as f64).range_step(1.0).a11y_value(format!("{} {}: before {}, after {}", p.xs[at], p.x_label, with_unit(p.before[at], p.unit), with_unit(p.after[at], p.unit))).on_step(...)` and `.on_step_limit(...)`.

*Cited Rune APIs (`550ca64`)*: `El::focusable` (`crates/rune-el/src/el/focus.rs:765`), `El::orientation` (`el/a11y/properties.rs:146`), `El::range_value` (`properties.rs:400`), `El::range_step` (`properties.rs:445`), `El::a11y_value` (`properties.rs:70`), `El::on_step` (`focus.rs:813`), `El::on_step_limit` (`focus.rs:643`), `El::on_set_value` (`focus.rs:654`), `rune::Orientation` (`crates/rune/src/lib.rs:355`).

---

## 2. [Critical] `Enter` activates no focused control, and `tablist`, `radiogroup`, and list widgets lack arrow-key roving focus

**Locations**
- `src/view.rs:15` (`view` never enables Return-key activation)
- `src/view.rs:344-366` (`evidence_panel` `tablist` and `mode-slide`/`mode-sides` radios)
- `src/view.rs:42-61, 138-159, 321-334` (sidebar items, PR list rows, finding rows)
- `src/ui.rs:29, 51, 66` (`button`, `icon_button`, `tab`)

**How to reproduce**
1. Focus `pr-317`, `merge`, or `tab-1` via `Tab` and press `Key::Enter`: nothing happens (`sel` stays `0`, `confirming` stays `false`, `tab` stays `0`). Only `Space` activates controls, because Rune defaults to AppKit `takes_return` rules (`crates/rune-runtime/src/runtime/input/focus/query.rs:596-616`) unless `Cx::press_on_return()` or `El::press_on_return()` is set.
2. Focus `tab-0` or `mode-slide` and press `Right` arrow: focus remains on `tab-0` / `mode-slide` and selection does not change.
3. Inspect `--tree` on `default.json`: `mode-slide` and `mode-sides` have `role: "radio"` as direct siblings of `tab-*` inside `role: "tab-list"` with no enclosing `radiogroup`.
4. Pressing `Tab` from the top of the window requires stepping through 23 individual stops (6 sidebar items + 2 header buttons + 7 PR rows + 2 action buttons + 2 findings + 2 tabs + 2 radios) because none of the composite widgets use roving focus.

**Fix (pinned Rune APIs)**
1. Call `cx.press_on_return();` once at the top of `view()` (`src/view.rs:15`) so `Enter` activates every focused pressable control window-wide without breaking text inputs or `on_key`.
2. Wrap `mode-slide` and `mode-sides` in a dedicated `row().role("radiogroup").label("Comparison mode").focus_group().focus_group_axis(FocusGroupAxis::Horizontal)` sibling *outside* the `tablist`, and set `.focus_selected(on)` on each radio.
3. Add `.focus_group().focus_group_axis(FocusGroupAxis::Horizontal)` on the `tablist` (`src/view.rs:344`) and `.focus_selected(on)` on `ui::tab` (`src/ui.rs:66`). In Rune, roving `tab` and `radio` items inside a `focus_group` auto-activate on Left/Right arrows (`FocusFollows::Default`, `crates/rune-el/src/el/focus.rs:31`).
4. Add `.focus_group().focus_group_axis(FocusGroupAxis::Vertical)` on the PR list container (`src/view.rs:138`) with `.focus_selected(on)` on each row and `.on_focus_group_move(...)` calling `s.open(v[mv.index])`, so the list is a single `Tab` stop navigable with `Up`/`Down`/`Home`/`End` without conflicting with `on_key`.

*Cited Rune APIs (`550ca64`)*: `Cx::press_on_return` (`crates/rune-el/src/runtime/cx.rs:528`), `El::focus_group` (`crates/rune-el/src/el/focus.rs:400`), `El::focus_group_axis` (`el/focus/group.rs:60`), `El::focus_selected` (`focus.rs:433`), `El::on_focus_group_move` (`el/focus/group.rs:141`), `rune::FocusGroupAxis` / `rune::FocusGroupMove` (`crates/rune/src/lib.rs:347-348`), `El::role("radiogroup")` (`el/a11y/roles/catalog.rs:141`).

---

## 3. [Critical] Keyboard focus is lost or misdirected on Escape, Composer Send/Cancel, Merge confirmation, Undo, and Sidebar toggle

**Locations**
- `src/main.rs:193-201` (`merge`), `src/main.rs:203-212` (`compose`), `src/main.rs:218-232` (`send`), `src/main.rs:234-245` (`undo`), `src/main.rs:270-280` (`on_key` `Escape`)
- `src/view.rs:34-38` (unkeyed `sidebar` / right-pane sibling shift)
- `src/view.rs:260-264` (`confirming` buttons), `src/view.rs:461-472` (`composer` cancel/send)

**How to reproduce**
1. **Composer `Escape` requires two presses and drops focus**: Focus `request`, press `Space` (or press `r`) → focus enters `composer/.../note/.../input`. Press `Escape` once → Rune's text input consumes `Escape` to blur the field (`focused = None`), while `composing` stays `true`. The user must press `Escape` a second time to close the composer, leaving `focused = None`.
2. **Composer `Cancel` and `Send` dump focus onto `mode-sides`**: Open composer (`r`), then either press `Space` on `cancel`, press `Space` on `send`, or submit with `Ctrl+Enter` from the textarea. Because `composer` unmounts and `top_bar` removes `request`/`merge` (for `Status::Agent`), focus rescue lands on `#0/#1/#0/#0/#1/#1/detail-482/page-482/#4/#0/mode-sides` (the "Side by side" radio button).
3. **Merge confirmation keeps focus on the destructive button**: Focus `merge` on `#482` (2 open findings) and press `Space`. `confirming` becomes `true`, `cancel-merge` mounts, and `"Merge"` morphs into `"Merge anyway"` under the same key `"merge"`, keeping focus on `"Merge anyway"` so a repeated/accidental `Space` immediately merges a PR with findings.
4. **Undo leaves focus stranded**: Pressing `Space` on `undo` (or `z`) restores the PR, unmounts `toast`, and lets rescue jump to `merge` instead of the restored PR or a predictable anchor, with no screen-reader confirmation.
5. **Toggling sidebar (`[` or `toggle-side`) shifts element identity**: `body` conditionally inserts `sidebar(s, &t)` before the unkeyed right pane (`src/view.rs:34-38`), emitting 3 `rune: unkeyed sibling shift under "#0"` warnings and reassigning every unkeyed child path.

**Fix (pinned Rune APIs)**
1. Handle `Escape` on `composer` via `.on_key_preview(...)` (runs capture-phase *before* the focused text input consumes `Escape`), closing the composer and returning focus to `request`, and attach `.focus_return("request")` on `composer`:
   ```rust
   col().key("composer")
       .focus_return("request")
       .on_key_preview(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
           if ev.key == Key::Escape {
               s.composing = false;
               tx.focus_when_shown("request", true);
               return true;
           }
           false
       })
   ```
2. Pass `tx: &mut Tx` into `merge`, `send`, `undo`, and `cancel` handlers:
   - Entering `confirming`: `tx.focus_when_shown("cancel-merge", true);` (safe default) and `tx.announce(format!("Confirm merge with {} open?", what), LiveRegion::Assertive);`.
   - After `send` or `merge`: focus the newly active PR row or `undo` (`tx.focus_when_shown("undo", true)` or `tx.focus_when_shown(&format!("pr-{}", self.pr().id), true)`) and call `tx.announce(said, LiveRegion::Polite)`.
   - After `undo`: `tx.focus_when_shown(&format!("pr-{}", self.pr().id), true)` and `tx.announce(format!("Restored #{}", self.pr().id), LiveRegion::Polite)`.
   - In `compose`: change `tx.focus_when_shown_in("note", "input", false)` (`src/main.rs:211`) to `true` when opened via keyboard (`tx.focus_visible()`).
3. Key both dynamic siblings in `view()` (`src/view.rs:34-38`): `sidebar(s, &t).key("sidebar")` and `row().key("workspace")...`.

*Cited Rune APIs (`550ca64`)*: `El::on_key_preview` (`crates/rune-el/src/el/focus.rs:305`), `El::focus_return` (`focus.rs:659`), `Tx::focus_when_shown` (`el/tx/focus.rs:89`), `Tx::focus_visible` (`el/tx/focus.rs:153`), `Tx::announce` (`el/tx/window.rs:323`), `rune::LiveRegion` (`crates/rune/src/lib.rs:353`).

---

## 4. [Critical] Severe clipping and text overlap at `960x600` (both default and with sidebar toggled open)

**Locations**
- `src/evidence.rs:348-358` (`behavior` After lane annotations)
- `src/evidence.rs:53-62` (`callout` unscaled chip offset on narrow captures)
- `src/view.rs:248-271` (`top_bar` in `confirm` mode)
- `src/view.rs:274-292` (`meta` single non-wrapping row)
- `src/view.rs:344-366` (`evidence_panel` tab/radio row)
- `src/evidence.rs:254-258, 274-308` (`chart` X-axis labels and `metrics` fixed-width columns)

**How to reproduce**
1. **Sidebar closed (default `960x600`, `detail_w = 628`, `inner = 564`)**:
   - `cargo run -- --scene webhooks --snap out.png --size 960x600 --theme light` and scroll down `detail-320`: in the **After** lane, the red pin `1` (`Accepted again, so the customer is charged twice`, right-aligned to `x(42)`) collides directly over the `"s"` of `"Accepted at 12 s"`.
   - `cargo run -- --snap out.png --size 960x600 --theme light`: at `k = 564/880 = 0.64`, fixed `ly = y - 33.0` (`src/evidence.rs:54`) places callout chip `1` directly over the `Nov 28 / Unpaid / $430.00` invoice row.
2. **Sidebar toggled open at `960x600`** (press `[` or click `toggle-side`; `detail_w = 420`, `inner = 356`):
   - `--scene confirm`: `top_bar` clips `cancel-merge` (`rect=[889.0, 18.0, 94.2, 28.0]`, right `983.2 > 960`) and pushes `merge` (`"Merge anyway"`, `rect=[991.2, 18.0, 133.5, 28.0]`, right `1124.7`) completely off-screen; `meta` clips `"E2E 14 of 14"` to `"E2E 14 of 1"`.
   - `--scene agent` (`#493`, tab 0): `mode-sides` overflows to `right = 1002.2 > 960`.
   - `--scene sessions` (scrolled to metrics): fixed columns (`bars` + `78` + `12` + `78` + `74` + `60` gap = `394.6 > 356`) crush all three metric names to `0 px` width, overlap pin `1` with the bar, clip `"18× less"` / `"to zero"` to `"18× les"` / `"to zer"`, and collide chart X-axis ticks `"1,000"` and `"1,200 requests/s"`.

**Fix (pinned Rune APIs)**
1. Below `w < 1180.0`, render the toggled-open sidebar as an overlay drawer using `el().absolute(0.0, 0.0)` with `.modal(true, |s: &mut App| s.sidebar = Some(false))` so `detail_w` never shrinks below `628 px`.
2. In `behavior` (`src/evidence.rs:348-358`), place the duplicate-delivery finding row below `"Accepted at 12 s"` (`yr + 36.0` with `h = 172.0` when `w < 680.0`) instead of sharing `yr + 17.0`.
3. In `callout` (`src/evidence.rs:51-54`), pass `labels = w >= 660.0` (falling back to the existing compact corner badge when narrow) or scale the vertical offset by `k`.
4. Add `.flex_wrap()` on `meta` (`src/view.rs:280`), `evidence_panel` tabs row (`src/view.rs:344`), and `top_bar` confirm controls (or hide the repo breadcrumb when `w < 540.0` in confirm mode).
5. In `metrics` (`src/evidence.rs:274`), omit the inline `bars` column when `w < 520.0` (giving `name` ≥200 px) and thin/abbreviate chart X-axis ticks when `pw < 340.0`.

*Cited Rune APIs (`550ca64`)*: `El::flex_wrap` (`crates/rune-el/src/el/layout/spacing.rs:43`), `El::modal` (`el/focus/modal.rs:71`), `El::absolute` (`el/layout/place.rs:388`).

---

## 5. [High] Text contrast fails WCAG AA (4.5:1) across multiple token pairs in both dark and light themes

**Locations**
- `src/theme.rs:35-77` (`text_3` in dark and light; `red` in light)
- `src/ui.rs:26` (`keycap` on primary button: `t.on_button.alpha(0.55)`)
- `src/evidence.rs:14-18` (inactive `pin`: `t.red.mix(t.panel, 0.25)` with `Color::WHITE` in light)
- `src/view.rs:334` (`f.place` using `t.text_3` on `t.red_soft`)

**How to reproduce**
Run `rt.a11y_audit_with(&A11yAuditOptions::default().enable(A11yAuditRule::LowTextContrast))` in both themes (`Env::new(true, 1.0)` and `Env::new(false, 1.0)`). Every text style in `src/theme.rs:90-98` except `TITLE` (22 pt) is normal text (`11.5–14.5 pt`), requiring **≥ 4.5:1** under WCAG 2.1 SC 1.4.3.

### Measured WCAG AA Contrast Matrix (all text token pairs used in `src/theme.rs`, `ui.rs`, `view.rs`, `evidence.rs`)

Computed in linear sRGB matching `rune-core::Color` and `rune-runtime-a11y/src/a11y/audit/contrast.rs`:

| Foreground → Background | Used in | Dark ratio | Dark AA | Light ratio | Light AA |
|---|---|---:|:---:|---:|:---:|
| `text` on `ground` | sidebar brand | 18.26:1 | PASS | 16.02:1 | PASS |
| `text` on `panel` | titles, body, header, metrics | 17.45:1 | PASS | 17.77:1 | PASS |
| `text` on `raised` | secondary button, composer, lanes | 16.59:1 | PASS | 17.03:1 | PASS |
| `text` on `popover` | toast message | 15.44:1 | PASS | 17.77:1 | PASS |
| `text` on `active` | selected sidebar/list/tab | 14.96:1 | PASS | 15.06:1 | PASS |
| `text` on `hover` | hovered list row | 16.28:1 | PASS | 16.31:1 | PASS |
| `text` on `red_soft` (over `panel`) | selected/hovered finding title & diff note | 10.44:1 | PASS | 16.50:1 | PASS |
| `text_2` on `ground` | inactive sidebar items | 8.25:1 | PASS | 5.78:1 | PASS |
| `text_2` on `panel` | list summary, meta, prompt, results | 7.89:1 | PASS | 6.41:1 | PASS |
| `text_2` on `raised` | `no_capture` body, behavior labels | 7.50:1 | PASS | 6.14:1 | PASS |
| `text_2` on `active` | selected list summary, tab hover | 6.76:1 | PASS | 5.43:1 | PASS |
| `text_2` on `hover` | hovered list summary | 7.36:1 | PASS | 5.88:1 | PASS |
| `text_3` on `ground` | sidebar counts, `"Repositories"`, footer | 4.90:1 | PASS | **4.29:1** | **FAIL** |
| `text_3` on `panel` | group headers, age, chart ticks, places | 4.68:1 | PASS | 4.76:1 | PASS |
| `text_3` on `raised` | secondary keycap, unchecked composer item | **4.45:1** | **FAIL** | 4.56:1 | PASS |
| `text_3` on `active` | selected sidebar count / row age / btn hover | **4.01:1** | **FAIL** | **4.03:1** | **FAIL** |
| `text_3` on `hover` | hovered list row age | **4.37:1** | **FAIL** | **4.37:1** | **FAIL** |
| `text_3` on `red_soft` (over `panel`) | selected/hovered finding file path | **2.80:1** | **FAIL** | **4.42:1** | **FAIL** |
| `red` on `panel` | failed check, flagged metric delta | 6.16:1 | PASS | 4.88:1 | PASS |
| `red` on `raised` | behavior duplicate-delivery label | 5.86:1 | PASS | 4.68:1 | PASS |
| `red` on `active` | active tab finding count badge | 5.28:1 | PASS | **4.14:1** | **FAIL** |
| `green` on `panel` | chart `"After"` value, improved metric | 7.80:1 | PASS | 5.13:1 | PASS |
| `on_button` on `button` | primary button label | 15.82:1 | PASS | 17.04:1 | PASS |
| `on_button` on `button_hover` | primary button hover label | 19.05:1 | PASS | 12.27:1 | PASS |
| `on_button.alpha(0.55)` on `button` | primary button shortcut keycap | **2.06:1** | **FAIL** | 9.82:1 | PASS |
| `on_button.alpha(0.55)` on `button_hover` | primary button hover keycap | **2.09:1** | **FAIL** | 7.20:1 | PASS |
| pin fg (`0x240806` / `WHITE`) on `red` | active finding pin number | 6.11:1 | PASS | 4.88:1 | PASS |
| pin fg on `red.mix(panel, 0.25)` | inactive finding pin number | 4.83:1 | PASS | **2.48:1** | **FAIL** |

**Fix (pinned Rune APIs)**
1. In `src/theme.rs`:
   - Dark `text_3`: `c(0x7a7e87)` → `c(0x8b909a)` (`5.65:1` on `raised`, `5.10:1` on `active`, `5.54:1` on `hover`, `5.95:1` on `panel`).
   - Light `text_3`: `c(0x6f737b)` → `c(0x61656d)` (`5.27:1` on `ground`, `4.96:1` on `active`, `5.37:1` on `hover`, `5.43:1` on `red_soft`).
   - Light `red`: `c(0xcf3a31)` → `c(0xc43129)` (`4.66:1` on `active`, `5.50:1` on `panel`, `5.27:1` on `raised`).
2. In `src/view.rs:334`: color `f.place` with `if on { t.text_2 } else { t.text_3 }` (`4.72:1` on dark `red_soft`, `5.95:1` on light `red_soft`).
3. In `src/ui.rs:26`: replace `t.on_button.alpha(0.55)` with an opaque muted token when `on_primary && t.dark` (e.g. `Color::srgb(0x52555c)` → `6.20:1` on `button`, `7.47:1` on `button_hover`).
4. In `src/evidence.rs:14-18`: for inactive pins in light mode, use `t.red_soft` fill with `t.red` (`0xc43129`) text (`5.09:1`) instead of `Color::WHITE` on `red.mix(panel, 0.25)` (`2.48:1`).

*Cited Rune APIs (`550ca64`)*: `rune::Color::srgb` (`crates/rune-core/src/color.rs:309`), `Runtime::a11y_audit_with` / `rune::A11yAuditRule::LowTextContrast` (`crates/rune-runtime/src/runtime/api/a11y.rs:131`, `crates/rune-runtime-a11y/src/a11y/audit/contrast.rs`).

---

## 6. [High] Focus ring fails WCAG 1.4.11 contrast, ignores in-app theme switching, and is missing on the composer text field

**Locations**
- `src/view.rs:15-17` (`view` never sets `cx.focus_ring(...)`)
- `src/view.rs:446, 456` (`TextArea::new(&s.note).plain()` inside `el().key("note")` with no focus ring)

**How to reproduce**
1. Run `cargo run -- --snap focus_light.png --size 1440x900 --theme light` with `Tab` pressed to focus `request` (or inspect `SystemAccent::DEFAULT` in `crates/rune-core/src/system_prefs.rs:24-39`). Rune's default ring uses `system_accent.focus(env.system_dark)` (50% alpha `#007AFF` light / `#0A84FF` dark) at `offset: 0.0`.
   - Measured contrast (linear compositing): **1.60:1** on light `panel` (`#ffffff`), **1.57:1** on light `ground`, **1.59:1** on light `raised`, **2.74:1** on dark `active`, and **1.50:1** against the dark primary button (`#e9eaec`) — all below WCAG 2.1 SC 1.4.11's **3.0:1** threshold for UI focus indicators.
2. Click `theme` ("Switch theme") to toggle `s.dark`: because `default_focus_ring()` reads `self.env.system_dark` (`crates/rune-runtime/src/runtime/input/focus/query/ring.rs:194`), the ring keeps the OS polarity instead of matching `t.dark`.
3. Press `r` to open the composer: `TextArea::plain()` disables its own focus outline (`crates/rune-kit-core/src/controls/time_field/mod.rs:233`, shared plain-field convention) and the wrapping `el().key("note")` (`src/view.rs:456`) defines no `.focus_within_ring(...)`, leaving only a thin caret with zero focus border.

**Fix (pinned Rune APIs)**
1. In `view()` (`src/view.rs:17`), declare an opaque, theme-matched focus ring with a `2.0 pt` offset so it separates cleanly from filled primary buttons in both light and dark modes:
   ```rust
   let ring = if dark { Color::srgb(0x5aa7ff) } else { Color::srgb(0x0060df) };
   // Light: 5.62:1 on panel, 4.76:1 on active; Dark: 7.62:1 on panel, 6.54:1 on active
   cx.focus_ring(2.0, 2.0, ring);
   ```
   (Or use `t.text` for a strictly neutral monochrome ring: `17.77:1` light / `17.45:1` dark.)
2. On the composer wrapper `el().key("note")` (`src/view.rs:456`), add `.focus_within_ring(2.0, 1.0, ring)` so keyboard and pointer focus on the text area is unmistakable.

*Cited Rune APIs (`550ca64`)*: `Cx::focus_ring` (`crates/rune-el/src/runtime/cx.rs:428`), `El::focus_within_ring` (`crates/rune-el/src/el/focus/ring.rs:52`).

---

## 7. [High] Charts, behavior timelines, and before/after captures lack text equivalents, while decorative canvases emit unnamed `image` nodes

**Locations**
- `src/evidence.rs:212-272` (`chart` canvas and axis ticks)
- `src/evidence.rs:313-370` (`behavior` timeline canvas)
- `src/evidence.rs:78-137` (`interface` before/after captures)
- `src/ui.rs:8-22` (`icon()` and `status()` canvases)

**How to reproduce**
1. Run `--scene bundle --tree trees/bundle.json` and inspect `key: "chart"`: it exposes `role: "group"` containing raw tick strings (`"0"`, `"60"`, `"120"`, `"180"`, `"100"`, …) and an unnamed `role: "image"` (`canvas(grid)`), with no summary of the curve, peak/endpoint comparison, or budget target.
2. Run `--scene webhooks --tree trees/webhooks.json`: both `behavior` lanes emit unnamed `role: "image"` canvases with disconnected fragment labels (`"Send"`, `"Gives up at 10 s"`, `"Retry"`, `"Gives up"`).
3. Run `rt.a11y_audit()` on the default scene: emits **8 `A11yAuditRule::UnnamedImage` issues** (`ui::icon`, `ui::status`, and capture/chart canvases).

**Fix (pinned Rune APIs)**
1. Mark purely decorative icons/status dots/chart canvases with `.a11y_hidden()` in `ui::icon` (`src/ui.rs:9`), `ui::status` (`src/ui.rs:21`), and `canvas(grid)` / `canvas(g)` (`src/evidence.rs:251, 360`) where adjacent text already conveys the meaning.
2. Wrap `chart` (`src/evidence.rs:220`) as a labelled figure whose raw axis/grid children are `.a11y_hidden()`:
   ```rust
   let summary = format!(
       "{}. Before: {} to {} {}. After: {} to {} {}.{}",
       p.title,
       number(p.before[0]), number(p.before[n - 1]), p.unit,
       number(p.after[0]), number(p.after[n - 1]), p.unit,
       p.budget.map_or(String::new(), |b| format!(" Target: {}.", with_unit(b, p.unit))),
   );
   el().key("chart").role("figure").label(p.title).description(summary)
   ```
3. Give each `behavior` lane (`src/evidence.rs:321`) `.role("figure").label(if after { "After: retried after 30 s" } else { "Before: no retry" }).description(...)` summarizing the 10 s sender timeout vs 12 s receiver acceptance and duplicate charge.
4. Give `interface` (`src/evidence.rs:78-137`) `.role("figure").label("Before and after interface capture")` and `.description(...)` summarizing the capture's `marks(c)` labels (and hide internal simulated UI text inside `capture::draw` with `.a11y_hidden()` so screen readers don't read fake sample invoice tables as live app controls).

*Cited Rune APIs (`550ca64`)*: `El::a11y_hidden` (`crates/rune-el/src/el/a11y/properties.rs:212`), `El::role("figure")` (`el/a11y/roles/catalog.rs:159`), `El::label` (`properties.rs:24`), `El::description` (`properties.rs:38`).

---

## 8. [High] List rows, sidebar navigation, findings, and tab panels use wrong ARIA roles and states

**Locations**
- `src/view.rs:138, 155-159` (PR list container and `list_row`)
- `src/view.rs:42-46` (`sidebar` filter items)
- `src/view.rs:321-325` (`findings` rows)
- `src/view.rs:344-376` (`evidence_panel` tabs and body)

**How to reproduce**
Inspect `--tree trees/default.json`:
- Every PR row (`pr-482`, `pr-317`, …) appears as `role: "button"` with `states: ["checked"]` / `["unchecked"]` inside a bare `scroll-view`. Screen readers announce PRs as toggle buttons/checkboxes rather than selectable list options.
- Sidebar views (`nav-all`, `nav-Needs decision`, …) and findings (`finding-0`, `finding-1`) likewise announce as `button` + `checked`/`unchecked`.
- Evidence tabs (`tab-0`, `tab-1`) correctly expose `role: "tab"` and `selected`/`unselected`, but lack a `controls` link to a `role: "tabpanel"` container.

**Fix (pinned Rune APIs)**
1. Give the PR list `rows` container (`src/view.rs:124`) `.role("listbox").label(title)` and each `list_row` (`src/view.rs:155`) `.role("option").checked(on).position_in_set(pos + 1, v.len())` (in Rune, `El::checked(on)` on `"option"` maps to `selected`/`unselected` in AccessKit and `aria-selected`, per `crates/rune-el/src/el/a11y/properties.rs:78-80`).
2. Wrap `sidebar` (`src/view.rs:63`) in `.role("navigation").label("Views")`. On the mutually exclusive status filter items (`Inbox`, `Needs decision`, `Ready to merge`, `With the agent`), replace `.checked(on)` with `if on { e = e.current(rune::Current::Page); }` (keeping `.checked(on)` only on the toggleable repository filter buttons `harbor-web` / `harbor-api`, where pressed state is semantically accurate).
3. Wrap `findings` (`src/view.rs:317`) in `.role("listbox").label("Findings")` with `.role("option").checked(on).position_in_set(i + 1, n)` on each finding row.
4. On `ui::tab` (`src/ui.rs:66`), add `.controls("evidence-body")`, and wrap `body` in `evidence_panel` (`src/view.rs:375`) with `el().key("evidence-body").role("tabpanel").labelled_by(format!("tab-{}", s.tab)).child(body)`.

*Cited Rune APIs (`550ca64`)*: `El::role("listbox" | "option" | "navigation" | "tabpanel")` (`crates/rune-el/src/a11y/roles/catalog.rs:119,121,151,168`), `El::checked` (`el/a11y/properties.rs:78`), `El::current` / `rune::Current::Page` (`properties.rs:176`, `crates/rune/src/lib.rs:343`), `El::position_in_set` (`properties.rs:231`), `El::controls` (`properties.rs:191`), `El::labelled_by` (`properties.rs:49`).

---

## 9. [High] Disabled "Send" button stays focusable and reports as enabled to assistive technology

**Locations**
- `src/view.rs:444-445` (`composer` `send` button)

**How to reproduce**
1. Open a Ready PR (`#322`, 0 findings) or untick all finding checkboxes on `#482` and press `r` to open the composer (`s.can_send() == false`).
2. `send` is styled with `.opacity(0.4)` and has no `.on_press(...)`, but keeps `.focusable(true)` from `ui::button` (`src/ui.rs:34`) and omits `.disabled(true)` / `.aria_disabled(true)`.
3. In tests: `tx.focus("send", true)` focuses `#0/#1/#0/#0/#1/composer/#0/#1/send`, and `rt.accessibility_json()` reports `send` with `role: "button"` and no `disabled` state. Pressing `Space`/`Enter` silently does nothing.

**Fix (pinned Rune APIs)**
In `src/view.rs:445`, set `.disabled(true)` (removes from Tab order and exposes disabled state to AT) or `.aria_disabled(true)` (keeps discoverable in Tab order while announcing unavailable state):
```rust
let send = if s.can_send() {
    send.on_press(|s: &mut App, tx: &mut Tx| s.send(tx))
} else {
    send.disabled(true).opacity(0.4)
};
```

*Cited Rune APIs (`550ca64`)*: `El::disabled` (`crates/rune-el/src/el/a11y/properties.rs:460`), `El::aria_disabled` (`properties.rs:94`).

---

## 10. [Medium] Accessible labels omit visible counts, ages, file locations, and shortcuts (`LabelInNameMismatch` across 22 controls)

**Locations**
- `src/ui.rs:25-27, 33, 51-62, 70` (`keycap`, `button`, `icon_button`, `tab`)
- `src/view.rs:44, 113-122, 157, 323` (`sidebar` items, `theme`, `toggle-side`, `list_row`, `findings`)
- `src/evidence.rs:39` (`chip-{id}`)

**How to reproduce**
1. Run `rt.a11y_audit()` on the default scene: emits **22 `A11yAuditRule::LabelInNameMismatch` warnings** (WCAG 2.1 SC 2.5.3 Label in Name) because explicit `.label(...)` omits visible child text:
   - `nav-all`: label `"Inbox"` vs visible `"Inbox 7"`
   - `pr-482`: label omits age `"12m"` and status (`Needs decision` / `Ready` / `Agent`)
   - `request` / `merge`: label `"Request changes"` / `"Merge"` vs visible `"Request changes R"` / `"Merge M"`
   - `finding-0`: label omits pin `"1"` and file `"api/invoices/export.ts:12"`
   - `tab-0`: label `"Interface"` vs visible `"Interface 2"`
2. `theme` (`src/view.rs:113`) always announces `"Switch theme"` regardless of current theme, and `toggle-side` (`src/view.rs:119`) never exposes whether the sidebar is expanded or collapsed.

**Fix (pinned Rune APIs)**
1. In `ui::button` (`src/ui.rs:29-48`): mark `keycap(...)` with `.a11y_hidden()` and expose the shortcut via `.shortcut_hint(k)` on the button itself (so voice-control and screen readers get clean names plus structured shortcut metadata).
2. On `sidebar` items (`src/view.rs:44`) and `ui::tab` (`src/ui.rs:70`): hide the numeric badge text with `.a11y_hidden()` and include the count in `.label(...)` or `.description(...)` (e.g. `format!("{label}, {n}")` / `format!("{label}, {n} findings")`).
3. On `list_row` (`src/view.rs:157`): include status and age in `.description(format!("{}, {} ago", status_word, p.age))` and mark visual-only age/status children `.a11y_hidden()`, or include them in `.label(...)`.
4. On `findings` (`src/view.rs:323`) and `chip-*` (`src/evidence.rs:39`): mark the numbered pin badge `.a11y_hidden()`, put `f.place` in `.description(f.place)` (with `.a11y_hidden()` on the visual text or included in `.label(...)`).
5. On `theme` (`src/view.rs:113`): use `if t.dark { "Switch to light theme" } else { "Switch to dark theme" }`; on `toggle-side` (`src/view.rs:119`): add `.expanded(s.sidebar_shown.get())` and `.controls("sidebar")`.

*Cited Rune APIs (`550ca64`)*: `El::shortcut_hint` (`crates/rune-el/src/el/a11y/actions.rs:10`), `El::a11y_hidden` (`el/a11y/properties.rs:212`), `El::description` (`properties.rs:38`), `El::expanded` (`properties.rs:274`), `El::controls` (`properties.rs:191`).

---

## 11. [Medium] Missing landmarks, headings, and live-region announcements

**Locations**
- `src/view.rs:34-38, 63, 104, 182, 197, 229, 259, 396`

**How to reproduce**
Inspect `--tree trees/default.json`, `confirm.json`, and `merged.json`:
- Zero landmark roles (`navigation`, `main`, `region`) exist in the tree; Rune's `F6` / `Shift+F6` landmark cycling (`crates/rune-runtime/src/runtime/input/focus/keys.rs:382`) has no regions to cycle between.
- Zero `heading` nodes exist: PR title (`src/view.rs:197`), `"What you asked, what you got"` (`src/view.rs:396`), `"Repositories"` (`src/view.rs:82`), and list group headers (`src/view.rs:135`) all emit plain `role: "label"`.
- `toast` (`src/view.rs:229`) and the `"Merge with N findings open?"` confirmation banner (`src/view.rs:261`) have no `role("status")` / `role("alert")` or `live_region`, so screen-reader users get no spoken confirmation after merging, sending, or undoing.

**Fix (pinned Rune APIs)**
1. Add landmarks with `F6` entry targets:
   - `sidebar`: `.role("navigation").label("Views")`
   - `list` column (`src/view.rs:141`): `.role("region").label("Pull requests")` with `.landmark_entry()` on the PR listbox
   - `detail` column (`src/view.rs:215`): `.role("main").label(p.title)` with `.landmark_entry()` on `top_bar`'s primary action
2. Add heading semantics:
   - PR title (`src/view.rs:197`): `.role("heading").level(1)`
   - `"What you asked, what you got"` (`src/view.rs:396`), list group headers (`src/view.rs:135`), `"Repositories"` (`src/view.rs:82`): `.role("heading").level(2)`
3. Add `.role("status").live_region(LiveRegion::Polite)` to `toast` (`src/view.rs:231`) and `.role("alert")` to the confirmation prompt text (`src/view.rs:261`).

*Cited Rune APIs (`550ca64`)*: `El::role("navigation" | "region" | "main" | "heading" | "status" | "alert")` (`crates/rune-el/src/a11y/roles/catalog.rs:124-151`), `El::level` (`el/a11y/properties.rs:269`), `El::live_region` (`properties.rs:225`), `El::landmark_entry` (`el/focus.rs:703`), `rune::LiveRegion` (`crates/rune/src/lib.rs:353`).

---

## 12. [Medium] Ultrawide (`2560x1440`) layout detaches top-bar actions and undo toast ~490 px from the centered content column

**Locations**
- `src/view.rs:192, 229-245, 248-271` (`detail`, `toast`, `top_bar`)

**How to reproduce**
Run:
```bash
cargo run -- --snap default_2560.png --size 2560x1440 --theme dark
cargo run -- --scene merged --snap merged_2560.png --size 2560x1440 --theme dark
```
At `2560x1440`, `detail_w = 2020 px` while `page` is capped at `inner = 1040 px` centered inside `scroll` (leaving ~490 px margins on each side). However, `top_bar` spans the full `2020 px`, pushing `harbor-web > #482` to `x ≈ 550` and `Request changes` / `Merge` to `x ≈ 2350–2550` (~490 px right of the PR content and ~1700 px from the breadcrumb). Likewise, `toast` (`pin(None, None, Some(20.0), Some(20.0))`) anchors to the far bottom-right corner (`x ≈ 2320`), outside the viewport of screen-magnifier users reading the centered column.

**Fix (pinned Rune APIs)**
1. Match `composer`'s alignment pattern (`src/view.rs:467-472`) inside `top_bar` (`src/view.rs:248`) by wrapping its contents in a centered `row().w(inner)` inside the full-width `border_sides` bar:
   ```rust
   row().w_full().h(48.0).justify_center().items_center()
       .border_sides([0.0, 0.0, 1.0, 0.0], t.line)
       .child(row().w(inner).gap(8.0).items_center() /* breadcrumb + spacer + buttons */)
   ```
2. Center `toast` (`src/view.rs:231`) horizontally at the bottom of `detail` using `pin(Some(0.0), None, Some(0.0), Some(20.0)).justify_center()`, keeping Undo directly below the reading column at both `960x600` and `2560x1440`.

*Cited Rune APIs (`550ca64`)*: `El::pin(left, top, right, bottom)` (`crates/rune-el/src/el/layout/place.rs:409`), `El::justify_center` (`el/layout/spacing.rs:91`).
