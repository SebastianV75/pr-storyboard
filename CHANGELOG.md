# Changelog

What changed in each version of Twoup. The section of a version is also its release notes.

## 0.1.0

The first version of Twoup: a native review inbox for pull requests written by coding agents.

**Review**

- Compare before and after with a slider, side by side, or by flipping in place, and zoom in up to 8×.
- See what changed between two captures outlined, or labeled by the agent.
- Compare measurements, such as load time or bundle size, with their before and after.
- Approve or request changes from the keyboard. Dark and light themes.

**Agents**

- `twoup add` sends a pull request with its captures and measurements. It takes PNG files, or takes the screenshot of an HTML file or a page address with an installed Chromium-based browser.
- `twoup reply` gives the agent your answer, and can wait for it.
- `twoup guide` prints the instructions to paste into `AGENTS.md` or `CLAUDE.md`.

**GitHub, read-only**

- With [GitHub CLI](https://cli.github.com) signed in, your open pull requests and the ones waiting for your review show up with their code, checks and comments. What was read last is kept for when you are offline.

**Know before you install**

- Twoup does not write to GitHub. Approving tells your agent; it does not approve or merge the pull request.
- Findings, request against result, behavior timelines and merging only work in the sample pull requests, which the app shows while GitHub is not connected.
- Linux: x86_64 with glibc 2.39 or newer. Unpack the `.tar.gz` and run `./install.sh`.
- macOS: 13 or newer, Apple silicon and Intel. The app is not notarized, so macOS blocks it the first time: allow it in System Settings › Privacy & Security › Open Anyway. Automated tests pass on macOS, but nobody has tried the window or this first launch by hand on a Mac.
- Each download has a `.sha256` file to check it with.
