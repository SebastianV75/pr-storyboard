# Twoup design

## Direction

Twoup looks and works like the desktop tools its users already have open: a sidebar with everything that needs them, one panel with what is open, and the same few keys everywhere. Two things come before the rest. The captures are the proof of the work, so they are the first thing seen and the largest. And everything there is to decide is in sight at once.

Twoup is a focused review tool for developers to inspect evidence from agent-written pull requests and decide what to do. Its brand should feel like precise review software, not a generic AI product or a marketing dashboard.

## Visual system

- Keep the interface neutral, with dark and light themes. Dark anchors: `#0A0A0A` ground, `#121212` panel, `#1C1C1B` raised surface, `#F2F2EF` text. Light anchors: `#F2F2EF` ground, `#FFFFFF` panel, `#F5F5F2` raised surface, `#171817` text.
- Amber `#FFB020` is the signature seam between before and after. Use it only where a before meets an after: the comparison and its handle, and the line in the pictures of the list. It never marks a selection, a warning or a button.
- Keep semantic red for problems (`#F2655C`) and green for improvements (`#58B884`). Do not use either as general decoration.
- Keep Inter for readable interface text and IBM Plex Mono for repository names, measurements, and compact labels. The number of a pull request is Inter Medium with tabular figures, so it stands out from the repository next to it. Inter Tight may be used for large display copy where bundled and available.
- Preserve the existing two-panel icon. The amber seam can inform the slider, but should not add ornamental marks to the icon.

## Composition

Everything in the window is two sides and what is between them.

- The page of a pull request starts with what was asked. With findings, it starts as a before and after: what was asked on the left, what came back on the right. In a small window they stack, in that order. Without findings, the evidence itself is what came back.
- The evidence is the largest thing in the window. In the window the app opens with, all of a capture is in sight without scrolling. What goes above it earns its line.
- Never guess which capture is from before. What a page published on GitHub doesn't say clearly is shown as a capture alone, with no seam, and what is from an earlier commit says so next to its name.
- Nothing opens empty. Without captures or measurements, the page starts on the checks if they fail, and on the code if they don't.
- The sidebar is the list. It sits on the ground, and what is open is the one panel over it. What is to be decided goes first; what waits is folded under it, with its count always in sight. Repositories are a menu, not a column of their own.
- Every row is three lines: its number, its repository and how old it is; what it is; and the one reason it needs you. The number comes first, in full contrast and never cut, because it is what a pull request is looked for by. The name of the repository gives way. The reason is the most pressing fact, never a list of them, and never a guess: what can't be known isn't said.
- A pull request whose paths are about sign-in and permissions, the database, payments or infrastructure says so on the first line, between the repository and the age: `Auth`, `Database`, `Payments` or `Infra`, with `+1` for each other one. It is the same outlined label as `Sample`: no red, because it is not a fault, and no amber. With no zone to name and not all paths read it says that instead, and a zone keeps its label while the page says what was left unread; it says nothing when all were read and none matched. No words or checkmark ever say that a pull request is safe: paths don't tell that. The label changes no order, group or button. Before GitHub has given the list once, nothing is said, so one kept by an older version doesn't fill it with `Files not read`.
- A row with captures ends in a small before and after, cut around the part that changed. A row without them has nothing there. Code and measurements are not drawn, because the drawing would pass for a capture.
- No dead ends. Whatever stops the window says what happened, what to do about it, and offers that as a button in the same place: sign in, try again, see why a check failed. Trying again always answers, even with the same words. The amber stays out of it.
- Controls give way before evidence does: in a small window they become icons on the line of the tabs.

## Where the values are

This file says what each thing is for. The values themselves are in the code, and new work uses their names.

| | App | Website |
| --- | --- | --- |
| Colors | `src/theme.rs`, `theme(dark)` | `site/src/styles/tokens.css` |
| Type | `src/theme.rs`: `TITLE`, `LEAD`, `HEAD`, `BODY`, `MEDIUM`, `SMALL`, `NUMBER`, `MONO` | The `type-*` utilities in `tokens.css` |
| Pieces | `src/ui.rs`: `button`, `icon_button`, `tab`, `menu`, `option`, `switch`, `keycap` | `site/src/components/` |
| Direction of the page | This file | [LANDING.md](LANDING.md) |

- One filled button per view, for the decision that comes next. It is neutral, never amber, red or green, and it shows its key if it has one.
- Surfaces go up by color: ground, panel, raised, popover. Shadows don't make hierarchy.
- In the app, motion is short, a third of a second at most, and shows where something went. The curves are `OUT` and `IN_OUT` in `src/ui.rs`. What leaves, leaves at once.
- The app has to work at 960 × 600, its smallest window. The website, from 320 px wide.

## Before adding a screen or a section

1. Say what the person decides there, and which evidence they need for it. That evidence is the largest thing.
2. Look for the piece in the table above before making one.
3. Ask whether the screen could belong to any other tool. If it could, the evidence is missing or too small. The answer is never a new color or an ornament.
4. Look at it in dark and light, with a long title, with nothing to show and with an error.

## Voice

Use direct, compact language for developers. Lead with evidence and the decision it supports. Current direction: **“Two captures. One decision.”** A product headline can say: **“Your agents ship fast. Twoup shows you what they shipped.”** Avoid “AI-powered”, and hype. Say plainly what goes to GitHub and what stays on this machine, and never suggest that a merge can be undone after it is sent. News about the app itself stays in one row under the list, and nothing installs or restarts until someone asks.

## Avoid

Generic SaaS dashboards, gradients, robot imagery, sparkle motifs, decorative terminal chrome, and green or purple as broad brand colors.

This direction is approved as a starting point for the 2:00 AM and 5:00 AM routines. Refine it with Sebastian before treating it as final.
