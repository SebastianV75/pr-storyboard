# PR Storyboard

A review inbox for pull requests written by parallel coding agents. Each PR becomes a short storyboard, so you can decide in seconds without reading the whole diff.

Status: clickable prototype with sample data. Nothing is connected to GitHub or to a real agent.

## Try it

Open `index.html` in a browser. There is no build step, no dependency and no network request.

| Key | Action |
| --- | --- |
| `j` / `k` | Next / previous PR |
| `a` | Approve and merge (asks first if there are open issues) |
| `r` | Request changes, prefilled with the issues found |
| `p` | Pause or resume the agent |
| `1` `2` `3` | Inbox, Needs decision, Ready |
| `Ctrl`/`Cmd` + `Enter` | Send the request |
| `?` | All shortcuts |

After you send a request, a simulated agent answers in 6 seconds and fixes the issues you left selected. Reloading resets the sample data. The before and after images are drawings, not real screenshots.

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
| Interest in "mission control" for parallel agents around the Antigravity Mobile launch | Several posts, Dec 21 | One inbox that works on a phone |
| Merged PRs and agent traces used as evals for review quality and specs | @BHolmesDev, Dec 18, 891 likes | Past PRs can test our verdicts |
| JFrog report of about 5,000 fake skills on `skills.sh` spreading malware | @psoheil, Dec 21 | Show what an agent ran and touched |
| Demand for a branch or draft mode before agents affect production data | @Klehmann79, Dec 21 | Make irreversible changes obvious |

### Wider trends (web, 2026)

- Review is moving from the diff alone to its effect on modules, APIs and auth outside the diff.
- Screenshots and previews are moving next to the change.
- Work from many agents is moving into one inbox that can send instructions back to the branch or worktree.

## Next iterations

1. **Real PRs, read-only.** A small local script uses `gh` to export PRs, checks and bot comments into the prototype's data shape. Tests whether the storyboard holds up on real work.
2. **Real loop-back.** Send the change request to the agent session or worktree that opened the PR, and bring its next revision back to the inbox.
3. **Verdict engine and evals.** Generate request vs result and blast radius from the prompt and diff, linking each claim to code. Score it against merged PRs with known problems.

Later: the few diff lines behind each issue, a log of commands and skills the agent used, preview environments, and draft mode for data changes.

## Open questions

- Where does the original request come from: PR body, linked issue or agent session?
- What does a wrong "Ready" cost, and how is it caught?
- Should risk zones be configured per repository?
