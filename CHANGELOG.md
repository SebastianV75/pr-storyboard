# Changelog

What changed in each version of Twoup. The section of a version is also its release notes.

## 0.1.0

The first version of Twoup: a native review inbox for pull requests written by coding agents.

**Review**

- The evidence is the largest thing on the page, right under what you asked for. A pull request without captures or measurements opens on its failing checks, or on its code.
- Compare before and after with a slider, side by side, or by flipping in place, and zoom in up to 8×.
- See what changed between two captures outlined, or labeled by the agent.
- Compare measurements, such as load time or bundle size, with their before and after.
- Approve or request changes from the keyboard. Dark and light themes.

**Agents**

- `twoup add` sends a pull request with its captures and measurements. It takes PNG files, or takes the screenshot of an HTML file or a page address with an installed Chromium-based browser.
- `twoup reply` gives the agent your answer, and can wait for it.
- Agents write less: on the branch of a pull request, `twoup add` and `twoup reply` find the repository, the number and the title by themselves, and a new revision keeps what isn't sent again. Sending the same twice before you answer asks you once. `--json` prints both for scripts, `twoup add --help` works, and every error says what to change.
- When you request changes, the T3 Code thread that created the pull request gets your words by itself, once. The pull request says whether they arrived. Without T3 Code nothing changes: `twoup reply` still has the answer.
- `twoup guide` prints the instructions to paste into `AGENTS.md` or `CLAUDE.md`.
- `twoup setup` connects a project in one step: it shows the instructions for your agent, asks, and writes them in `AGENTS.md` or `CLAUDE.md`. Running it again updates only that part, and `--undo` takes it out.

**GitHub**

- With [GitHub CLI](https://cli.github.com) signed in, your open pull requests and the ones waiting for your review show up with their code, checks and comments. What was read last is kept for when you are offline.
- A pull request linked to an issue shows what was asked, in the words of whoever wrote it, with a link to the issue. Issues in Linear show only their link.
- The captures published on a pull request in GitHub, as with `gh pr-artifact publish`, show up in Twoup on their own. They are compared only when the page says which one is from before, and each document says who published it and for which commit.
- They are sorted into what needs you and what can wait, each with its reason and one main button. Ask your agent for a fix with the request already written, postpone a pull request until tomorrow, and see what changed since you last looked.
- Twoup notifies you when a pull request needs you while you are not using the window: once for each revision, with only its repository, number and title. The bell above the list turns it off.
- Merge your own pull requests, and approve or request changes on the others, on GitHub. Each decision waits ten seconds, so you can undo it; closing the window during that time cancels it.
- Right before sending, the pull request is read again: a decision about commits you haven't seen is never sent. Merging asks first when checks aren't green, changes were requested or there is a security warning.

**Updates**

- Check for updates from the window, read what is new, install it and restart when you decide. It looks once a day by itself, which you can turn off, and never installs or restarts on its own.
- A download is checked before it replaces anything, and the change happens in one step: if something fails, the version you have keeps working. Your inbox, your answers and an unfinished request stay.
- These checks catch a damaged download, not a malicious release published by somebody who took over the repository. Releases are not signed.
- A copy that can't replace itself, such as one built from source, says why and links the download.

**Know before you install**

- A merge or a review can't be undone from Twoup once it is sent. Requesting changes on your own pull request only tells your agent; it is not posted on GitHub.
- Findings, request against result and behavior timelines only work in the sample pull requests, which the app shows while GitHub is not connected.
- Linux: x86_64 with glibc 2.39 or newer. Unpack the `.tar.gz` and run `./install.sh`.
- macOS: 13 or newer, Apple silicon and Intel. The app is not notarized, so macOS blocks it the first time: allow it in System Settings › Privacy & Security › Open Anyway. Automated tests pass on macOS, but nobody has tried the window, this first launch or an update by hand on a Mac.
- This is the first release, so updating has only been tried on Linux with test versions, never from one published release to the next.
- Each download has a `.sha256` file to check that it arrived whole.
