# Desktop window

`twoup` with no command opens the review inbox: the list by repository, before and after captures,
metrics, code and checks, decisions with Undo, notifications and updates.

## Drive it

`cargo test` drives the window without a display (`src/tests.rs`), with stand-ins for `gh` and `t3`.
Add a test there for a change in behavior.

For what it looks like, a debug build saves a picture of a scene. It needs a GPU but no display:

```bash
E=~/.cache/agent-scratch/twoup-verify-$(basename "$PWD")
export TWOUP_DIR=$E/inbox TWOUP_GH=off TWOUP_T3=off      # the inbox that `verify.sh cli` filled
$E/bin/twoup --list-scenes
$E/bin/twoup --scene story-1 --snap $E/story.png --size 1440x900 --theme light
$E/bin/twoup --scene story-1 --snap $E/story-small.png --size 960x600 --theme dark
```

Open the pictures and look at them. `story-N` is the Nth pull request in `TWOUP_DIR`; most other
scenes use the samples; `github-N` needs a PR the window has already read from GitHub. 960x600 is
the smallest window. A visual change gets before and after pictures, in dark and light.

Scenes don't show typing, clicking, motion or focus. For those, run `$E/bin/twoup` in a desktop
session with the same three variables, in the background, work it with `cua-driver` or by hand, and
close it. A shell with no `DISPLAY` or `WAYLAND_DISPLAY` can't: say that it was not checked.

## Also

- `TWOUP_DIR=... twoup` with an empty folder shows the samples, the first thing a new person sees.
- For `src/update.rs`, `src/update_view.rs` or `scripts/install.sh`, run `scripts/test-update.py`
  (Linux, needs a GPU; see `CONTRIBUTING.md`).
