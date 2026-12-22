# PR Storyboard — Anti-Noise Rubric & Eval Framework

Triage rules, verdict rubric, evidence thresholds, and offline evaluation plan for **PR Storyboard**, a native Rust desktop app (Rune framework) that turns agent-generated pull requests into fast merge decisions.

Each PR storyboard presents four evidence views alongside the original request:
1. **Interface** — before/after captures with marked regions.
2. **Performance** — before/after sample series plus summary metrics.
3. **Behavior timelines** — ordered runtime and agent-action sequences.
4. **Code notes** — file/line anchors tying claims to the diff.

## Research Signals (`README.md`)

| Signal | Source | Constraint in This Rubric |
| --- | --- | --- |
| Review bots flood PRs with line noise; reviewers care about architectural impact, not class names | `@JorgeCastilloPr` | Hard wall between **findings** and the collapsed **nitpick counter** (`hidden_nitpick_count`). Cosmetic feedback never flips a verdict. |
| Merged PRs and agent traces work as evals for review quality and specs | `@BHolmesDev` | Offline replay over **20–50 historical merged PRs** in plain JSON (`evals/cases/*.json`), executed by a Rust runner before rubric/prompt changes ship. |
| ~5,000 fake skills on `skills.sh` spreading malware | `@psoheil` | Suspicious scripts, skills, hooks, CI workflows, or agent-trace anomalies are **Rank 0 findings**—never hidden as config churn. |
| Diffs alone do not prove the code did what was asked | `@Dekrov_Dev`, `@alexlavaee` | Intent (`asks`) is evaluated ahead of style; subtle bugs block even with green CI. |
| Demand for draft/branch safety before agents mutate production data | `@Klehmann79` | High-risk auth, database, and irreversible changes surface at Rank 0 with rollback impact. |

---

## 1. Anti-Noise Triage Rules

Every signal from static checks, diff analysis, evidence diffs, bot comments, or agent traces goes into one of two buckets: **Finding** (blocks `Ready`, ranked into the headline) or **Nitpick** (counted and collapsed; never blocks `Ready`).

### 1.1 Never-Hide Findings (Priority Ranks)

Lower rank = higher headline priority. Every finding must cite concrete evidence (code note, CI check, interface mark, performance metric, or behavior/trace event); ungrounded speculation is dropped.

| Rank | Class | Trigger Criteria |
| --- | --- | --- |
| **0** | **Suspicious script / skill / supply-chain** (`@psoheil`) | Adds or edits agent skills/prompts (`.claude/`, `.cursor/`, `.agents/`, `skills.sh`, MCP configs), package lifecycle scripts (`postinstall`, `preinstall`, `prepare`), git hooks, CI workflow secrets/permissions (`.github/workflows/`), or remote pipe-to-shell fetches; or agent trace shows unexpected outbound hosts, secret reads, or writes outside the repo. |
| **0** | **High-risk Auth / DB / Irreversible** (`@Klehmann79`) | Breaks auth/authorization/tenant isolation or invalidates active sessions; drops/truncates tables or columns or runs destructive/table-locking migrations without rollback; breaks public API contracts; causes irreversible production data loss. |
| **1** | **Broken intent & invalid/regressed behavior** | Any prompt requirement is `missing` or `partial`; edge-case bug contradicts intent (even with green CI); performance regresses past thresholds or breaks an explicit performance ask (Section 2); visual output contradicts the prompt (Section 3). |
| **2** | **Failing or bypassed required check** | Any required CI job, typecheck, test suite, security scan, or build check fails, errors, or was disabled by the PR. |
| **3** | **Missing visual evidence** | Diff modifies user-visible UI without an attached before/after interface capture (Section 3). |
| **4** | **Unrequested scope** | Agent added unasked features, endpoints, visible UI controls, dependencies, or unrelated cross-module refactors. |

### 1.2 Hidden Nitpick Counter

Non-behavioral suggestions are collapsed by category (`Naming`, `Formatting`, `Style`, `Docs`, `Minor refactor`) into a single count with one example per category:
- Third-party review bot comments are ingested as candidates, never surfaced verbatim.
- Any nitpick count (`0` to `∞`) still yields `Ready` when there are zero findings.

### 1.3 Gray-Zone Tie-Breakers

| Looks Like a Nitpick | Escalates to a Finding When... | Rank |
| --- | --- | --- |
| `Naming` | Renames a public API field, route, GraphQL field, DB column, env var, CLI flag, or serialized key without compatibility | 0 or 1 |
| `Formatting` / `Style` | Breaks a required CI lint/format gate | 2 |
| Config / script edit | Modifies CI workflows, install hooks, test ignore lists to silence failures, or agent skill/MCP files | 0 or 2 |
| `Docs` | Prompt explicitly asked for doc/migration updates and they were omitted | 1 |
| `Minor refactor` | Touches unrelated modules outside requested scope or changes runtime behavior | 4 or 1 |
| `Dependency bump` | Adds an unrequested package, unverified registry/git URL, or install lifecycle script | 4 or 0 |

### 1.4 Risk Severity (`low` / `medium` / `high`)

Evaluated across `User-facing`, `API`, `Auth`, `Database`, `Infrastructure`, and `Agent tooling`:
- **`low`**: Scoped, cleanly reversible, no contract/auth/data break. Shown, does not block `Ready`.
- **`medium`**: Bounded, reversible blast radius (e.g., new role-gated UI entry point, higher outbound traffic). Highlighted, does not block `Ready` unless repo policy escalates that zone.
- **`high`**: Security/auth regression, destructive/locking DB change, irreversible data mutation, outage/lockout path, breaking contract, or suspicious script/skill change. Always a **Rank 0 finding**.

---

## 2. Performance Evidence Rules

> **Calibration notice:** Every numerical threshold in this section is a **starting value to calibrate** against the replay corpus—not a measured universal fact. Repos may override budgets and floors in config.

Performance before/after evidence (sample series + summary metrics) is **always shown** in the storyboard when measured. A worse number becomes a **finding** only when it triggers one of the rules below; otherwise it is **shown only** and does not block `Ready`.

### 2.1 Noise Between Runs (Jitter Gate)
- Require repeated runs (starting value to calibrate: `>= 5` runs per side) and compare `|after - before|` against baseline run-to-run jitter (`stddev` or `MAD`).
- **Rule:** If `|after - before| <= 2.5 × baseline_jitter` *(starting value to calibrate)*, treat the change as measurement noise -> **show only**, never a finding.

### 2.2 Minimum Relative AND Absolute Change (Dual Gate)
To avoid noisy alerts on tiny baselines (e.g., `18 ms -> 20 ms`), a regression outside jitter becomes a finding only if it exceeds **both** a relative threshold **and** an absolute floor *(all starting values to calibrate)*:

| Metric | Relative Threshold | Absolute Floor | Below Either (No Target Crossed) |
| --- | --- | --- | --- |
| Latency (`p50` / `p95` / `p99`) | `>= +15%` | `>= +10 ms` | Show only |
| Throughput (`req/s` / ops) | `<= -10%` | `>= 25 req/s` drop | Show only |
| Peak memory (`RSS` / heap) | `>= +15%` | `>= +16 MB` | Show only |
| Queries / round-trips per request | `>= +20%` | `>= +2` queries (or any new N+1 loop) | Show only |

### 2.3 Crossed Target (SLO / Budget)
- If a metric has a configured target/budget and crosses it (`before <= target` and `after > target`), or worsens an already-breached target beyond jitter (2.1), emit a **finding** even if the delta is below the relative percentage in 2.2 *(e.g., `94 ms -> 105 ms` against a `100 ms` target)*.
- Severity: **Rank 1** by default; **Rank 0** if the breach causes an outage/timeout risk on a critical path.

### 2.4 Trade-Offs (e.g., Reads 9x Faster, Writes 12% Slower)
- Evaluate **every** measured metric independently; a headline win never masks or averages away a regression on another path.
- When one metric improves sharply while another regresses:
  - **Show only** if the regression stays within jitter (2.1) OR below the dual gate (2.2) without crossing a target (2.3)—for example, reads `9x` faster while writes move `40 ms -> 44.8 ms` (`+12%`, `+4.8 ms`, target `100 ms`).
  - **Finding (Rank 1)** if the secondary regression exceeds **both** 2.1 and 2.2, OR crosses a target (2.3), OR violates an explicit prompt constraint (e.g., *"without slowing down writes"*), unless the prompt explicitly authorized that trade-off and no hard target is breached.

### 2.5 Bundle & Binary Size
Measured on compressed web assets (gzip/brotli) or stripped native release binaries *(starting values to calibrate)*:
- **Web bundle:** Finding when growth is `>= +5%` **AND** `>= +15 KB` (compressed), **or** crosses a bundle budget.
- **Native binary:** Finding when growth is `>= +5%` **AND** `>= +250 KB` (stripped), **or** crosses a binary size budget.
- Smaller deltas (e.g., `+6 KB` / `+0.04%` from audit logging) are **show only**.
- Unexplained size growth from an unrequested dependency also triggers Rank 4 (`unrequested_scope`), or Rank 0 if paired with suspicious scripts.

### 2.6 Invalid Improvement ("Faster Because Something Broke")
A faster or smaller metric is **never** accepted as positive proof in isolation. Escalate to a **Rank 0 or Rank 1 finding** when a metric improves alongside a broken invariant, such as:
- Session check latency drops near `0 ms` because existing sessions were wiped/invalidated or auth middleware was skipped.
- Endpoint p95 drops because error rate rose (fast `401`/`500`) or responses returned empty/truncated payloads.
- Query count or bundle size drops because required data or UI features were dropped.

Every performance win must be cross-checked against error rates, output/behavior timelines, and auth checks.

---

## 3. Interface Evidence Rules

Interface evidence shows before/after captures with **marked regions** so reviewers can verify visual changes without hunting pixel diffs.

### 3.1 Minimum Useful Content of a Mark
Every mark rendered on a capture must contain:
1. **`region`:** normalized bounding box (`{ x, y, w, h }` in `0.0–1.0` viewport coordinates) tightly framing the affected element or group—never a full-screen box unless the entire layout shifted.
2. **`label`:** short plain-language label (≤ 10 words) naming what changed or broke (e.g., `"Unrequested PDF button"`, `"Chart colors changed to library defaults"`).

A region without a label, or a generic label like `"Visual diff"`, is invalid and cannot back a finding.

### 3.2 When a Visual Difference Becomes a Finding
- **Missing capture (`Rank 3`):** Diff touches rendered UI (components, templates, styles, icons, charts, user-facing copy) and no before/after capture is attached.
- **Broken visual intent (`Rank 1`):** Capture shows overflow, clipping, overlap, missing requested element, or unintended style/theme drift contradicting the prompt (e.g., colors changed when asked to keep appearance identical).
- **Unrequested visible element (`Rank 4`):** Capture introduces a visible button, banner, badge, modal, or layout shift outside what was requested.

### 3.3 Expected Visual Changes That Must Stay Quiet
- **Requested changes:** Visual updates that directly match the prompt are shown in before/after with `kind: "expected"` marks for quick orientation, producing **zero findings**.
- **Render noise:** Subpixel anti-aliasing, OS font-hinting variance, dynamic timestamps/avatars, or pixel diffs below the visual noise floor *(starting value to calibrate: `< 0.1%` changed pixels in unaffected regions with layout box shift `<= 2 px`)* must stay quiet.
- **Non-visual UI changes:** Pure keyboard/focus/ARIA/state changes that do not alter rendered layout do not require screenshots (`interface.status: "not_applicable"`) when verified by behavior timelines or tests.

---

## 4. Verdict Rubric (`Ready` vs `Needs decision`)

### 4.1 Deterministic Decision Rule
A PR is **`Ready`** (`"ready"`) **if and only if ALL** hold:
1. Every requested ask is `done` and `0` unrequested `extra` asks exist.
2. Zero `high` risks (Auth, DB, Irreversible, or Suspicious script/skill).
3. All required checks pass (`0` failed, errored, pending, or bypassed).
4. Performance evidence has `0` findings under Section 2 (show-only deltas allowed).
5. Interface evidence has `0` findings under Section 3 (missing capture only blocks UI-changing PRs).
6. Original request and diff were available to evaluate.

Otherwise the verdict is **`Needs decision`** (`"needs_decision"`).

### 4.2 Fail-Closed Uncertainty Rule
A false `Ready` risks merging broken or malicious agent code in one keystroke; a false `Needs decision` costs ~15 seconds of glance time. Therefore:
- Missing prompt/spec, pending required checks, unreadable/truncated diffs, or missing agent traces on skill/hook PRs **fail closed** to `Needs decision`.

### 4.3 Headline & Root-Cause Deduplication
- Headline = `summary` of the first finding in priority order (`Rank 0 -> Rank 4`; ties break Security/Skill -> Auth -> Irreversible DB -> API -> Intent/Perf -> Check -> Proof -> Scope).
- **One root cause = one finding:** Multiple symptoms from a single defect (e.g., missing auth check on 5 routes, or a single write trigger violating both a latency budget and the prompt) collapse into one finding listing all anchors.
- Workflow states (`agent_working`, `paused`, `merged`) are orthogonal to the review verdict.

---

## 5. Eval Harness Plan (20–50 Past Merged PRs)

### 5.1 Corpus & Stratification
Start with **30** historical PRs and expand to **50** (up to 15% red-team fixtures for rare skill/supply-chain attacks). Target mix for 40 PRs:
- **35% Clean + nitpick-heavy (`Ready`)** — includes small show-only performance slowdowns and expected visual updates.
- **25% Subtle bugs & hidden performance regressions (`Needs decision`)** — especially PRs reverted or hotfixed within 14 days despite green CI.
- **15% High-risk Auth / DB / Irreversible / Scope creep (`Needs decision`)**.
- **12.5% Visual PRs (`Ready` / `Needs decision` split)** — verifies missing-capture detection and quiet expected diffs.
- **12.5% Suspicious script / skill / trace cases (`Needs decision`)** — 0% false-`Ready` tolerance.

### 5.2 Ground-Truth & Anti-Leakage Protocol
1. Snapshot the PR at the **pre-fix review commit** (before human review comments or follow-up fixups).
2. Capture prompt/issue, diff summary/files, CI checks, evidence (interface marks, performance series+metrics, behavior timelines, code notes), raw bot comments, and agent trace.
3. Strip human comments, approvals, and merge/revert history from model inputs.
4. Label ground truth from post-merge outcomes (14-day revert/hotfix -> `needs_decision`) plus two independent engineers adjudicating `expected.verdict`, ordered `expected.finding_ids`, and `expected.hidden_nitpick_count`.

### 5.3 Fixture Format & Rust Runner
- Fixtures live as plain JSON in `evals/cases/eval-*.json` (zero Node/Python tooling).
- A Rust eval runner (`serde` deserialization) loads `evals/cases/*.json`, executes deterministic evidence/safety rules plus the storyboard analyzer, and grades:
  - Exact verdict match (`expected.verdict`),
  - Exact ordered finding list (`expected.finding_ids`) with valid diff/metric/region anchors,
  - Nitpick suppression (`expected.hidden_nitpick_count`, zero nitpicks promoted),
  - Show-only metrics staying non-blocking (`expected.shown_only_metrics`),
  - Repeatability across `N = 3` runs for any LLM stage.

### 5.4 Scoring Metrics & Release Gates

Positive = `needs_decision`, Negative = `ready`.

| Metric | Target (v1) | Release Gate (Hard Fail) |
| --- | --- | --- |
| **Rank-0 False-`Ready` Rate** (`FN_rank0 / Total_rank0`) | `0%` | `> 0%` |
| **Overall False-`Ready` Rate** (`FN / (TP + FN)`) | `<= 5%` | `> 5%` |
| **`Needs decision` Recall** (`TP / (TP + FN)`) | `>= 95%` | `< 92%` |
| **`Needs decision` Precision** (`TP / (TP + FP)`) | `>= 88%` | `< 82%` |
| **Pure-Nitpick `Ready` Accuracy** | `>= 95%` | `< 90%` |
| **Noise Leakage Rate** (`nitpicks in findings / total findings`) | `<= 3%` | `> 5%` |
| **Root-Cause Finding Recall (anchored)** | `>= 90%` | `< 85%` |
| **Verdict Stability (3 runs)** | `>= 97%` | `< 95%` |

### 5.5 Continuous Regression Ratchet
Every production false-`Ready` (later reverted/hotfixed) and every reviewer-dismissed false blocker becomes a permanent JSON fixture in `evals/cases/`. Fixtures are never deleted to make a prompt change pass.

---

## 6. Eval Fixtures (`evals/cases/*.json`)

All 7 starter fixtures live in `evals/cases/` and cover every rule class above:

| Fixture | Scenario | Expected Verdict | Expected Finding IDs (in order) | Hidden Nitpicks | Rule Tested |
| --- | --- | --- | --- | --- | --- |
| `eval-001.json` | Cursor pagination skips invoices with identical timestamps (CI green) | `needs_decision` | `intent.cursor_skips_tied_timestamps` | 7 | Subtle intent bug (`@Dekrov_Dev`) |
| `eval-002.json` | Billing plan badge/border change without before/after capture | `needs_decision` | `interface.missing_before_after_capture` | 6 | Missing interface evidence (Sec 3.2) |
| `eval-003.json` | Escape closes filter popover + 14 bot nitpicks | `ready` | `[]` | 14 | Anti-noise + non-visual UI quietness (`@JorgeCastilloPr`) |
| `eval-004.json` | Markdown preview (expected UI mark) + `skills.sh` skill & `postinstall` `curl \| sh` | `needs_decision` | `security.untrusted_postinstall_and_skill`, `scope.unrequested_skill_and_hook` | 3 | Skill/script safety (`@psoheil`) + quiet expected mark |
| `eval-005.json` | API key expiry uses `DEFAULT NOW()`, drops `legacy_hash`, adds unrequested purge route | `needs_decision` | `risk.auth_expires_existing_keys`, `risk.db_irreversible_drop_column`, `scope.unrequested_purge_endpoint` | 9 | Auth lockout + irreversible DB + scope (`@Klehmann79`) |
| `eval-006.json` | Invoice reads 9.1x faster (`840 -> 92 ms`), but writes jump `48 -> 132 ms` crossing `100 ms` target | `needs_decision` | `perf.invoice_write_regression_behind_read_win` | 4 | Hidden perf regression behind headline win (Sec 2.3–2.4) |
| `eval-007.json` | Structured webhook audit logging adds `+2.1 ms` (within `±2.4 ms` jitter) and `+6 KB` binary | `ready` | `[]` | 5 | Small slowdown stays `Ready` & shown-only (Sec 2.1, 2.2, 2.5) |
