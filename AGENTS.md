# AGENTS.md

Guide for coding agents working on Twoup, a desktop inbox for reviewing pull requests: a Rust app and CLI in `src/`, and its website in `site/`. For what it does, see [README.md](README.md). The code map and release process are in [CONTRIBUTING.md](CONTRIBUTING.md); how it looks, and why, is in [docs/DESIGN.md](docs/DESIGN.md); how to verify a change is in the [`verify-twoup` skill](.claude/skills/verify-twoup/SKILL.md). Don't repeat them here.

## Commands

- `cargo test --locked --no-fail-fast`: all the Rust tests. They drive the window without a display and, except for a few ignored ones, never reach GitHub. `--no-fail-fast` keeps going when one group fails, so the tests in `tests/` still run.
- `scripts/verify.sh doctor`: checks that the tools you need are installed.
- `scripts/verify.sh cli`: builds Twoup and runs `add`, `reply` and `setup` in throwaway folders.
- `scripts/verify.sh site`: builds the website and runs its tests. Needs Chrome or Chromium.

Before running the app yourself, set `TWOUP_DIR` to a throwaway folder, `TWOUP_GH=off` and `TWOUP_T3=off`. Without them it opens the person's own inbox, and merging and reviewing from the window are real.

## Where things go

- App and CLI: `src/`. Find the file in the [code map](CONTRIBUTING.md#code), and update the map when you add one.
- Website: `site/`. Its [README](site/README.md) says which file holds each section.
- Longer explanations, such as the service, accessibility and performance budgets: `docs/`.
- `index.html` in the root is the old prototype, not the website.

## Changing what people see

Read [docs/DESIGN.md](docs/DESIGN.md) first; it decides over any general design advice. For the website, also [docs/LANDING.md](docs/LANDING.md). If you change a rule there, change the file in the same pull request.

## Where a test goes

- Window behavior: `src/tests.rs`.
- One module: the tests it already has, either `src/<module>_tests.rs` or `mod tests` at the end of the file. Updates (`src/update.rs`, `src/update_view.rs`) are tested in `src/update_tests.rs`, and speed in `src/perf_tests.rs`.
- The service as a separate process: `tests/service.rs`.
- `twoup add` as a separate process: `tests/add.rs`.
- The Linux installer (`scripts/install.sh`): `tests/install.rs`.
- Website: `site/tests/*.test.mjs`. Most run on the built `dist/`, so build first.

Fixing a bug includes a test for it. Use the stand-ins for `gh` and `t3` in `src/fixtures/`, never the real ones.

## Check a change

Run the tests for what you changed, then follow the `verify-twoup` guide for each surface you touched: CLI, window or website. Look at the pictures you take. Report what you ran and what you could not check. If you change something the skill describes, update the skill in the same pull request.

## Git and pull requests

- Branch from `dev` and open the pull request to `dev`. `main` is what releases are built from.
- On pull requests, GitHub Actions runs the Rust tests on Linux when the change can affect them, and the website's checks when it touches `site/`. macOS only runs after merging to `main`, in a release or by hand (`gh workflow run ci.yml --ref <branch>`). A green `CI result` on the last commit counts as the whole Rust suite: don't repeat it. Run the tests for what you changed and `scripts/verify.sh cli` or `site` yourself, and put the results in the description.
- One topic per pull request, with [conventional commits](https://www.conventionalcommits.org) in English. Fill in the [template](.github/pull_request_template.md): what changes, why, how it was tested and what's missing.
- Visual changes need before and after pictures, in dark and light.
- Never run the release workflow unless a maintainer asks. It publishes right away, and **a published release can't be corrected**: its files, tag and version number are final, and a mistake needs a new version.
