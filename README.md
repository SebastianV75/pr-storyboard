<img src="assets/icon/twoup.svg" width="96" alt="">

# Twoup

**See what your agents changed.**

A review inbox for pull requests written by parallel coding agents. Each PR becomes a short storyboard, so you can decide in seconds without reading the whole diff.

Status: native desktop app. Agents can send it captures and measurements and read your answer. The other PRs on screen are samples, and nothing is connected to GitHub yet.

## Install

Downloads for Linux (x86_64, glibc 2.39 or newer) and macOS 13 or newer (Apple silicon and Intel) go on the [releases page](https://github.com/SebastianV75/twoup/releases).

- **Linux.** Unpack the `.tar.gz` and run `./install.sh`. It adds the `twoup` command and a launcher entry. `./install.sh --uninstall` removes both.
- **macOS.** Open the `.dmg` and drag the app to Applications. It isn't notarized, so the first time macOS blocks it: allow it in System Settings › Privacy & Security › Open Anyway. For the command that agents run:

  ```sh
  sudo mkdir -p /usr/local/bin
  sudo ln -s "/Applications/Twoup.app/Contents/MacOS/twoup" /usr/local/bin/twoup
  ```

## Run it from source

```sh
cargo run --release
```

It needs Rust 1.99.1, which `rustup` installs from `rust-toolchain.toml`. The first build compiles the UI framework and takes a few minutes.

| Key | Action |
| --- | --- |
| `j` / `k` | Next / previous PR |
| `n` | Next finding, and the spot that shows it; without findings, the next part that changed |
| `b` | Flip between before and after |
| `s` | Slider or side by side |
| `+` / `-` / `0` | Zoom the captures in or out, or fit them again |
| `Shift` + arrows | Move a zoomed capture (dragging and the wheel work too) |
| `1` `2` `3` | Switch evidence: interface, performance, behavior, code |
| `r` | Request changes, prefilled with the findings |
| `Ctrl` + `Enter` (`⌘` + `Enter` on macOS) | Send the request |
| `a` | Approve a PR an agent sent |
| `m` | Merge a sample PR (asks first if there are findings) |
| `z` | Undo the last merge or request, also after its notice is gone |
| `[` | Show or hide the sidebar |

## How agents send their work

The same program is the window and the command agents run:

```sh
twoup add --repo harbor-web --pr 512 \
  --title "Show the total on the pay button" \
  --ask "Show the final total before people pay." --agent "Claude Code" \
  --before http://localhost:3000/cart --after http://localhost:3001/cart \
  --metric "Page load,840,310,ms"

twoup reply --repo harbor-web --pr 512 --wait 600
```

- **Captures.** `--before` and `--after` take a PNG the agent made, an HTML file, or a page address. For the last two the app takes the screenshot itself with an installed Chromium-based browser and an empty profile, so a page behind a login needs a PNG.
- **What changed.** The two captures are compared and the parts that differ get an outline. An agent can name them instead with `--mark X,Y,W,H,LABEL`. If the captures look the same, both the agent and you are told.
- **Your answer.** `reply` prints `waiting`, `approved`, or `changes` followed by your requests, one per line (further lines of the same request are indented). Approving records your opinion for the agent; it does not merge anything on GitHub. Running `add` again sends a new revision and asks you again.

`twoup guide` prints instructions to paste into `AGENTS.md` or `CLAUDE.md`, and `twoup help` lists every option. `cargo install --path .` puts the command on your `PATH`.

Everything stays on this machine, in `~/.local/share/twoup/inbox` (or `TWOUP_DIR`). Delete a PR's folder to remove it. The agent has to run on the same machine.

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
| `src/capture.rs` | Captures from agents, and drawn stand-ins for the samples |
| `src/data.rs` | What a PR holds, and the samples |
| `src/inbox.rs` | The folder shared with agents: stories, answers and watching for new ones |
| `src/cli.rs` | The `add`, `reply` and `guide` commands |
| `src/shoot.rs` | Taking screenshots and finding what changed |
| `src/theme.rs`, `src/ui.rs` | Colors, type and shared controls |

More detail: [performance](docs/PERFORMANCE.md) with measurements and budgets, an [accessibility audit](docs/ACCESSIBILITY.md) with its open findings, and the planned [review rules and test cases](docs/EVALS.md), which no code runs yet.

`cargo test` drives the window without a display. In a debug build, `cargo run -- --scene sessions --snap out.png --size 1440x900 --theme light` saves a picture, and `--list-scenes` lists the scenes.

GitHub Actions tests every pull request on Linux and macOS, and on `main` it also builds both downloads (`.github/workflows/ci.yml`). Changes that only touch documentation skip it. To release, raise `version` in `Cargo.toml` and `Cargo.lock` on `main`, then run `gh workflow run release.yml --ref main`: it publishes right away, with the files CI built from that commit. `scripts/package.sh` builds the download for the system you are on.

The logo is two frames: before in outline, after raised and solid. It is always black, white or grey. `assets/icon/twoup.png` is exported from the SVG next to it with `rsvg-convert`, and the macOS icon is made from that PNG.

Fonts are Inter and IBM Plex Mono, under the SIL Open Font License 1.1 (`assets/fonts/`). `index.html` is the earlier web prototype, kept for reference.

## Concept

Every PR answers four questions, in this order:

1. **Did it do what I asked?** Each part of the request next to what the PR does, including missing work and work nobody asked for.
2. **What does it touch?** Only user-facing, API, auth, database and infrastructure impact, plus whether it can be undone.
3. **What is the proof?** Check results and before/after evidence. A missing screenshot on a visual change counts as an issue.
4. **What now?** Merge, send it back to the agent, or pause.

A PR is **Ready** only when every request is met, nothing unrequested was added, no risk is high, checks pass and expected evidence is attached. Anything else goes to **Needs decision**, with the worst issue as its headline. Nitpicks are counted and tucked away. Broken requests, risky changes and failing checks are never hidden.

## Market gap

Agents write more code than people can review. The tools either show the raw diff or add another bot that comments on lines. Twoup is a decision screen instead: request vs result, blast radius, evidence and a one-click way back to the agent.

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
2. **Push the answer.** Agents read the answer when they ask for it. Next is waking the agent session or worktree that opened the PR.
3. **Verdict engine and evals.** Generate request vs result and blast radius from the prompt and diff, linking each claim to code. Score it against merged PRs with known problems.

Later: a phone companion to review and answer away from the desk, the few diff lines behind each issue, a log of commands and skills the agent used, preview environments, and draft mode for data changes.

## Open questions

- Where does the original request come from: PR body, linked issue or agent session?
- What does a wrong "Ready" cost, and how is it caught?
- Should risk zones be configured per repository?
