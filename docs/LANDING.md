# Landing page direction

Proposed, waiting for Sebastian's choice. It covers `site/` and builds on [DESIGN.md](DESIGN.md), which still decides colors, voice and the amber seam.

## Idea: one line

The whole page is a comparison, and one amber line runs through it. On the left is what you had, on the right is what Twoup shows you. As you scroll, the line moves from one comparison to the next, and you can grab it at any time.

A visitor should be able to say after five seconds: "it is a desktop app that shows me what my agents' pull requests really did".

## Rules for every section

- **The comparison is the section.** Copy introduces it in a few words. If a sentence describes something the stage already shows, cut the sentence.
- **Paired headings.** One heading in two halves, one on each side of the line: the left in `--soft`, the right in `--foreground`. In the markup it is a single `h1` or `h2` that reads well as one text.
- **Full width.** Stages touch both edges of the window, without cards, shadows or rounded corners. Sections are separated by space, not by rules.
- **Amber is the line and its handle.** Nothing else on the page is amber.
- **Real content only.** Captures and code come from the app's sample pull requests (`src/capture.rs`, `src/data.rs`) and the README. Say that they are samples. No testimonials, logos, usage figures or features that do not exist. There are no downloads until `release` is set in `site/src/config.ts`.
- **Type.** Inter 600, letter spacing -0.045em, line height 0.98. Paired headings are `clamp(44px, 5.4vw, 84px)`, and 39px up to 900px wide. Body is 16 or 17px. IBM Plex Mono is only for code, commands and repository names.

## Sections

"Rest" is where the line stops in that section, as a percentage of the window's width.

| # | Section | Rest | Left of the line | Right of the line |
| --- | --- | --- | --- | --- |
| 1 | Hero | 50% | "Your agents ship fast." The diff of the sample PR #482 | "Twoup shows you what they shipped." The page that diff produces |
| 2 | Look | 62% | "Before your agent touched it." The capture before | "After." The capture after, with what changed outlined |
| 3 | Answer | 44% | "You answer once." The request, then revision 1 of the file | "Your agent comes back with it fixed." What the agent reads, then revision 2 |
| 4 | Queue | 38% | "A list of pull requests." Titles only | "What needs you, and why." The same PRs, sorted, each with its reason |
| 5 | Numbers | 73% | "Numbers get a before too." 840 ms | "And an after." 310 ms |
| 6 | Expect | none | "What to expect before you install it" | One list of facts |
| 7 | Install | none | "Build it from source" | The commands |

### 1. Hero

- Under the left heading: "In this sample the diff looks fine and the checks pass. Drag the line to see the page."
- Under the right heading: "A desktop app for reviewing the pull requests your coding agents open." Then the main button, "View on GitHub", and "Linux and macOS. No downloads yet."
- The diff is `export.ts` and `Toolbar.tsx` from the sample. It is always on a dark panel, in both themes. The capture is always light.
- What the visitor finds: 4 invoices on the screen, 1,284 rows in the file, and a PDF button nobody asked for.
- The stage starts inside the first screen at 1440 × 900 and at 390 × 844.

### 2. Look

- Three buttons under the stage change the sample: Charts upgrade (first), Date picker, CSV export. One line says what to notice: "The colors changed. You asked for the same look.", "Now it fits the screen.", "A PDF export nobody asked for, and 1,284 rows."
- Changing the sample keeps the line where it is.

### 3. Answer

- On the left, a text box with the request already written and one button, "Request changes". On the right, a terminal with `twoup reply … --wait 600`, which prints `waiting`.
- Sending prints `changes` and the request. After 1.3 s, `twoup add …` prints revision 2, the line wipes to the right and comes back, and the file goes from "1,284 rows, 212 kB" to "4 rows, 1 kB".
- Until then both sides show revision 1, and the right label is "Waiting for revision 2". "Start over" resets it.
- This section also says that Codex, Cursor or your own script can do the same.

### 4. Queue

- The same five PRs on both sides. On the left they are only titles, newest first. On the right they are in the app's order, with status, reason and age, and "Waiting 2" at the end.
- The left side is a plain list. It must not imitate GitHub's interface or claim what GitHub cannot do.

### 5. Numbers

- Two numbers up to 190px. On wide screens the line rests at 73% because 840 is 73% of 840 + 310, so the widths are the comparison.
- Under it, the option that sends them: `--metric "Page load,840,310,ms"`.

### 6 and 7. Expect and Install

- The line fades out before this part. No stage and no decoration.
- Expect is one list: Works today, Samples only, Not yet, On your machine, With GitHub, Built with. It replaces "What works today" and "It stays on your machine", and keeps their facts.
- Install keeps the requirements and commands of today's page, and changes with `release` as it does now.

## The line

One controller owns the position, `x`, as a percentage of the window's width. Sections only declare their rest and read `--split`.

- **Wide screens (over 900px).** One fixed line as tall as the window, and one handle, centered on the visible part of the stage closest to the middle of the screen. Every stage clips its right side at `--split`.
- **Travel.** It eases from one rest to the next while the top of the next section goes from 92% to 42% of the window's height. It follows the scroll position, so it also works backwards and never takes over scrolling.
- **Dragging.** Works on the handle and on any stage. What the visitor moved is kept as an offset, which fades as they scroll (`offset *= exp(-pixels / 220)`), so the line returns to its route without a jump.
- **Opening.** Once, if the page opens at the top: from 94% to 50% in 1.2 s. Any drag cancels it.
- **Nothing else moves on its own.** No fades or slides when sections appear.

### Narrow screens (900px or less)

- No shared line. Each stage has its own, with its own handle, and it only moves when touched. Vertical scrolling always wins over a drag (`touch-action: pan-y`).
- Paired headings stack, left half first. In the hero, the "In this sample…" sentence goes right under the stage. In Answer, the request goes above the terminal.
- Captures are drawn for a narrow page (client and amount columns, both export buttons, the filters and the count). They are not a slice of the wide one.
- Queue rests at 4%, so the sorted list can be read whole. Numbers rests at 58%, so 310 fits.

### Reduced motion or no scripts

- The same as narrow screens at any width: one line per stage, at its rest. No opening, no travel and no wipe; the second revision simply appears.
- Without scripts, both sides are still readable at their rest, and buttons that need scripts are hidden.

### Keyboard and screen readers

- There is one slider in the tab order on wide screens, and one per stage otherwise. Arrow keys move it by 4 points. Its value reads like today: "50% before, 50% after".
- Captures get a text alternative that says what changed. The diff is real text.
- The dim half of a heading keeps a contrast of at least 4.5:1.

## Components

Names describe the job. Use what `feat/landing-foundation` brings if it already does it.

| Component | Needed by | Contract |
| --- | --- | --- |
| Line controller | 1 to 5 | Finds the sections with a rest, owns `x`, sets `--split`, draws the shared line and handle. Built first |
| Stage | 1 to 5 | Two layers of the same size, `before` and `after`, two labels, a fixed height. Has its own line when there is no shared one |
| Paired heading | 1 to 5 | Two texts and a level. Its columns follow the section's rest |
| Capture | 1, 2, 3 | Sample (`invoices`, `file`, `charts`, `picker`), revision and width. Draws a narrow version under 600px |
| Diff | 1 | Lines with their kind. Never wraps; it is cut by the stage |
| Sample switch | 2 | Buttons with `aria-pressed`, and the line that says what to notice |
| Request form, terminal | 3 | One small state: `waiting`, `sent`, `landed`. Announces changes politely |
| Queue list | 4 | Rows with title, reason, age and tone; a plain variant with titles only |
| Fact list | 6 | Pairs of name and text |
| Command block | 7 | The one the page already has, with Copy |

Section contract: `<section data-rest="62">` with a paired heading, an optional block of copy and one stage. A section never moves the line itself, except Answer, which asks the controller for one wipe. That is enough to build sections 1 to 5 in parallel once the controller, the stage and the paired heading exist. Sections 6 and 7 depend on none of them.

## What goes away

- The sentence about what a diff tells you: the hero now shows it.
- The second picture of the same invoices page inside the app window.
- The three numbered steps with their command blocks. The commands appear where they happen; the setup, `twoup guide >> AGENTS.md`, moves next to the install commands.
- The rows with a title on the left and a paragraph on the right, and the lines between them.

## Done when

- At 1440, 768 and 390, in both themes, no text is unreadable with the line at rest, and nothing scrolls sideways.
- Each comparison can be understood without touching anything.
- It works with a mouse, touch, only a keyboard, reduced motion and no scripts.
- Every claim is in the README, and every sample is one the app has.
