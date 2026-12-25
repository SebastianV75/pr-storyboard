# Desktop window

`twoup` with no command opens the review inbox: the list by repository, before and after captures,
metrics, code and checks, decisions with Undo, notifications and updates.

## Drive it

`cargo test` drives the window without a display (`src/tests.rs`), with stand-ins for `gh` and `t3`.
Add a test there for a change in behavior.

For what it looks like, a debug build saves a picture of a scene. It needs a GPU but no display:

```bash
E=~/.cache/agent-scratch/twoup-verify-${VERIFY_TASK:-$(basename "$PWD")}
export TWOUP_DIR=$E/inbox TWOUP_GH=off TWOUP_T3=off      # the inbox that `verify.sh cli` filled
$E/bin/twoup --list-scenes
$E/bin/twoup --scene story-1 --snap $E/story.png --size 1440x900 --theme light
$E/bin/twoup --scene story-1 --snap $E/story-small.png --size 960x600 --theme dark
```

Open the pictures and look at them. `story-1` to `story-4` are the pull requests in `TWOUP_DIR`,
in order; most other scenes use the samples. `github-new` is the first one on GitHub with only the
code that is new since the last look. The `github-*` scenes show nothing of GitHub with
`TWOUP_GH=off`: they exit 0 with a picture of the samples, which is not evidence. Cover those states
with `cargo test`. 960x600 is the smallest window. A visual change gets before and after pictures, in dark and light.

Scenes don't show typing, clicking, motion or focus. For those, run `$E/bin/twoup` in a desktop
session with the same three variables, in the background, work it with `cua-driver` or by hand, and
close it. A shell with no `DISPLAY` or `WAYLAND_DISPLAY` can't: say that it was not checked.

## Also

- With the three variables set and an empty folder as `TWOUP_DIR`, `$E/bin/twoup` shows the samples,
  the first thing a new person sees. Without `TWOUP_GH=off` it loads the person's real PRs, and a
  bare `twoup` is the installed one, not your build.
- For `src/update.rs`, `src/update_view.rs` or `scripts/install.sh`, run the update test
  (Linux, needs a GPU; see `CONTRIBUTING.md`):
  `pesado twoup:update -- scripts/test-update.py`, or without `pesado` only the script, with `CARGO_BUILD_JOBS=4`.
