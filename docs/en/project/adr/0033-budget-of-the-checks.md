# ADR 0033: Budget of the checks: pull request checks scale with the change, whole-code checks run in fixed slices on a schedule

Status: Accepted · 2026-11-30 (milestone M0 · Foundations; decision tracked in #408)

## Context

Checks exist to let the project advance. A check that costs more than it protects is ignored,
and an ignored check is worse than none: it gives the appearance of control without the control.
This repository is maintained by one person with agents, so the attention available for checks
is the scarcest resource of the process.

Two failures showed the problem (decided with the maintainer on 2026-11-30):

- The weekly maintenance workflow stayed red for a week without anyone noticing. Its failures
  open an issue labelled `maintenance`; the session briefing lists that issue but stops only on
  failure issues labelled `bug` (`reports_red_main` in `scripts/failure_issue.py`).
- Mutation testing of the pure crates grew from 13 to 1984 mutants, at about 25 seconds each.
  The whole set needs about 14 hours of runner time and never finished within the 90 minutes of
  the job. The fix of PR #406 cut the set into 48 slices and tests four of them each week, chosen
  by the ISO week, so that a week costs about 20 minutes of wall time whatever the size of the
  core, and every mutant is tested once every 12 weeks (`.github/workflows/maintenance.yml`).

Measured on 2026-11-30: the jobs of a pull request run in parallel; the longest is CodeQL for Rust,
about 4 minutes; the main gate, "House style, translations and Rust", about 2.5 minutes. The
other jobs were not timed.

The forces are:

- **Feedback time.** A pull request gate that takes longer than the work it checks is bypassed
  or batched, and the batches hide the cause of a failure.
- **Growth.** The cost of some checks grows with the size of the change (lint of the changed
  files, mutants of the changed lines); the cost of others grows with the size of the code (the
  whole mutant set, full scans). The second kind becomes unaffordable as the project grows,
  whatever its budget.
- **Visibility.** A failure that nobody sees protects nothing.
- **Purpose.** Each check should cover a named risk. A check without one only adds cost and noise.

### Options considered

**(a) Raise the timeouts.** Give each slow check the time it needs.

- For: no change to what is checked; no new mechanism.
- Against: the cost keeps growing with the code, so the timeout must be raised again; feedback on
  every pull request gets slower; the timeout failure, the only signal that the cost was out of
  hand, disappears.
- Rejected.

**(b) Drop mutation testing.** Keep line coverage as the only measure of the tests.

- For: removes the most expensive check.
- Against: mutation testing is the only check that measures whether the tests notice a change in
  the logic of the core. The coverage floor of 95 percent measures which lines run, not whether a
  test fails when they change (`docs/en/project/conventions.md`, Code quality).
- Rejected.

**(c) The whole mutant set every week, sharded across parallel jobs.**

- For: every mutant is tested every week.
- Against: the cost in runner time still grows with the code (about 14 hours a week at 1984
  mutants), and the number of parallel jobs must grow with it. It moves the problem from wall time
  to runner time without bounding it.
- Rejected.

**(d) A budget for the pull request gate, and fixed-cost slices on a schedule for whole-code
checks.** Checks that gate a pull request scale with the change and fit a budget; checks that
scale with the code run on a schedule in reproducible slices of fixed cost.

- For: the cost of a pull request and of a week stays bounded while the code grows; the whole is
  still covered, over a stated number of weeks; the rule is checkable.
- Against: a defect that only a whole-code check finds is found up to the length of the cycle
  later; the slice arithmetic and the cycle length must be maintained.
- Chosen.

## Decision

Option (d), decided by the maintainer on 2026-11-30.

### C1. Budget of the pull request gate

- A check that gates a pull request has a cost that grows with the size of the change, not with
  the size of the code: lint of the changed files, tests, mutants of the changed lines.
- The budget is about 10 minutes of wall time per job; jobs run in parallel.
- A check that exceeds the budget moves out of the pull request (to the schedule of C2, or to a
  form scoped to the change). The budget is not raised.

### C2. Whole-code checks run in fixed-cost slices on a schedule

- Checks whose cost grows with the code (the whole mutant set, full scans) run on a schedule.
- Each run tests a slice or a sample of fixed cost. The choice of the slice is reproducible: it
  derives from the week or from a recorded seed.
- The slices cover the whole over a stated number of weeks, written next to the check.
- When a slice nears its time limit, the number of slices rises; the time limit does not.

### C3. Every check states its risk and is reviewed

- Every check states the risk it covers.
- At each milestone retrospective the checks are reviewed. A check that never found anything and
  duplicates another check is removed.
- Fewer checks, each with a purpose, for a project maintained by one person.

### C4. A failure of a scheduled check is visible at once

- A failure of a scheduled check opens a failure issue.
- The session briefing and the merge of the orchestrator stop on any open failure issue, whatever
  its label, until it is fixed. While one is open, only its fix is merged.
- This holds for the issue of the weekly maintenance too (a new advisory, a surviving mutant):
  the stop is the price of visibility, chosen over a warning that is easy to ignore (#408,
  decided by the maintainer on 2026-11-30).

### C5. Local gate of agents

- An agent runs locally the checks of what it touches. The full gate runs in CI, in parallel.
- Current recipes: `just check` (full local gate), and the targeted ones: `just style`,
  `just i18n`, `just python`, `just process`, `just rust`, `just schemas`, `just validate`,
  `just dup`, `just mutants --in-diff <file>`. The Claude Code Stop hook
  `.claude/hooks/quality-gate.sh` already runs the fast checks of the changed files within 60
  seconds, and `just pr check` runs the checks that read the title, the body and the base.

### Inventory of the checks on 2026-11-30

Built from `.github/workflows/*.yml`, `.github/required-checks.txt` and the `justfile`. "Required"
means listed in `.github/required-checks.txt`. Times are given only where measured. Jobs that
check nothing (the Pages deploy, the Claude workflow, the reporting jobs of failure issues) are
left out.

| Check (job) | Where | Cadence | Risk covered | How the cost grows |
| --- | --- | --- | --- | --- |
| House style, translations and Rust | `ci.yml`, required | Pull request, push to `main` | Style, stale translations, Python lint and types, process scripts, roadmap and conventions, ADR and navigation coverage, plans in public pages, documentation impact, release fragment, schema snapshots and their history, duplicated code, I/O in the pure crates, Rust format, lints, tests, API documentation, artifacts of the repository (`wayloop validate`), coverage floor | With the code (whole workspace build, tests, clippy, jscpd); about 2.5 minutes |
| Quality · workflows, pins, unused dependencies | `ci.yml`, required | Pull request, push to `main` | Unsafe workflows (zizmor), workflow syntax (actionlint), unpinned actions, unused Rust dependencies (cargo-machete) | With the workflows and the crates; not measured |
| Dependencies · licenses, bans, advisories | `ci.yml`, required | Pull request, push to `main` | Licences outside the allow-list, banned crates, known advisories (cargo-deny) | With the dependency graph; not measured |
| Mutation testing of the changed lines | `ci.yml`, not required; timeout 20 minutes | Pull request that changes a pure crate | Changes in the logic of the core that no test notices | With the change (mutants of the diff) |
| Minimum supported Rust version | `ci.yml`, not required | Pull request, push to `main` | A crate that no longer builds with `rust-version` | With the code (`cargo check`); not measured |
| Build both sites (strict) | `docs.yml`, required | Pull request, push to `main` | Broken documentation build; stale translations (the same `i18n.py check` as the main gate) | With the pages; not measured |
| Title, branch and linked issue | `pr.yml`, required | Pull request events | Names and links outside the conventions | Constant |
| Area labels | `pr.yml`, required | Pull request events | Missing `area:*` labels, which decide parallel work | Constant |
| CodeQL (python, actions, rust) | `security.yml`, not required | Pull request, push to `main`, Wednesday | Vulnerable code patterns | With the code; Rust about 4 minutes, the longest pull request job |
| Dependency review | `security.yml`, required | Pull request | A new dependency with an advisory of moderate severity or above, or a licence outside the allow-list | With the dependency change |
| Claude review | `claude-review.yml`, removed by this decision | Pull request opened or updated | A second review with the reviewer instructions of the project | Skipped silently while the `ANTHROPIC_API_KEY` secret was not set (0.1 minutes measured on 2026-11-30): it checked nothing. First application of C3: removed (#408, decided by the maintainer on 2026-11-30); the reviewer agents of the loop review every substantial change |
| Claude docs sync | `claude-docs.yml`; timeout 30 minutes | Label `docs-sync` on a pull request | Documentation out of step with the code (it writes the fix, it gates nothing) | With the change; same secret |
| OpenSSF Scorecard | `security.yml` | Push to `main`, Wednesday | Supply-chain practices of the repository | Constant |
| Tests with the newest compatible dependencies | `maintenance.yml` | Monday | Breakage by upstream releases before they reach the lock files | With the code |
| Build, tests and lints with the newest stable Rust | `maintenance.yml` | Monday | New lints and breakage of the next toolchain bump | With the code |
| Security advisories | `maintenance.yml` | Monday | New advisories on the locked Rust and Python dependencies | With the dependencies |
| Links in documentation | `maintenance.yml` | Monday | Broken internal and external links | With the pages and their links |
| Required checks match the ruleset | `maintenance.yml` | Monday | Drift between `.github/required-checks.txt` and the ruleset of `main` | Constant |
| Mutation testing of the pure crates (slice k of 4) | `maintenance.yml`, timeout 45 minutes per slice | Monday, 4 of 48 slices by ISO week | Logic of the core that no test notices, over the whole set in 12 weeks | Fixed per week (about 20 minutes of wall time) |
| Roadmap and GitHub agree | `roadmap.yml`, timeout 5 minutes | Daily, issue closed or reopened, push of the roadmap file | Drift between the roadmap file and the tracker | With the number of planned issues |
| `just check` | Local | Before a pull request | Every check of the main gate that runs without GitHub | With the code |
| `just pr check` | Local | Before a pull request is opened or its body updated | Title, branch, linked issue, roadmap with the body, release fragment, clippy of the workspace | Clippy with the code, the rest constant |
| `.claude/hooks/quality-gate.sh` | Local, Stop hook | End of a session or a subagent | rustfmt and clippy of the touched crates, ruff and mypy of changed Python | With the change, capped at 60 seconds |
| pre-commit | Local | Each commit | Unformatted staged files | With the change |

Failures of CI and of the Docs workflow on `main`, and of the scheduled Security and Roadmap sync
runs, open an issue labelled `bug` (`.github/workflows/failure-issue.yml`); the weekly maintenance
opens its own issue labelled `maintenance`.

## Consequences

### Easier

- The cost of a pull request and of a week of scheduled checks stays bounded while the code grows.
- A failure of any scheduled check stops the next session, so it cannot stay unnoticed.
- Each check has a stated purpose, so its removal or its replacement is a reasoned step.
- Agents spend local time on what they changed; CI runs the full gate in parallel.

### Harder

- A defect found only by a whole-code check is found up to one cycle later: 12 weeks for the
  mutant set today.
- Stopping merges on every failure issue, `maintenance` included, means that a new advisory or a
  surviving mutant blocks unrelated work until it is fixed. This is the intended price of
  visibility.
- Several checks of the pull request gate grow with the code (the workspace build and tests,
  clippy, jscpd, the documentation build, CodeQL). They stay on the pull request while they fit
  the budget of C1; the inventory names how each grows so that the first to approach the budget is
  known. CodeQL for Rust is the closest today.
- The inventory of this record is a snapshot at the date of the decision. A record is not edited
  afterwards, so the current inventory needs a living place.

### Relation to other records

- ADR 0032, D7: without a person at a gate, deterministic checks and rollback carry the safety of
  a change, and its consequences state that the quality of the checks carries more weight. A
  check that is ignored provides none of that safety; this record keeps the checks of this
  repository affordable and visible.
- SPEC-0006 (Draft), R9 to R11: the engine sizes the verification reserve of an issue from its
  risk tier. This record applies the same idea, verification effort proportional to risk and
  bounded, to the checks of this repository. Applying a budget to the checks of the projects the
  engine runs is not specified.
- `AGENTS.md`, Review effort proportional to risk: the tiers of review are unchanged.

### What follows

- `scripts/failure_issue.py` and `scripts/project_state.py`: the briefing and the merge rule stop
  on any open failure issue opened by the workflows, whatever its label (C4); the "Main is red"
  rule of `docs/en/project/conventions.md` says so.
- Every pull request job declares a time limit consistent with C1. Today the mutants job of
  `ci.yml` allows 20 minutes, and the other pull request jobs declare none, so they inherit the
  GitHub default of 360 minutes.
- `AGENTS.md` (How work is done here, step 5), `CLAUDE.md` and the `pre-pr` skill state the local
  gate of C5 in place of "`uv run just check` before every pull request".
- The `retrospective` skill reviews the checks at each milestone (C3), with the risk of each.
- The living inventory of the checks moves to the conventions page, with the risk and the growth
  of each, and the duplicated translation check of the Docs workflow is the first item of its
  review.

## Amendments

- 2026-12-19, decided by the maintainer (#471): mutation testing runs at release time only.
  Pull requests run no mutation testing, no task waits for a mutation floor, and the weekly
  maintenance run no longer tests mutants: the whole set runs on demand before a release, in
  parallel slices (`maintenance.yml`, `workflow_dispatch`; the `release` skill). While the main
  functions of the product are still being built, a check whose cost grows with the code is
  paid once per release, not on every change.
- 2026-12-19, decided by the maintainer (#473): checks run only when a change needs them. The
  heavy Rust steps, the minimum supported Rust version and CodeQL run on a pull request only
  when it changes more than documentation and process files (one composite action decides it;
  when in doubt they run); CodeQL and the scorecard run on `main` once a week, not on every
  merge; a new push to a pull request cancels the runs it supersedes. Checks must stay useful,
  affordable for the runners and maintainable by one person.
- 2026-12-22, decided by the maintainer (#507): every job of a pull request or of a push to
  `main` must be able to run, so no such job targets a runner that GitHub often does not
  acquire. The test of two writers of the ledger (SPEC-0003 AC13) runs on Linux and Windows on
  pull requests and on `main`, and on macOS on demand before a release, with mutation testing
  (`maintenance.yml`, `workflow_dispatch`; the `release` skill). Pull request gates stay light;
  the stricter checks belong to the release.
- 2026-12-22, decided by the maintainer (#510): the checks run at three levels. The required
  gate of a pull request took about 6.5 minutes on a change of the engine (#506), more than half
  of it in the full explorer of the state machine (209 seconds) and in the Rust tests
  instrumented for line coverage (96 seconds).
  1. **Pull request**, targeted at the change, about one minute for documentation and process
     files and under 3 minutes for a change of the engine outside the state machine: format,
     Clippy, contracts, style, roadmap and the other fast steps; the Rust tests of the workspace
     without instrumentation, documentation tests included; the full explorer only when the
     change touches `crates/wayloop-core/src/state/` or how the core builds; the tests of the
     process scripts only when the change touches a file they read. The composite action
     `.github/actions/changes` decides each of these; when in doubt the check runs. No job
     targets a runner that GitHub often does not acquire (#507).
  2. **Push to `main`**: every step of the pull request gate, with the Rust tests instrumented
     for line coverage and the floor of the pure crates, the line coverage of the process
     scripts, the minimum supported Rust version and the full explorer, always. A failure opens
     the failure issue (C4), and its fix comes first.
  3. **Release**: mutation testing, the two writers of the ledger on macOS, the newest
     compatible dependencies and the newest stable toolchain (`maintenance.yml`, started by
     hand), CodeQL, the end-to-end tests of the command line, and a real use of the product as
     a user would run it (the `release` skill).
  A defect that only a check of level 2 finds reaches `main` and is found by the run of its
  merge; a defect that only a check of level 3 finds is found before the release. No check of the
  inventory was removed. The required check names are unchanged.
