# Conventions

Names and links are structured so that people and agents can follow any piece of work from the
plan to the release, and an agent can take over an issue without asking how things are named.
Every rule on this page is checked by a script, by CI or by both.

## The chain

| Level | Identifier | Example | References |
| --- | --- | --- | --- |
| Milestone | `M<n> · <name>` | `M1 · Engine core` | release gate |
| Epic | parent issue `#<n>` | `#22 Ledger` | milestone |
| Task | sub-issue `#<n>` | `#12 Approved specification of the ledger` | parent epic, specification |
| Specification | `SPEC-<NNNN>`, requirement `R<k>` | `SPEC-0003 R4` | issue |
| Branch | `<type>/<issue>-<slug>`, or `sprint/SNN/<issue>-<slug>` in a sprint lane | `feat/12-ledger-hash-chain` | issue |
| Commit | `<type>(<scope>): <subject>` | `feat(ledger): chain events by hash [SPEC-0003 R2]` | specification, issue (trailer) |
| Pull request | same format as a commit | `feat(ledger): chain events by hash` | `Closes #12` |
| Merge commit | pull request title and number | `feat(ledger): chain events by hash (#57)` | pull request |
| Release note | `changes/<issue>.<type>.md` | `changes/12.feature.md` | issue |
| Release | tag `v<semver>` | `v0.1.0` | CHANGELOG and release notes |

The GitHub number (`#12`) is the key of an issue on the tracker. It is unique, permanent, and
GitHub links it automatically in commits, pull requests and comments, so branches, commits,
pull requests and release notes cite it. Pull request numbers share the same sequence. The
artifact identifier of ADR 0008 (`TASK-0107`) is the identity of the artifact inside the engine:
it lives in the structured block of the artifact, and the engine records and checks the pair of
identifier and issue number. Nothing else cites it, so the two schemes cannot drift.

## Issues

- **Title**: the outcome, as a short sentence in sentence case, without a type prefix and
  without a full stop: `Ledger replay gives the same state on every platform`, not
  `feat: ledger replay` or `[FEAT] replay`. A title may start with a command name
  (`wayloop init creates ...`). Titles of tasks and epics are unique across the roadmap, so
  that a title identifies one piece of work. `scripts/roadmap.py check` enforces both rules.
- **Type**: chosen with the issue form, which applies the label: `task` for planned work,
  `bug` for a defect, `spec-request` for a proposed capability. Blank issues are disabled.
- **Area**: one `area:*` label. Areas decide which issues can run in parallel; the area list of
  the task form matches the `area:*` labels of the roadmap, and a test checks it.
- **Hierarchy**: every task is a sub-issue of an epic, every epic belongs to a milestone and
  carries the label `epic`. The roadmap file `roadmap/roadmap.yaml` is the source of this
  structure: each task names its issue and, where one exists, its specification. Create issues
  with `python scripts/roadmap.py new --milestone M2 --epic "<epic>" --title "<title>"`, which
  sets the milestone and labels on GitHub, links the task to its epic and adds it to the file;
  the epic must already exist with its issue (a new epic is planned with the `roadmap-update`
  skill), otherwise the command refuses and lists the epics of the milestone. A body is given
  with `--body <file>`; every body option of `roadmap.py` names a file, and a file that cannot
  be read is refused by name before GitHub is asked anything.
  Change the title or body of a planned issue only with
  `python scripts/roadmap.py edit <issue> [--title "<title>"] [--body <file>]`: it keeps or
  restores the parent line, puts the issue in the milestone of the plan, links a task to its
  epic as a sub-issue, checks the title and updates the file in the same run. Without
  `--title` and `--body` it repairs only those links: an issue opened outside `new`, such as a
  failure report of the workflows planned as a task, joins the plan this way, in the same pull
  request that adds its entry, or the scheduled `links` check fails on `main`. Only `--title`
  writes a title: without it, a title that differs from the file is reported and left as it
  is, because a checkout behind `origin/main` would otherwise set an older title again (#458).
  A Claude Code
  hook (`.claude/hooks/protect_issues.py`) refuses `gh issue edit` with a title or body and
  `gh api` calls that set the title or body of an issue; comments, labels and closing stay
  allowed.
- **Body**: it starts with `Part of #<epic>.`, then the outcome and the advantage it brings,
  the scope as a checklist, acceptance criteria, the verification technique, references to
  specifications and ADRs, `## Depends on` with one `- #<n>` line per blocking issue, and the
  definition of done. Every issue under `## Depends on` is also a native blocked-by dependency.
- **Checks**: CI refuses a pull request that closes an issue missing from the roadmap or not
  marked `done` in it, and a specification that no task references. `roadmap.py sync` copies
  issue states from GitHub; `roadmap.py links` checks that every planned issue has the title,
  milestone, labels, parent epic, parent line and dependencies of the plan. The workflow
  `Roadmap sync` runs both every day and on issue events.
- **Plans in public pages**: the README files and every documentation page outside
  `project/`, in English and Italian, describe what exists. What comes next is stated only in
  the roadmap page, generated from the plan; a public page links it instead. A page for a part
  that does not exist says so in one line and links the roadmap page.
  `scripts/docs_sync.py claims` checks it in `just process`, pre-commit and CI: it fails on
  plans in prose ("will", "planned", "coming soon", "on the roadmap", a milestone number such
  as "M2", and the Italian equivalents) and ignores code, link targets and HTML comments.

## Status

The open or closed state of an issue, plus two labels: `in-progress` when the work is claimed
and a branch exists, and `blocked` with a comment that says on what. An agent that takes an
issue adds `in-progress`; an agent that cannot continue adds `blocked` and its reason, or opens
a question with `needs-decision`.

## Branches

`<type>/<issue>-<slug>`, lower case, words separated by hyphens, at most five words in the
slug and at most 100 characters in all: `fix/61-replay-order`, `docs/48-mcp-guide`. The issue is
a number from 1 without a leading zero. The type is the Conventional Commit type of
the main change. One branch per issue; branches are short-lived and deleted after merge. An
issue worked in a sprint lane uses `sprint/SNN/<issue>-<slug>` instead, with two digits or more
after `S`: on those branches CI
also checks that the pull request changes only the files of the lane
([sprints](https://github.com/salvo8519/wayloop/blob/main/sprints/README.md)). Exempt:
`dependabot/*`, `release/v*`, and `revert-<n>-*`, the branch GitHub creates for the
Revert button.

## Commits

```text
<type>(<scope>)[!]: <subject> [SPEC-NNNN Rk]

<body: what and why, wrapped at 72 characters>

Refs: #42
Docs-impact: none
Signed-off-by: Name Surname <email>
```

- **Type**: `feat` (new capability), `fix` (wrong behaviour), `perf`, `refactor` (no behaviour
  change), `docs`, `test`, `build` (packaging, dependencies), `ci`, `chore`, `revert`.
- **Scope**: required (except for `revert`), one of: engine `core`, `runtime`, `ledger`,
  `state`, `tracker`, `survey`, `schemas`, `security`; adapters `cli`, `python`, `typescript`,
  `mcp`, `plugins`; documentation and project `docs`, `i18n`, `brand`, `specs`, `adr`,
  `agents`, `project`, `roadmap`; build and delivery `ci`, `deps`, `release`, `scripts`,
  `benchmark`. New scopes are added in `scripts/conventions.py` with this page in the same
  pull request.
- **Subject**: imperative, lower case first word: it starts with `a` to `z` or a character
  outside ASCII, never with `A` to `Z`, a digit, a backtick or other ASCII punctuation; no full
  stop (trailing white space does not hide one), header at most 72 characters, reference
  included.
- **Breaking change**: `!` after the scope and a line `BREAKING CHANGE: <what>` in the body,
  starting a paragraph or as a footer among the trailers; the pull request carries the label
  `breaking-change`. A change of a contract version that no release holds
  (`introduced_in: unreleased`, section Contract snapshots) is an amendment, not a breaking
  change: it carries no `!`, no `BREAKING CHANGE:` line and no label `breaking-change`, even
  when `--diff-against` prints it as breaking (decided by the maintainer on 2026-11-28, #355).
- **Messages written by git**: a header that starts with `Merge `, `Revert "`, `fixup! ` or
  `squash! ` is exempt, by its form and never by its author. Bots follow every naming rule;
  they only skip the issue link of a pull request.
- **Trailers**: `Signed-off-by` always (`git commit -s`); `Refs: #<n>` to link the issue;
  `Docs-impact: none` when the change genuinely needs no documentation.
- The commit-msg hook and the pull request workflow run the same code,
  `scripts/conventions.py`. Its grammar of branches and headers is SPEC-0001 R11, which
  `wayloop validate` checks too: `tests/process/test_conventions.py` sends the shared cases of
  `tests/process/naming_cases.json`, every header of the history of `main` and every remote
  branch through both, and requires the same verdict.

## Pull requests

- **Title**: a Conventional Commit header that summarises the whole change. Pull requests are
  squash-merged with their title, so the title becomes the commit on `main` and the line in
  `CHANGELOG.md`.
- **Body**: the template sections, and the linked issue with a closing keyword: `Closes #42`
  when the pull request completes the issue, `Refs #42` when it does not. The checks read the
  closing keywords as GitHub does: `close`, `closes`, `closed`, `fix`, `fixes`, `fixed`,
  `resolve`, `resolves` and `resolved`, without regard to ASCII case, with an optional colon,
  anywhere in the body, as the engine reads them (SPEC-0001 R10). Trivial changes without an issue (a typo) carry the label `no-issue`.
- **Waiting for the maintainer**: a pull request whose work waits for an approval (a
  specification before `Approved`) links its issue with `Refs #42`, so its checks stay green.
  The change that records the approval switches the body to `Closes #42` and marks the task
  `done` in `roadmap/roadmap.yaml`; `roadmap.py check --pr-body <file>`, with the body saved in
  that file, passes before the merge.
- **Branch and issue agree**: the issue number in the branch is the one linked in the body.
- **The gate before opening**: `uv run just pr check --title "<header>" --body <file>`
  (`scripts/pr_gate.py`) runs the checks of CI that `just check` cannot run, because they read
  the title, the body, the labels or the base, and stops at the first that fails: title, branch
  and linked issue (`scripts/conventions.py`); the roadmap with the body
  (`roadmap.py check --pr-body`), which refuses a closing keyword for an issue outside the plan
  or a task not yet `done`, even in prose; the release note fragment against the base
  (`--base`, by default `origin/main`); and `cargo clippy --workspace --all-targets -- -D warnings`.
  Labels the pull request will carry are passed with `--label` (`no-release-note`). The body is
  always a file. A pull request is opened with `uv run just pr open` and its body changed with
  `uv run just pr update --number <n>`: both run the gate first, and send nothing to GitHub
  when it fails, when the working tree holds uncommitted changes, or when the branch is not
  pushed as it is. The release fragment step is the one CI runs (`pr_gate.py fragment`), so
  the rule has one source.
- **Clippy of the pinned toolchain**: the gate installs the toolchain of `rust-toolchain.toml`
  when it is missing. Where it cannot be installed (no network, a proxy that refuses the
  download), the gate runs the installed toolchain, or the one named by `RUSTUP_TOOLCHAIN`, and
  prints a note that names both versions: CI runs the pinned one and may find lints that the
  local run does not.
- **One definition**: `scripts/conventions.py` owns the branch rule (`branch_issue`,
  `sprint_of`) and the closing keywords (`closed_issues`, `linked_issues`); the other scripts
  import them. The session briefing hook keeps a copy of the branch rule in shell, held equal
  by a test.
- **Size**: one issue, one concern. A change to `wayloop-core` and an unrelated workflow change
  are two pull requests.
- **Roadmap**: the pull request marks its task `done` in `roadmap/roadmap.yaml` in the same
  change.
- **Merge**: the agent that opened the pull request merges it when the gate of its tier holds;
  changes to `crates/`, `schemas/` or an SDK wait for the maintainer's confirmation
  ([AGENTS.md](https://github.com/salvo8519/wayloop/blob/main/AGENTS.md#merging)).
- **Main is red**: while a failure issue of `main` is open (label `bug` or `maintenance`,
  opened by the workflows through `scripts/failure_issue.py`, ADR 0033 C4), no pull request is
  merged except the one that fixes it. The session briefing then starts with `stop: main is red` and the issue.
- **Stacked pull requests**: a pull request built on another one targets that branch; before
  it is merged it is rebased onto `main` with its own commits only, and retargeted to `main`.
- **Failures of external analyses**: CodeQL, dependency review and the other external analyses
  are re-run first; merge waits until the failure is understood. When the failure is
  demonstrably on the side of GitHub, of a vendor or of a repository setting not yet enabled,
  and every required check is green, the merge proceeds and the pull request records why.

## Labels

Labels that need judgement are added by the author; `area:*` labels are applied automatically
from the changed paths. Each label below either opens or waives a check, and a test keeps this
list, the workflows, the label names of the scripts (`scripts/_labels.py`) and the roadmap file
in agreement.

| Label | Effect |
| --- | --- |
| `epic` | marks a parent issue of the roadmap |
| `task`, `bug`, `spec-request` | type of an issue, applied by the issue form |
| `spec`, `adr`, `contract` | the issue writes a specification, an ADR or changes a contract |
| `maintainer`, `needs-decision` | the issue waits for the maintainer; a question is open |
| `parallel` | the task can run in parallel with others of its epic |
| `in-progress`, `blocked` | status, see above |
| `good first issue` | suitable for a first contribution |
| `no-release-note` | waives the release note fragment for a change visible to users |
| `no-docs-needed` | waives the documentation impact check |
| `translation-pending` | waives the Italian translation check; the translation follows |
| `no-issue` | a trivial pull request without an issue |
| `breaking-change` | the pull request breaks a released contract or a command (not a version that no release holds, section Commits) |
| `docs-sync` | asks the automated documentation sync for this pull request |
| `maintenance` | the issue of the weekly maintenance run |

## Contract snapshots

A schema under `schemas/<area>/<name>/` named `v<N>.json`, `v<N>.output.json` or
`v<N>.input.json` is a snapshot ([ADR 0009](adr/0009-contract-guidelines.md), C5;
[ADR 0030](adr/0030-contracts-generated-from-rust-types.md), G5). Snapshots are generated from
the contract types, never edited by hand: change the type, or the registry
`wayloop_schemas::contract::CONTRACTS` for a new contract or version, and run
`uv run just generate`. The command writes the text that `contract::snapshot` gives, byte for
byte, the history of each contract in `schemas/<area>/<name>/index.json` (`format`, `current`
and, per version, its files, their SHA-256 and `introduced_in`, `unreleased` until a release),
and the copies that `wayloop-schemas` embeds in `crates/wayloop-schemas/snapshots/` with their
list `src/contract/embedded.rs`. A second run changes no byte.

Rules, checked by `scripts/schema_snapshots.py` in `just check` (recipe `schemas`) and in CI:

- `--check` fails when a committed snapshot, history, copy or list differs from the generated
  one, on a file under `schemas/` that is neither generated nor recorded, and on a folder of a
  contract the registry does not list.
- A version earlier than the current one never changes. The current version, once a release
  holds it, changes only additively: a new optional input member, a new output member, a new
  `enum` value, documentation. Any other change is a new version `v<N+1>`, written beside the
  unchanged `v<N>`. `--diff-against <base>` classifies the changes against the merge base with
  `main`, and refuses a rewritten history: an earlier version changed, a released file deleted,
  replaced by a symlink or with another mode, a version or a contract removed, a current
  version gone back. It lists every snapshot that changed additively or was added, by
  file, so that a pull request shows each contract it moves.
- Until the first release that holds it, the current version may also change incompatibly
  (ADR 0030, amendment of 2026-11-20). No release holds a version when its record on `main`
  says `introduced_in: unreleased` and no release tag holds its file. Only a tag
  `v<major>.<minor>.<patch>` counts as a release, the pattern `SEMVER` of `scripts/roadmap.py`;
  if pre-release tags are introduced, that pattern must be extended first. `--diff-against`
  then allows the breaking change and still prints it as breaking, so that the pull request
  shows it. It runs against the updated base: a release tagged between the check and the merge
  is caught, because the release writes `introduced_in` on `main` and the check runs again.
  The site publishes `main`, so the `$id` of an unreleased version is public and the schema at
  that URL may change before the first release.
- A released file is one that a history on `main` records, whatever its name, or one that the
  snapshot pattern matches. A released version record never changes, except `introduced_in`,
  from `unreleased` to a release, and the hashes of the files of the current version; a key a
  record does not define fails `--check`.
- Generation refuses to write a version lower than the current one, or one that leaves a gap;
  versions run from 1. It also refuses a file whose name the snapshot pattern of the script
  and of the hook does not recognise: the generator prints every part of a contract with the
  name of its first file, and the script stops on a part the pattern misses.

The hook `.claude/hooks/protect_contracts.py` blocks a hand edit of a snapshot that exists on
`main`. The documentation build publishes `schemas/` at the URLs of the `$id` of the
snapshots, with the history of every contract assembled in `schemas/index.json`.

## Release notes

A change to `crates/*/src/` or `schemas/` adds one fragment `changes/<issue>.<type>.md`, with
type `breaking`, `feature`, `improvement` or `fix`, unless the pull request is labelled
`no-release-note`; CI runs `towncrier check` against the base branch.

## Documentation in sync

- `scripts/docs_sync.py coverage`: every ADR has its row in the ADR index, its entry in the
  navigation and a valid status line; every Markdown file of `docs/en/project/adr/` but
  `index.md` is named `<number>-<slug>.md`, the number a sequence from `0001` (four digits, or
  five or more without a leading zero), the rule `wayloop validate` reads the ADRs with
  (`scripts/_adr.py`); every specification has a valid status; every page of the navigation
  exists and every page is in the navigation.
- `scripts/docs_sync.py claims`: public pages state no plans in prose (rule "Plans in public
  pages" above).
- `scripts/docs_sync.py impact`: a change to the engine (every crate but the command line),
  the command line, the schemas, the guards of the pure crates (`scripts/check_core_io.py`,
  the `clippy.toml` of the workspace) or a process script comes with the matching
  documentation. A change that genuinely needs none is labelled `no-docs-needed`, or every
  commit of its branch carries the trailer `Docs-impact: none`: a waiver on one commit does
  not cover the others. The local check runs as a commit-msg hook, so the trailer of the
  commit being written applies there too.

## Code quality

Linters enforce the quality of the code and how it handles errors; `just check`, pre-commit and
CI run the same commands.

- **Rust toolchain**: one version, pinned in `rust-toolchain.toml` at the root with the
  `rustfmt` and `clippy` components. rustup reads the file for every local `cargo` command, and
  CI installs the version written there, so a pull request fails only on its own changes and
  never on a lint released upstream. The weekly maintenance workflow builds, tests and runs
  clippy with the newest stable instead, and lists its findings in the maintenance issue. A
  bump is a deliberate step of the maintainer: one small `build(deps)` pull request that
  changes the `channel` in `rust-toolchain.toml` and fixes the new lints in the same change.
  The minimum supported version (`rust-version` in `Cargo.toml`) is separate from the pinned
  one: the CI job "Minimum supported Rust version" builds every crate with it on each push to
  `main` (ADR 0033, amendment of #510).

- **Rust**: `cargo clippy --workspace --all-targets -- -D warnings`, then the same with `--lib`
  (`just lib-lints`): a development dependency that enables a test feature such as
  `test-support` also enables it for the library in the first run, and hides the warnings of
  the library as a release builds it. Both runs use the `all` and `pedantic` groups and the
  restriction lints of the workspace manifest that refuse a panic in the code that ships:
  `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`,
  `unreachable`, `indexing_slicing`, `string_slice`, `get_unwrap`, `panic_in_result_fn`, `exit`
  and `mem_forget`. Tests may unwrap, expect, panic and index (`clippy.toml`). A failure is a
  value: the error type of the core carries the code, reason and pointer of ADR 0009 (C3).
- **Python** (`scripts/`, `tests/`, `.claude/hooks/`): `ruff check` with the rules of
  `pyproject.toml`: errors and style (`E`, `W`), likely mistakes (`F`, `B`), imports (`I`),
  modern syntax (`UP`), simpler code (`SIM`), ruff's own checks (`RUF`), an explicit encoding on
  every file read and write (`PLW1514`), and error handling: no blind `except Exception`
  (`BLE`), no silent `try`-`except`-`pass` (`S110`), exceptions raised and caught with care
  (`TRY`). `ruff format --check` keeps one format, and `mypy` in strict mode checks the types.
  `just python` runs the three; `just fmt` formats and applies the safe fixes. A finding is
  fixed, not silenced: a `noqa` or `type: ignore` needs a comment that says why.

- **One source**: every rule and value is defined once and imported where it is used. The
  process scripts share their helpers through `scripts/_*.py`, written with the standard
  library only, so that hooks and workflows can import them without the project environment:
  `_github.py` (the repository, one call of the GitHub CLI with retries, the REST API, every
  page of a list), `_git.py` (tracked files, changed files, one call of git) and `_labels.py`
  (the names of the labels the scripts read or write, each planned in the roadmap file). The hooks
  run with the system `python3` and put `scripts/` on their import path. Scripts import each
  other by module name, as `python scripts/<name>.py` allows; the tests import the scripts and
  the hooks the same way and share their fixtures in `tests/process/conftest.py` (a throwaway
  git repository, the hooks with the scripts they need). The model of the roadmap file
  (`load`, `epics`, `tasks`, `depends_on` and the task tags `TAGS`) lives in
  `scripts/roadmap.py`; `bootstrap_github.py` and `journal.py` import it.
- **Duplicated code**: `just dup` runs jscpd (pinned in `package.json` and
  `package-lock.json`, settings in `.jscpd.json`: blocks of at least 8 lines and 60 tokens,
  files up to 20 MB, generated and frozen folders left out) in `just check` and CI. The pure
  crates (`wayloop-core`, `wayloop-schemas`) admit no clone beyond `.jscpd-baseline.json`,
  which holds the five clones that issue #299 deals with and may only shrink (a test checks it);
  the crates, the scripts, the tests and the hooks together admit at most 1 percent of
  duplicated lines. A deliberate copy (an independent oracle in tests, a frozen snapshot, a
  hook that runs without the project environment) states its reason in a comment and has a
  test that keeps it equal to its source.
- **Workflows**: the composite actions `.github/actions/rust-toolchain` (the channel of
  `rust-toolchain.toml`) and `.github/actions/python-env` (uv and `uv sync --locked`) set up
  the jobs; the `justfile` names the pure crates (`pure_crates`) and the Python paths
  (`py_paths`) once, and CI calls its recipes (`just python`, `just sprints`, `just dup`,
  `just mutants`, `just validate`) instead of repeating their commands.
- **Artifacts of the repository**: `just validate` builds the command line interface and runs
  [`wayloop validate`](../reference/validate.md) at the root of the repository, with the
  statuses compared with `origin/main`. A non-zero exit code fails the recipe, which then prints
  the envelope with every error, its pointer and its file. It is part of `just check` and a step
  of the required CI job "House style, translations and Rust", so a pull request that breaks a
  living specification, a link between artifacts or a status cannot be merged. `just validate
  <folder>` checks another project.

Problems are fixed where they appear, without the maintainer watching for them:

- **Agents**: the Claude Code Stop hook `.claude/hooks/quality-gate.sh` runs the fast checks on
  the files changed against `HEAD` (staged, unstaged and untracked): `rustfmt --check` and
  `cargo clippy -p <crate> --all-targets -- -D warnings` for the touched crates, `ruff check`,
  `ruff format --check` and `mypy` for changed Python. It runs when the session and when a
  subagent stop. Findings block the end of the turn, so the agent fixes them first; the same
  findings never block twice in a row, and a session is blocked at most three times. The checks
  share a budget of 60 seconds; a check that does not finish in time, or a missing tool, is
  reported without blocking.
- **Commits**: pre-commit applies `cargo fmt`, `ruff check --fix` and `ruff format` to the
  staged files. A commit with unformatted code stops once with the files already fixed: stage
  them and commit again. CI runs the same tools in check mode.
- **Coverage**: on each push to `main` (ADR 0033, amendment of #510), CI runs the Rust tests
  instrumented by cargo-llvm-cov and the process tests with pytest-cov, and writes both line
  coverage tables to the job summary; pull requests run the same tests without
  instrumentation. The line coverage of
  each pure crate, `wayloop-core` and `wayloop-schemas`, must stay on its own at or above the
  floor in the `justfile` (`pure_coverage_floor`, 95 percent). They hold the decision logic
  and the contract types and perform no I/O, so every line can be tested without mocks. The
  floor stays below 100 because a `const fn` that runs only at compile time is counted as not
  covered, and because mutation testing judges the strength of the tests better than the last
  few percent would. `just coverage` measures locally (it needs the `llvm-tools-preview`
  component); `just coverage 100` tries a floor.
- **Mutation testing** runs at release time only (ADR 0033, amendment of 2026-12-19; #471): no
  pull request and no task waits for it. Before a release the `release` skill starts the
  maintenance workflow by hand, which tests the whole set of the pure crates in parallel
  slices; `just mutants` runs it locally, `just mutants --in-diff <file>` on the lines of one
  change. A mutant that survives means a change in the logic that no test notices: it is
  fixed with a test, or listed as equivalent with its reason, before the release.
- **Failures**: a failure of CI or of the documentation on `main`, or of a scheduled workflow,
  opens or updates one issue labelled `bug` per workflow with the failing jobs and the link to
  the log, and the next green run closes it (`scripts/failure_issue.py`). A fix references such
  an issue with `Refs #<issue>`, not `Closes`, because the green run closes it. The session
  briefing lists open `bug` and `maintenance` issues before anything else.
- **Dependency updates**: Dependabot pull requests are merged by the session agent in
  pull-request triage once the required checks are green; Rust crates and ruff wait for review
  (`docs/en/project/dependencies.md`).

## Checks and their budget

The checks follow [ADR 0033](adr/0033-budget-of-the-checks.md). A check that gates a pull
request costs in proportion to the change and fits about 10 minutes of wall time per job (C1);
a check whose cost grows with the code runs on a schedule, in slices of fixed cost (C2). Every
check states the risk it covers, and the `retrospective` skill reviews each one at every
milestone: keep, move off the pull request, or remove (C3). A failure of a scheduled check
stops merges until it is fixed (C4, rule "Main is red" above). Before a pull request an agent
runs the checks of what it touches and CI runs the full gate in parallel (C5,
[AGENTS.md](https://github.com/salvo8519/wayloop/blob/main/AGENTS.md), How work is done
here, item 5).

This table is the current inventory; the ADR keeps the snapshot of the day of the decision. A
change that adds, moves, removes or retimes a check updates its row in the same pull request.
"Required" means listed in `.github/required-checks.txt`. The timeout is the
`timeout-minutes` of the job (every job declares one; without it GitHub would allow 360 minutes);
times are given only where measured. No script compares this table with the workflows; the
`retrospective` skill does, at each milestone. Jobs that check nothing
(the Pages deploy, the Claude workflows, the reporting jobs of failure issues) are listed after
the table.

The checks run at three levels (ADR 0033, amendment of #510):

- **Pull request**: the checks the change needs, about one minute for documentation and process
  files and under 3 minutes for a change of the engine outside the state machine. The Rust tests
  run without instrumentation.
- **Push to `main`**: every check of the pull request, plus line coverage with its floor, the
  minimum supported Rust version and the full explorer of the state machine. A failure opens
  the failure issue, and its fix comes first (rule "Main is red" above).
- **Release**: mutation testing, macOS, the newest dependencies and toolchain, CodeQL, the
  end-to-end tests and a real use of the product, listed in the `release` skill.

The composite action `.github/actions/changes` decides, for every workflow, what a pull
request touches; outside a pull request, and when in doubt, every check runs. It sets three
outputs:

- `code`: `false` when every changed file is documentation or a process file (`docs/`,
  `changes/`, `i18n/`, `.agents/`, `.claude/`, `roadmap/`, `sprints/` and the Markdown files at
  the root): the checks of the code are skipped.
- `state`: `true` when the change touches `crates/wayloop-core/src/state/`, the manifest of the
  core, `Cargo.toml`, `Cargo.lock` or `rust-toolchain.toml`: the full explorer runs.
- `scripts`: `false` when every changed file lies outside what the tests of the process scripts
  read (pages, fragments, translations, roadmap and sprint entries, hand-overs and the Markdown
  files at the root, except `docs/en/project/`, the templates of the journal and of sprints,
  `AGENTS.md` and `CLAUDE.md`): the tests of the process scripts are skipped. A change of the
  label list of the roadmap, which the tests of the issue forms read, is caught on `main`.

A skipped step or job counts as passed, so the required checks hold. A new push to a pull
request cancels the runs it supersedes (#473). The Budget column states how the cost grows and
the times measured.

| Check (job) | Where | Timeout | When | Risk covered | Budget |
| --- | --- | --- | --- | --- | --- |
| House style, translations and Rust | `ci.yml` `checks`, required | 20 minutes | Pull request, push to `main`; the steps of the code only when `code` is `true` (#473); the steps below by level (#510) | Style, stale translations, Python lint and types, roadmap and conventions, ADR and navigation coverage, plans in public pages, documentation impact, release fragment, schema snapshots and their history, duplicated code, I/O in the pure crates, Rust format, lints, API documentation, artifacts of the repository (`wayloop validate`) | With the code (whole workspace build, clippy, jscpd). About 6.5 minutes on a change of the engine before #510 (#506); target about one minute for documentation and process files and under 3 minutes for the engine outside the state machine |
| Rust tests, documentation tests included | `ci.yml` `checks`, steps | The job's | Pull request that needs the code: `cargo test --workspace`, not instrumented. Push to `main`: instrumented (next row) | Logic of the crates, contract cases, the end-to-end tests of the command line (`crates/wayloop-cli/tests`) | With the code; 96 seconds instrumented on 2026-12-22, less without instrumentation |
| Line coverage and the floor of the pure crates | `ci.yml` `checks`, steps | The job's | Push to `main` (#510) | Code of the pure crates that no test runs | With the code; 96 seconds for the instrumented tests and 5 seconds for the floor on 2026-12-22 |
| Explorer · searches | `ci.yml` `explore`, matrix part `searches`, required (#515) | Job 20 minutes, step 10 minutes | Pull request when `state` is `true`; push to `main` (#510). Every test of `state::explore` but the conformance, in release mode (`just explore-searches`), in parallel with the next row (#515). The other explorer tests run with the Rust tests on every pull request that needs the code | Transitions, guards and configurations of the state machine that only the full enumeration and the search reach (SPEC-0002 plan rule 10) | Fixed by the constants of `state/explore/search.rs`; 636 seconds of processor time on a machine of two cores shared with other sessions on 2026-12-25, the longest test 228 seconds, and 427 seconds, the longest 157, on 2026-12-26 with the machine not shared; the whole explorer took 209 seconds on CI on 2026-12-22 |
| Explorer · conformance | `ci.yml` `explore`, matrix part `conformance`, required (#515) | Job 20 minutes, step 10 minutes | As the searches, in parallel with them, sharing one release cache (shared-key) (`just explore-conformance`); a job whose steps are skipped reports success, so a pull request that does not touch the state machine passes it | `decide` and `apply` that differ from the model of the explorer on the explored worlds and sequences (SPEC-0002 plan rule 10) | Grows with each row that `decide` builds; 211 seconds of processor time on a machine of two cores shared with other sessions on 2026-12-25, the longest test 161 seconds, and 161 seconds, the longest 122, on 2026-12-26 with the machine not shared |
| Tests of the process scripts | `ci.yml` `checks`, step | The job's | Pull request when `scripts` is `true`; push to `main`, with their line coverage (#510) | Process scripts, hooks and the agreement of the repository files they read | About 60 seconds on 2026-12-22, of which about 35 build the command line when the Rust tests did not |
| Quality · workflows, pins, unused dependencies | `ci.yml` `workflows`, required | 10 minutes | Pull request, push to `main` | Unsafe workflows (zizmor), workflow syntax (actionlint), unpinned actions, unused Rust dependencies (cargo-machete) | With the workflows and the crates; not measured |
| Dependencies · licenses, bans, advisories | `ci.yml` `deny`, required | 10 minutes | Pull request, push to `main` | Licences outside the allow-list, banned crates, known advisories (cargo-deny) | With the dependency graph; not measured |
| Minimum supported Rust version | `ci.yml` `msrv`, not required | 15 minutes | Push to `main` (#510) | A crate that no longer builds with `rust-version` | With the code (`cargo check`); 40 seconds on 2026-12-22 |
| Ledger writer · two processes on Linux and Windows | `ci.yml` `ledger-writer`, not required | 20 minutes | Pull request that needs it (#473), push to `main` | Two processes in two worktrees that lose or repeat an event of the ledger: the lock of the operating system, the flush and the rename on each platform (SPEC-0003 AC13) | With the runtime build on two runners; the test itself writes 2,000 events, about 2 seconds on Linux on 2026-12-20 |
| Build both sites (strict) | `docs.yml` `build`, required | 10 minutes | Pull request, push to `main` | Broken documentation build; stale translations (the same `i18n.py check` as the main gate, the first item of the next review) | With the pages; not measured |
| Title, branch and linked issue | `pr.yml` `conventions`, required | 5 minutes | Pull request events | Names and links outside the conventions | Constant |
| Area labels | `pr.yml` `labels`, required | 5 minutes | Pull request events | Missing `area:*` labels, which decide parallel work | Constant |
| CodeQL (python, actions, rust) | `security.yml` `codeql`, not required | 20 minutes | Pull request that needs it (#473), Wednesday; before a release, its open alerts (#510) | Vulnerable code patterns | With the code; Rust about 4 minutes on 2026-11-30, the longest pull request job and the closest to the budget |
| Dependency review | `security.yml` `dependency-review`, required | 10 minutes | Pull request | A new dependency with an advisory of moderate severity or above, or a licence outside the allow-list | With the dependency change |
| OpenSSF Scorecard | `security.yml` `scorecard` | 10 minutes | Wednesday | Supply-chain practices of the repository | Constant |
| Tests with the newest compatible dependencies | `maintenance.yml` `latest-deps` | 20 minutes | Monday; before a release, in the run started by hand (#510) | Breakage by upstream releases before they reach the lock files | With the code |
| Build, tests and lints with the newest stable Rust | `maintenance.yml` `latest-toolchain` | 20 minutes | Monday; before a release, in the run started by hand (#510) | New lints and breakage of the next toolchain bump | With the code |
| Security advisories | `maintenance.yml` `audit` | 10 minutes | Monday | New advisories on the locked Rust and Python dependencies | With the dependencies |
| Links in documentation | `maintenance.yml` `links` | 10 minutes | Monday | Broken internal and external links | With the pages and their links |
| Required checks match the ruleset | `maintenance.yml` `required-checks` | 5 minutes | Monday | Drift between `.github/required-checks.txt` and the ruleset of `main` | Constant |
| Ledger writer · two processes on macOS | `maintenance.yml` `ledger-writer-macos` | 20 minutes | On demand before a release (#507) | The same as on Linux and Windows, with the lock, `F_FULLFSYNC` and the rename of macOS (SPEC-0003 AC13). Not on pull requests: a macOS runner is often not acquired, which turned CI red with no defect | With the runtime build |
| Mutation testing of the pure crates (slice k) | `maintenance.yml` `mutant-slices` and `mutants` | 5 minutes to plan, 45 minutes per slice | On demand before a release, every slice in parallel (#471) | Logic of the core that no test notices, over the whole set in 12 weeks | Fixed per week (about 20 minutes of wall time) plus the failed slices; near the timeout, the number of slices rises (C2) |
| A real use of the product | The `release` skill, by hand | Not applicable | Before a release (#510) | A release that passes every test but fails a user: the commands of the milestone run on a new project as a user runs them | With the commands of the release |
| Roadmap and GitHub agree | `roadmap.yml` `drift` | 5 minutes | Daily, issue closed or reopened, push of the roadmap file | Drift between the roadmap file and the tracker | With the number of planned issues |
| `just check` | Local | Not applicable | When the agent chooses; CI runs the same checks | Every check of the main gate that runs without GitHub | With the code |
| Targeted recipes: `just style`, `i18n`, `python`, `process`, `rust`, `schemas`, `validate`, `dup`, `mutants --in-diff <file>` | Local | Not applicable | Before a pull request, those of what the change touches (C5) | The part of the main gate that the change can break | With the change, except `rust`, `validate` and `dup`, which grow with the code |
| `just pr check` | Local | Not applicable | Before a pull request is opened or its body updated | Title, branch, linked issue, roadmap with the body, release fragment, clippy of the workspace | Clippy with the code, the rest constant |
| `.claude/hooks/quality-gate.sh` | Local, Stop hook | 60 seconds in all | End of a session or a subagent | rustfmt and clippy of the touched crates, ruff and mypy of changed Python | With the change |
| pre-commit | Local | Not applicable | Each commit | Unformatted staged files | With the change |

Jobs that check nothing: the Pages deploy (`docs.yml` `deploy`, 10 minutes), the Claude
workflow (`claude.yml`, 30 minutes, on a mention), the automated documentation sync
(`claude-docs.yml`, 30 minutes, label `docs-sync`; it writes a fix and gates nothing), and the
reporting jobs of failure issues (`failure-issue.yml`, the `report` job of `maintenance.yml`).
The Claude review workflow (`claude-review.yml`) was removed by ADR 0033 as the first
application of C3: it was skipped silently while its secret was not set, so it checked nothing.

## House style

No icons, emoji or decorative symbols in any file, commit message, issue or pull request.
`scripts/check_style.py` enforces it. Corporate, precise English: short sentences, explicit
terms, no marketing superlatives.
