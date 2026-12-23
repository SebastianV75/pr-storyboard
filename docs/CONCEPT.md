# Concept

Why Twoup exists and where it is going. This describes the goal; the [README](../README.md#what-works-today) says what works today.

## Four questions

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

## Where the original request comes from

The first of these that exists, always with its source:

1. What the agent wrote down with `twoup add --ask`, in the person's own words. Any linked issue stays one click away.
2. The GitHub issues linked to the pull request (`closingIssuesReferences`), with who wrote each one. With several, only their titles.
3. An issue in Linear the description links to. Only its link: reading it needs an API key or an OAuth app of the person's workspace, and Twoup asks for no credentials beyond those of `gh`.
4. None of them: the description of the pull request, labeled as such. Whoever did the work wrote it, so it is never presented as the request.

If the linked issues can't be read, the page says so instead of saying that there are none, and what was read before is marked as possibly out of date. What the reviewer asks for later is not the request, and never takes its place. The session of the agent is not read: it lives on another machine or in another app, and holds much more than the request.

## Open questions

- What does a wrong "Ready" cost, and how is it caught?
- Should risk zones be configured per repository?
