# PR Storyboard

A review inbox for pull requests written by parallel coding agents. Each PR becomes a short storyboard, so you can decide in seconds without reading the whole diff.

Status: native desktop mockup with sample data. Nothing is connected to GitHub or to a real agent yet.

## Run it

```sh
cargo run --release
```

It needs Rust 1.99.1, which `rustup` installs from `rust-toolchain.toml`. The first build compiles the UI framework and takes a few minutes.

| Key | Action |
| --- | --- |
| `j` / `k` | Next / previous PR |
| `n` | Next finding, and the spot that shows it |
| `b` | Flip between before and after |
| `s` | Slider or side by side |
| `1` `2` `3` | Switch evidence: interface, performance, behavior, code |
| `r` | Request changes, prefilled with the findings |
| `Ctrl` + `Enter` | Send the request |
| `m` | Merge (asks first if there are findings) |
| `z` | Undo the last merge or request |
| `[` | Show or hide the sidebar |

## Design

- **Native and small.** Rust with [Rune](https://github.com/anomalyco/rune), pinned to one commit because the framework is young. No browser and no web server.
- **Evidence first.** The largest thing on screen is a before and after: captures, measurements, a timeline of what the system does, or the code.
- **It points at the spot.** Each finding has a number, and the same number sits on the pixel, metric, moment or line where it happens.
- **Your own words.** The request is shown as you wrote it, with the unmet part underlined.
- **Red means a problem, green an improvement.** The interface itself is neutral grey, in dark and light. [Linear](https://linear.app) is the reference.

## Code

| File | What it holds |
| --- | --- |
| `src/main.rs` | State, keyboard and the scenes used for screenshots |
| `src/view.rs` | Window layout: sidebar, list and the open PR |
| `src/evidence.rs` | Before/after panels and their pins |
| `src/capture.rs` | Drawn stand-ins for real captures |
| `src/data.rs` | Sample PRs |
| `src/theme.rs`, `src/ui.rs` | Colors, type and shared controls |

`cargo test` drives the window without a display. In a debug build, `cargo run -- --scene sessions --snap out.png --size 1440x900 --theme light` saves a picture, and `--list-scenes` lists the scenes.

Fonts are Inter and IBM Plex Mono, under the SIL Open Font License 1.1 (`assets/fonts/`). `index.html` is the earlier web prototype, kept for reference.

## Concept

Every PR answers four questions, in this order:

1. **Did it do what I asked?** Each part of the request next to what the PR does, including missing work and work nobody asked for.
2. **What does it touch?** Only user-facing, API, auth, database and infrastructure impact, plus whether it can be undone.
3. **What is the proof?** Check results and before/after evidence. A missing screenshot on a visual change counts as an issue.
4. **What now?** Merge, send it back to the agent, or pause.

A PR is **Ready** only when every request is met, nothing unrequested was added, no risk is high, checks pass and expected evidence is attached. Anything else goes to **Needs decision**, with the worst issue as its headline. Nitpicks are counted and tucked away. Broken requests, risky changes and failing checks are never hidden.

## Market gap

Agents write more code than people can review. The tools either show the raw diff or add another bot that comments on lines. PR Storyboard is a decision screen instead: request vs result, blast radius, evidence and a one-click way back to the agent.

### Signals on X

Collected on 2026-12-21. Quotes and numbers are transcribed from research notes; post links were not recorded, so check them before quoting publicly.

| Signal | Source | What it means here |
| --- | --- | --- |
| "I got so tired of dumb code review agents flooding every PR with verbose comments about things nobody cares about." The author cares about architectural impact, not class names. | @JorgeCastilloPr, Dec 9, 86 likes | Hide nitpicks, lead with impact |
| "Agents write more code than any of us can review. We often end up skimming the PR/diff and pushing. Current review methods do not prove the code is correct or does what we asked." Latent Space reportedly ranked this trend #2 for 2026. | @Dekrov_Dev, Dec 21; @alexlavaee, Oct 21 | Request vs result comes first |
| Interest in "mission control" for parallel agents around the Antigravity Mobile launch | Several posts, Dec 21 | One inbox for every agent; phone later |
| Merged PRs and agent traces used as evals for review quality and specs | @BHolmesDev, Dec 18, 891 likes | Past PRs can test our verdicts |
| JFrog report of about 5,000 fake skills on `skills.sh` spreading malware | @psoheil, Dec 21 | Show what an agent ran and touched |
| Demand for a branch or draft mode before agents affect production data | @Klehmann79, Dec 21 | Make irreversible changes obvious |

### Wider trends (web, 2026)

- Review is moving from the diff alone to its effect on modules, APIs and auth outside the diff.
- Screenshots and previews are moving next to the change.
- Work from many agents is moving into one inbox that can send instructions back to the branch or worktree.

## Next iterations

1. **Real PRs, read-only.** The app reads PRs, checks and bot comments through the local `gh` login. Tests whether the storyboard holds up on real work.
2. **Real loop-back.** Send the change request to the agent session or worktree that opened the PR, and bring its next revision back to the inbox.
3. **Verdict engine and evals.** Generate request vs result and blast radius from the prompt and diff, linking each claim to code. Score it against merged PRs with known problems.

Later: a phone companion to review and answer away from the desk, the few diff lines behind each issue, a log of commands and skills the agent used, preview environments, and draft mode for data changes.

## Open questions

- Where does the original request come from: PR body, linked issue or agent session?
- What does a wrong "Ready" cost, and how is it caught?
- Should risk zones be configured per repository?
