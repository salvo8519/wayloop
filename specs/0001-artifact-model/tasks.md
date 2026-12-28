# SPEC-0001: Tasks

Rules: one task per pull request; `[P]` tasks touch disjoint files and can run in parallel
(tasks that add a kind each add one line to the kind registry, a trivial rebase); every task
names its verification technique; tick a task only when `uv run just check` passes. Tests are
written and committed first, and fail for the expected reason before the code exists.

Size: S up to about 300 changed lines with tests, M up to about 800. No task is larger.

Merge: a task marked **Maintainer** changes `crates/` or `schemas/` and waits for the
maintainer's confirmation (AGENTS.md, Merging); one with new snapshots under `schemas/` is a
contract change and needs the maintainer's approval. The decisions D1 to D8 and the questions
Q1 to Q3 are in `plan.md`.

Prerequisites outside this specification:
- SPEC-0004 edited to add `source` to R2 and to place the refusal in the envelope (D6), before T1.
- #228, step identifiers in `snake_case`, before T9.
- #229, existing specifications migrated, before T19.

## Foundations

- [x] **T1 Complete the error report of ADR 0009 in the core**
  - Covers: SPEC-0001 Errors; R12 (field `source`). Issue: #252.
  - Files: `crates/wayloop-schemas/src/` (report and `source` types), `crates/wayloop-core/src/error.rs`, `crates/wayloop-core/src/lib.rs`, `crates/wayloop-*/Cargo.toml`, `Cargo.lock`, `scripts/check_core_io.py`, `tests/process/test_check_core_io.py`, `docs/en/concepts/architecture.md` and its Italian edition.
  - Tests first: an error serialises with `message`, `pointers`, `expected`, `fix` and each form of `source`, absent fields left out; a report keeps `errors[0]` equal to the top level; the allowlist test lists the new crates.
  - Verification: TDD.
  - Depends on: D2.
  - Size: S. Maintainer (crates).

- [x] **T2 Add canonical JSON, SHA-256 and the envelope to the core**
  - Covers: ADR 0009 C1, C7; SPEC-0001 Interfaces (error report in the envelope). Issue: #253.
  - Files: `crates/wayloop-core/src/canonical.rs`, `crates/wayloop-core/src/sha256.rs`, `crates/wayloop-core/src/envelope.rs`, `crates/wayloop-schemas/src/` (envelope type), `crates/wayloop-core/Cargo.toml` (development dependencies).
  - Tests first: RFC 8785 test vectors; keys sorted by UTF-16 code units; SHA-256 published vectors and agreement with a test-only hashing crate on random inputs; the same input with keys in any order gives one `input_hash`; `Envelope::exit_code()` gives 0, 1 and 5 for success, refusal and internal error.
  - Verification: TDD, property test.
  - Depends on: T1, D3, D6.
  - Size: M. Maintainer (crates).

- [x] **T3 [P] Refuse in CI any change to a released schema snapshot**
  - Covers: R1, R16; AC3. Issue: #254.
  - Files: `scripts/check_schemas.py`, `tests/process/test_check_schemas.py`, `justfile` (recipe `process`), `.claude/hooks/protect_contracts.py` (pattern extended to `v<N>.input.json`), `tests/process/test_claude_hooks.py`, `scripts/required_checks.py` if a new required check is added.
  - Tests first: a snapshot present on the base branch and changed fails; a new `v<N+1>.json` beside an unchanged `v<N>.json` passes; `v1.input.json` is protected by the hook and by the check; a gap in versions fails.
  - Verification: contract test.
  - Depends on: none.
  - Size: S. Small tier (tooling).

- [x] **T4 Interpret the JSON Schema subset in the core**
  - Covers: R1, R12 (pointers); ADR 0009 C3 (every error in one pass). Issue: #255.
  - Files: `crates/wayloop-core/src/schema/` (interpreter, formats, closest key), `crates/wayloop-core/Cargo.toml` (test-only validator).
  - Tests first: each keyword of the subset maps to its reason (`missing`, `requires` inside `then`, `unknown_field` with `fix`, `type`, `enum` with `expected`, `length`, `range`, `syntax` for a format); three independent faults give three errors in document order; a schema with a keyword outside the subset is refused; the test-only validator agrees on the verdict of every test schema.
  - Verification: TDD, property test.
  - Depends on: T1, D5.
  - Size: M. Maintainer (crates).

## Slice 1: one kind end to end

- [x] **T5 Validate a brief through the entry point and wayloop validate --input**
  - Covers: R1 (brief), R5 (statuses of the brief), R6, R12, R16; AC1 (brief pair), AC8 (brief in `implementing`), AC9 (key `problema` in place of `problem`, as in `brief.invalid.yaml`), AC25. Issue: #256.
  - Files: `schemas/artifacts/brief/v1.json`, `schemas/commands/validate/v1.json`, `schemas/commands/validate/v1.output.json`, `crates/wayloop-schemas/src/` (embedded snapshots), `crates/wayloop-core/src/artifacts/` (kinds, versions and migrations, `validate`, codes), `crates/wayloop-core/src/lib.rs` (`run`), `crates/wayloop-cli/src/main.rs` (`validate --input`), `tests/contract/validate/v1/`, `docs/en/reference/validate.md` and its Italian edition, `changes/`.
  - Tests first: golden cases `brief-valid`, `brief-invalid` (unknown key with `fix`, then `missing`), `schema-version-unknown` (`/schema_version`, `enum`, known versions in `expected`), `brief-status-implementing` (`enum`); migration of a test-only kind from `v1` to `v2`; the CLI prints the envelope of the entry point byte for byte and exits 1 on a refusal, 0 otherwise.
  - Verification: contract test, end-to-end.
  - Depends on: T2, T3, T4, D6, Q3.
  - Size: M. Maintainer (crates, contract change).

- [x] **T6 Load repository files into the canonical input of validate**
  - Covers: R12 (`source` with file and line); D1. Issue: #257.
  - Files: `crates/wayloop-runtime/src/project.rs`, `crates/wayloop-runtime/Cargo.toml` (YAML parser), `crates/wayloop-core/src/artifacts/locations.rs`, `crates/wayloop-cli/src/main.rs` (`validate [<path>...]`), `Cargo.lock`, `docs/en/concepts/architecture.md` and its Italian edition.
  - Tests first: discovery of the locations of the core, sorted, with relative `/` paths; `source` carries the file and the line of the faulty value; `no`, `on` and a date stay strings; a duplicate key and a malformed file become `unreadable` entries reported with `syntax` and their line; an alias bomb and an oversized file are refused, not loaded; the examples load into the committed golden inputs.
  - Verification: TDD, end-to-end.
  - Depends on: T5, D1. Security review of the YAML parser.
  - Size: M. Maintainer (crates).

## Remaining kinds

- [x] **T7 Validate milestones, epics, stories, tasks and gate issues**
  - Covers: R1, R5, R6, R9 (required parent and milestone); AC1 (these pairs), AC9 (story with Italian prose passes; key `titolo` refused with `fix` `title`), AC35 (task with `judge` and no `rubric`). Issue: #258.
  - Files: `schemas/artifacts/{milestone,epic,story,task,gate}/v1.json`, `crates/wayloop-core/src/artifacts/` (kind registry, formats), `tests/contract/validate/v1/`.
  - Tests first: golden cases from `gate`, `task`, `epic` (schema part only), `story`, `milestone` examples; `approved_by` and `issue` required when a gate is `done` (`requires`; `issue` decided by the maintainer on 2026-11-23); `specification` required on a story from `approved` (`requires`); a task without `epic` gives one error (Q2).
  - Verification: contract test, TDD.
  - Depends on: T5, Q2.
  - Size: M. Maintainer (crates, contract change).

- [x] **T8 [P] Validate council reports, living specifications and change deltas in normalised form**
  - Covers: R1, R5, R6; AC1 (these pairs, `specification.invalid.yaml`), AC35 (acceptance criterion with `judge` and no `rubric`). Issue: #259.
  - Files: `schemas/artifacts/{council_report,specification,change}/v1.json`, `crates/wayloop-core/src/artifacts/` (registry line), `tests/contract/validate/v1/`.
  - Tests first: golden cases from these examples, including `specification.superseded.valid.yaml`; `status: published` refused with `enum` and the six statuses; operation fields required by `op` (`requires`).
  - Verification: contract test.
  - Depends on: T5.
  - Size: M. Maintainer (crates, contract change).

- [x] **T9 [P] Validate hand-over records and hand-over inputs**
  - Covers: R1, R22 (input refused before engine fields are filled); AC1 (hand-over pairs), AC31 (first half: `tokens` in the input gives `unknown_field` with code `handover_input`). Issue: #260.
  - Files: `schemas/artifacts/handover/v1.json`, `schemas/artifacts/handover/v1.input.json`, `crates/wayloop-core/src/artifacts/` (registry line), `tests/contract/validate/v1/`.
  - Tests first: golden cases from the hand-over examples; the `step` enum of both schemas equals `IssueStep::ALL` of the core.
  - Verification: contract test.
  - Depends on: T5, #228.
  - Size: S. Maintainer (crates, contract change).

- [x] **T10 [P] Validate the shape of pull request and commit inputs**
  - Covers: R1 (inputs); AC1 (structural part of these pairs). Issue: #261.
  - Files: `schemas/inputs/pull_request/v1.json`, `schemas/inputs/commit/v1.json`, `crates/wayloop-core/src/artifacts/` (input kinds), `tests/contract/validate/v1/`.
  - Tests first: `input_kind` selects the schema; a missing `branch` or `header` gives `missing`; an empty `header` gives `length`; an unknown `schema_version` gives `schema_version_unknown` (decided by the maintainer on 2026-11-24); an input without `input_kind` and without `kind` gives `missing` at `/kind`.
  - Verification: contract test.
  - Depends on: T5.
  - Size: S. Maintainer (crates, contract change).

## Rules across artifacts

- [x] **T11 Check identifier forms and uniqueness across the set**
  - Covers: R2, R14; AC6 (second half: both duplicates refused with `duplicate`, each with the source of the other), AC1 (`milestone.invalid.yaml`: `identifier_format`, `fix` `M2`, no `expected`). Issue: #262.
  - Files: `crates/wayloop-core/src/artifacts/identifiers.rs`, `tests/contract/validate/v1/`.
  - Tests first: `TASK-107` and `TASK-00107` refused, `TASK-10000` accepted; `HANDOVER-12-3` accepted; a file name or folder number that differs from the identifier gives a warning.
  - Verification: TDD, contract test.
  - Depends on: T7, T8.
  - Size: S. Maintainer (crates).

- [x] **T12 Check links and the hierarchy between artifacts**
  - Covers: R3, R4, R9 (cited specification and requirement exist), R15; AC2, AC5, AC6 (first half: links resolve after a move and a rename), AC7, AC14, AC24; AC1 (`story.invalid`, `story.superseded-link.invalid`, `change.invalid`, `council_report.invalid`). Issue: #263.
  - Files: `crates/wayloop-core/src/artifacts/links.rs`, `tests/contract/validate/v1/`.
  - Tests first: one test per AC above; a broken link of a `done` task is a warning `link_broken_terminal`; a superseded target gives `fix` with its `superseded_by`; an ADR citation with no ADR of that number gives a warning when `adrs` is given.
  - Verification: TDD, contract test.
  - Depends on: T11.
  - Size: M. Maintainer (crates).

- [x] **T13 Check parts of artifacts and change deltas**
  - Covers: R18, R20; AC27, AC29 (first half; and the pure function that gives the next requirement identifier, used by the merge of SPEC-0009); the members of an operation refused by its `op` (Change delta: `requirement` on `added`, `text` on `removed` and `renamed`, `name` on `removed`; decided by the maintainer on 2026-11-24), which the schema cannot refuse. Issue: #264.
  - Files: `crates/wayloop-core/src/artifacts/parts.rs`, `tests/contract/validate/v1/`.
  - Tests first: duplicate `D1`, dissent naming `D4`, answer outside the options, task depending on itself, on a superseded task, and a cycle of three tasks; `change.conflict.invalid.yaml` with `pointers` to both operations; with R1 to R3 and R4 removed, the next identifier is R5; a task whose `verification` holds `none` together with another value is refused (decided by the maintainer on 2026-11-23; the schema states that the order of the values and a repeated value carry no meaning). Each member refused by the `op` of an operation, with the code `artifact_schema`, the reason `unknown_field`, the pointer of the member and `/operations/<i>/op` in `pointers` (check `parts`).
  - Verification: TDD, contract test.
  - Depends on: T12.
  - Size: M. Maintainer (crates).

- [x] **T14 Normalise living specifications from Markdown**
  - Covers: R6, R12; AC13, AC36. Issue: #265.
  - Files: `crates/wayloop-core/src/artifacts/markdown.rs`, `crates/wayloop-runtime/src/project.rs` (pass `spec.md` as `markdown`), `tests/contract/validate/v1/`.
  - Tests first: AC13 (`/requirements/1/id` with file and line); AC36 (`## Notes` and `## Requisiti` kept as prose, verification `[property, tdd]`, `/requirements` missing); continuation lines of a list item; header rows split at commas and semicolons; verification text with no mapped word refused with `enum`; this specification normalises with no error.
  - Verification: TDD, contract test.
  - Depends on: T8, T6.
  - Size: M. Maintainer (crates).

- [x] **T15 Check statuses against the default branch**
  - Covers: R5, R13, R19; AC8 (first half), AC28. Issue: closes #6.
  - Files: `crates/wayloop-core/src/artifacts/statuses.rs`, `crates/wayloop-runtime/src/project.rs` (`base` from the default branch through git), `crates/wayloop-cli/src/main.rs` (`--base <ref>`), `tests/contract/validate/v1/`.
  - Tests first: a task from `draft` to `done` refused with `state` and `expected` `approved`, `superseded`; a new task in `implementing` refused with `state` and `expected` `draft`; a new specification in `surveyed` passes; without `base`, the check is listed in `diagnostics.not_done`.
  - `validate` checks the form of a change against the transitions of every actor, since it sees a change of a document, not who made it; the engine will check the actor against the ledger, as planned in #376 (SPEC-0002, #376; #6, decided by the maintainer on 2026-11-28). An identifier given twice in `base` is refused as a command input.
  - No base when the root of the project is outside the work tree of a repository or ignored by git there; a project newly added on a branch keeps the comparison, every artifact new (#6, decided by the maintainer on 2026-11-29).
  - Verification: TDD, end-to-end.
  - Depends on: T7, T8, T6; merges after T12, T13 and T14, so that it closes #6 last.
  - Size: M. Maintainer (crates).

## Naming rules (#160)

- [x] **T16 Check epic and task titles**
  - Covers: R7, R8; AC4, AC10; AC1 (`epic.invalid.yaml`). Issue: #266.
  - Files: `crates/wayloop-core/src/naming/mod.rs`, `crates/wayloop-core/src/naming/titles.rs`, `crates/wayloop-core/src/artifacts/titles.rs`, `crates/wayloop-core/src/artifacts/duplicates.rs`, `crates/wayloop-core/src/artifacts/identifiers.rs`, `crates/wayloop-core/src/artifacts/validate.rs`, `crates/wayloop-core/src/artifacts/input.rs`, `crates/wayloop-core/src/artifacts/checks.rs`, `crates/wayloop-core/src/policy.rs`, `crates/wayloop-schemas/src/contract/rules.rs` (`TITLE`, `TITLE_MAX_CHARS`), `crates/wayloop-core/Cargo.toml`, `Cargo.lock`, `scripts/check_core_io.py`, `tests/process/test_check_core_io.py`, `tests/process/test_conventions.py`, `tests/contract/validate/v1/`, `docs/en/reference/validate.md` and its Italian edition, `docs/en/project/adr/0031-unicode-crates-in-the-core.md`.
  - Builds the default policy (R21) and its report in `meta.defaults_applied`, which the prefix of a title reads when the input gives no policy (decided by the maintainer on 2026-11-25).
  - Tests first: prefix, bracket tag at either end, final full stop, each with pointer and `fix`; titles equal after NFC, case folding and white space refused across epics and tasks, superseded ones ignored; `wayloop init creates a project structure that validates` passes.
  - Verification: TDD.
  - Depends on: T7, D4.
  - Size: S. Maintainer (crates).

- [x] **T17 Validate and produce branch names and commit headers**
  - Covers: R11; AC12, AC15, AC16, AC17, AC18, AC19, AC20, AC21, AC22; AC1 (`commit.invalid.yaml`). Issue: #267.
  - Files: `crates/wayloop-core/src/naming/branch.rs`, `crates/wayloop-core/src/naming/commit.rs`, `tests/contract/validate/v1/`.
  - Tests first: one test per AC; the property test of AC12 over any issue number, type and title, accented and non-ASCII titles included.
  - Verification: TDD, property test.
  - Depends on: T10, T16.
  - Size: M. Maintainer (crates).

- [x] **T18 Check pull request links and apply the default policy**
  - Covers: R10, R21; AC11, AC23, AC30; AC1 (`pull_request.invalid.yaml`, and the whole example set passing). Issue: closes #160.
  - The default policy, its process test and its report in `meta.defaults_applied` were built in T16 (decided by the maintainer on 2026-11-25); T18 keeps the check `areas` and the links of pull requests, and reads the default policy of T16.
  - Files: `crates/wayloop-core/src/naming/mod.rs`, `crates/wayloop-core/src/naming/pull_request.rs`, `crates/wayloop-core/src/naming/pull_request/tests.rs`, `crates/wayloop-core/src/naming/branch.rs`, `crates/wayloop-core/src/artifacts/areas.rs`, `crates/wayloop-core/src/artifacts/areas/tests.rs`, `crates/wayloop-core/src/artifacts/checks.rs`, `crates/wayloop-core/src/artifacts/codes.rs`, `crates/wayloop-core/src/artifacts/identifiers.rs`, `crates/wayloop-core/src/artifacts/members.rs`, `crates/wayloop-core/src/artifacts/mod.rs`, `crates/wayloop-core/src/artifacts/naming.rs`, `crates/wayloop-core/src/artifacts/naming/tests.rs`, `crates/wayloop-core/src/artifacts/tests.rs`, `crates/wayloop-core/src/artifacts/validate.rs`, `crates/wayloop-runtime/src/project/tests.rs`, `crates/wayloop-schemas/src/validate.rs`, `crates/wayloop-schemas/src/error.rs`, `crates/wayloop-schemas/src/contract/mod.rs`, `crates/wayloop-schemas/snapshots/commands/validate/v1.output.json`, `schemas/commands/validate/v1.output.json`, `schemas/commands/validate/index.json`, `scripts/conventions.py`, `tests/process/test_conventions.py`, `crates/wayloop-core/src/naming/pull_request/link_cases.json`, `tests/contract/validate/v1/`, `specs/0001-artifact-model/examples/pull_request.invalid.yaml`, `specs/0001-artifact-model/spec.md`, `specs/0001-artifact-model/tasks.md`, `docs/en/reference/validate.md` and its Italian edition, `docs/en/project/conventions.md`, `changes/160.feature.md` and `roadmap/roadmap.yaml`.
  - Tests first: one test per AC; the label `no-issue` waives the rule and the waiver is returned in `data.waivers` as `{document, check, by, name}` for the ledger writer (the event itself is recorded with SPEC-0003; #160, decided by the maintainer on 2026-11-28); without `policy`, `meta.defaults_applied` lists the default policy.
  - Builds the check `areas`: the `area` of epics and tasks against the policy (R21), refused with the code `area_outside_policy` (#160, decided by the maintainer on 2026-11-28), which moves from `diagnostics.not_done` to `checks`.
  - Verification: TDD, contract test.
  - Depends on: T17, T12.
  - Size: M. Maintainer (crates).

## Adoption and project structure

- [x] **T19 Run wayloop validate on this repository in CI**
  - Covers: R3, R12 on real data; SPEC-0001 Markdown form (migration done by #229). Issue: #268.
  - Files: `justfile`, `.github/workflows/ci.yml`, `scripts/required_checks.py`, `tests/process/test_required_checks.py`.
  - Tests first: the recipe fails on a fixture repository with a broken link; passes on this repository.
  - Verification: end-to-end.
  - Depends on: T14, T15, #229.
  - Size: S. Small tier (CI).

- [x] **T20 Create the project structure with wayloop init**
  - Covers: SPEC-0001 Where artifacts live (folders under `plan/`); #5 as scoped by D8; the
    registry entry of `init` (SPEC-0004 R19, section Commands); SPEC-0004 AC5, and AC23, AC24
    and AC34 for `init`. Issue: closes #5.
  - Files: `crates/wayloop-core/src/init.rs` (plan of files, embedded templates), `crates/wayloop-runtime/src/init.rs` (apply), `crates/wayloop-cli/src/main.rs`, `schemas/commands/init/v1.json`, `schemas/commands/init/v1.output.json`, `tests/contract/init/v1/`, `docs/en/reference/init.md` and its Italian edition, `changes/`.
  - Tests first: on an empty folder, `wayloop init` then `wayloop validate` exits 0; a second run changes nothing; an existing file with other content is kept and reported (Q1); a dry run writes nothing and lists the planned files (SPEC-0004 AC5); no write outside the root or through a symbolic link.
  - Verification: end-to-end, contract test.
  - Depends on: T6, T14, D8, Q1; SPEC-0004 T1 to T4 (the registry, the layers of the
    configuration, read-only mode, `person_only`, the dry run); SPEC-0002 T6a (`genesis`) and
    #50 (the writer), since `init` records the first `limits_set` and `policy_set` (SPEC-0002
    R53, AC53; SPEC-0004 plan, PQ8; #54, decided by the maintainer on 2026-12-13).
  - A ledger that exists (#50, left to #5 by the maintainer on 2026-12-20): option (b), `init`
    succeeds with nothing changed in the ledger, the data saying that the ledger exists
    (`ledger_exists`), after the ledger is loaded, so that a broken or unsupported ledger is
    still reported with its own code; a second run changes nothing; no code is added (#5,
    decided by the maintainer on 2026-12-22). The options were (a) refuse with a new code,
    `ledger_exists`, and (c) succeed only when the genesis event names the same project.
  - Done on the branch of #5, 2026-12-22: the input of `init` v1 is what the channel finds and
    chooses (`run_by`, `ledger_id`, `at`, `ledger` and `found`), and its data the changes of the
    run (`changes`, `PlannedChange` of SPEC-0004 R26) with `ledger_exists`; the warning
    `init_conflict` of Q1 (reason `conflict`, at `/found/<i>`) is added to SPEC-0004, section
    Errors. The one writer writes the three genesis events in the first segment by one rename,
    so that no ledger holds `ledger_created` without its configuration (SPEC-0003 R63).
  - Questions of this task (#5, 2026-12-22), answered by the maintainer on 2026-12-22:
    - T20-Q1. An empty repository, without `wayloop.toml`: `init` writes a guide
      `wayloop.toml` and nothing else, no other file and no ledger, with what the core deduces
      (`approvers` holding the handle of `run_by`; `project.name`, the slug of the name of the
      root folder by the one slug rule of the names of a checkout, when it is a valid project
      name) and, as comments marked to fill, every token budget and `policy.verify_checks`,
      whose names are the project's own; it never chooses a budget. The data member `to_fill`
      lists the keys still to fill, and the run exits with code 0; a second run before they
      are filled is refused with the codes of the missing members (`budget_missing`,
      `verify_checks_empty`, and `project_name_invalid` when the name is left), and after they
      are filled `init` creates the project. The decision is in the core
      (`wayloop_core::init::guide`), the text in one embedded file,
      `crates/wayloop-core/templates/init/wayloop.toml` (#5, decided by the maintainer on
      2026-12-22). The tests of this task read "an empty folder" as an empty repository: the
      guide first, then the project once it is filled.
    - T20-Q2. Who `run_by` is: the member `run_by` of the input, given on the command line by
      `--run-by <handle>` and refused at `/run_by` when absent; the account that the tracker
      adapter authenticates (SPEC-0005) may give it once SPEC-0005 delivers it (#5, decided by
      the maintainer on 2026-12-22). The first of `approvers` was rejected: it records an
      approval the person did not give.
    - T20-Q3. The order of R40 for the ledger of `init`: until T7 of SPEC-0004 (#57) adds the
      ledger argument of D6, the channel passes `ledger` in the input and a ledger that does not
      load replaces the data of a run the core accepted, so a refusal of `genesis` (class 10)
      comes before a broken ledger (class 7). A temporary deviation, recorded in SPEC-0004 R40
      (#5, decided by the maintainer on 2026-12-22).
    - T20-Q4. A file of the structure that cannot be written: `storage_failed`, exit code 3,
      with the operation of the file system of the project and the path in `message` (#5,
      decided by the maintainer on 2026-12-22).
    - T20-Q5. `init` checks the configuration with `genesis` on every run, a ledger existing or
      not, so that it accepts the same configurations on every run (#5, decided by the
      maintainer on 2026-12-22).
    - T20-Q6. When a ledger exists, a missing file of the structure is still created, so that a
      run after an interruption completes the structure (#5, decided by the maintainer on
      2026-12-22).
    - T20-Q7. `wayloop init --input` applies the run as for a gathered input; when `ledger` or
      `found` of the input contradicts the disk, the run is refused with `command_input`,
      reason `conflict`, at `/ledger` or `/found`, before anything is written (#5, decided by
      the maintainer on 2026-12-22).
  - Found on the way and filed: the codes of a broken or unsupported ledger exit with code 1,
    not 3, since the table of exit code 3 does not list them (#500); `init` reports them with
    exit code 1 until it is fixed.
  - One type of the configuration (review of #56, 2026-12-20; SPEC-0004 plan D7): `genesis`
    took its own `state::config::Configuration`, a type of the same name as
    `wayloop_schemas::config::Configuration`, the type of `wayloop.toml` that SPEC-0004 T2
    defined. `init` passes that one type to `genesis`, with the person who runs the command,
    and the type of the core is removed; the change touches `genesis`, its tests and SPEC-0002
    T6a, too large for #56. Done in this task, in its own commit (#5, 2026-12-22).
  - Size: M. Maintainer (crates, contract change).

- [x] **T21 [P] Document the artifact model**
  - Covers: documentation of SPEC-0001. Issue: #269.
  - Files: `docs/en/concepts/artifacts.md`, `docs/it/concepts/artifacts.md`, the navigation of the site.
  - Tests first: none.
  - Verification: none (documentation); `just docs` builds.
  - Depends on: T12.
  - Size: S. Small tier.

## Later tasks (other issues, after their dependencies)

- [x] **T22 Allocate the next identifier of a kind**
  - Covers: R23; AC32. Issue: #270. Files: `crates/wayloop-core/src/artifacts/allocate.rs`. Verification: TDD. Depends on: T11. Size: S. Maintainer (crates).
- [ ] **T23 Move an epic with its open stories and tasks**
  - Covers: R24; AC33. Issue: #271. Files: `crates/wayloop-core/src/plan/move_epic.rs`. Verification: TDD. Depends on: T12 and the plan change type of SPEC-0013. Size: S. Maintainer (crates).
- [ ] **T24 Replace a plan item file by its tracker item**
  - Covers: R25; AC34. Issue: #272. Files: `crates/wayloop-core/src/plan/`, tracker adapter. Verification: TDD. Depends on: SPEC-0005 (#65). Size: S. Maintainer (crates).
- [ ] **T25 Record approvals of briefs and council reports**
  - Covers: R17; AC26. Issue: #273. Files: `crates/wayloop-core/src/artifacts/approvals.rs`. Verification: TDD. Depends on: the ledger of SPEC-0003, ADR 0012. Size: M. Maintainer (crates).
- [ ] **T26 Fill the engine fields of a submitted hand-over**
  - Covers: R22; AC31 (second half). Issue: #274. Files: `crates/wayloop-core/src/artifacts/handover.rs`. Verification: TDD. Depends on: T9 and SPEC-0003 R12. Size: S. Maintainer (crates).

- [ ] **T28 Record a waiver on a gate issue and the guarding gate of each person transition**
  - Covers: the actor rule, third case, and the table of the gate kind that guards each person transition (section Statuses and transitions); section Gate issue, the member `waiver` (Q7); AC38 with its negative cases (#372, decided by the maintainer on 2026-11-29, review of #375, item 5). Issue: #377.
  - Files: `crates/wayloop-schemas/src/artifact/` (the gate issue), `schemas/artifacts/gate/v2.json` and `schemas/artifacts/gate/index.json` (a new version: `approved_by` is no longer required when `waiver` is present, a breaking change under ADR 0030), `crates/wayloop-core/src/artifacts/transitions.rs` (a column with the gate kind of each person transition in `TRANSITIONS`), `crates/wayloop-core/src/artifacts/transitions/tests.rs`, `crates/wayloop-core/src/artifacts/tests.rs`, `changes/`.
  - Tests first: AC38; a gate issue in `done` with `waiver` and no `approved_by` is valid, with both or neither it is refused with the reason `requires`; every person transition of `TRANSITIONS` names its gate kind, or none, as the table of SPEC-0001 says.
  - Verification: TDD, contract test.
  - Depends on: SPEC-0002 T2c (the hash of `gate_waived`); the approval of the amendment of ADR 0032 (#372).
  - Size: S. Maintainer (crates, contract change).

- [x] **T29 Read the policy of the project in `validate`**
  - Covers: R21; AC41 to AC47; section Project policy (Source of the policy); SPEC-0004, section Configuration (`policy.scopes`, the bounds of `policy.scopes` and `policy.areas`), AC46 and AC47; SPEC-0002 R52 (`scopes` among its lists), R45 and R53 (`policy.scopes` neither recorded nor compared); SPEC-0021 R1 (#540, decided by the maintainer on 2026-12-27 and 2026-12-28). Issue: #540.
  - Files: `crates/wayloop-schemas/src/config.rs` (`PolicySection`: the member `scopes`, the bounds of `scopes` and `areas` from the constants of `Policy`; `scopes` becomes the second stated exception of the test `the_policy_section_has_the_members_of_the_recorded_policy`), `schemas/config/project/v1.json` and its index (generated; version 1 is unreleased, ADR 0030 as amended on 2026-11-20), `crates/wayloop-schemas/src/envelope.rs` (the description of the pointer of a default applied states that a pointer `/policy/<member>` names the key of the configuration, for `validate` and `init`) with the snapshots under `schemas/envelope/` and every snapshot that embeds that description (generated), `crates/wayloop-core/src/state/config.rs` (`lists_of` and the set of a list, reused as they are, `scopes` just before `types`; the default scopes beside the default types, one source for `config show` and `validate`, not a member of the defaults that `genesis` records or lists), `crates/wayloop-core/src/policy.rs`, `crates/wayloop-core/src/artifacts/validate.rs` (the function `policy`, and the rules of a set on the policy of the input), `crates/wayloop-core/src/artifacts/policy_names.rs` (the message of a project without areas; the rule of `commit_scope` beside those of `area` and `branch_type`, one pattern for the three), `crates/wayloop-core/src/artifacts/codes.rs` (`commit_scope_outside_policy`), `crates/wayloop-core/src/artifacts/checks.rs` (the check `commit_scopes`), `crates/wayloop-core/src/command/mod.rs` (the arm of `validate` passes the effective configuration), `crates/wayloop-core/templates/init/wayloop.toml` (commented lines for `types`, `scopes` and `areas` in `[policy]`, with an example each, not marked TO FILL: `data.to_fill` keeps its six keys), `tests/contract/validate/v1/` (new cases only), `tests/contract/config_show/v1/` (new cases, and only the nine cases named in Q11: `dry-run.json`, `environment-attempts-4.json`, `environment-attempts-7.json`, `environment-keys.json`, `environment-other-variable.json`, `environment-unknown-variable.json`, `maximal.json`, `minimal.json`, `user-absent.json`; authorised by the maintainer on 2026-12-27 for #540, for the key `policy.scopes` in `data.values` only; the authorisation, with the files and the date, is recorded in the commit message and in the pull request), `tests/contract/init/v1/` (new cases only), `docs/en/reference/validate.md`, `docs/en/reference/configuration.md`, `docs/en/reference/config-show.md`, `docs/en/reference/init.md`, `docs/en/reference/errors.md` and their Italian editions, `changes/540.feature.md` and `changes/540.breaking.md`.
  - Cases that must not change: every case of `tests/contract/validate/v1/` and of `tests/contract/init/v1/` on `main`, `policy-entry-duplicate.json`, `policy-lists-unordered.json`, `policy-override-entry-duplicate.json`, `policy-types-given.json`, `minimal.json` and `maximal.json` of `init` among them (the order of R52 keeps `scopes` before `types`; `init` lists no default for `policy.scopes`), and every case of `config_show` other than the nine above. A case on `main` outside the nine that would change stops the task until the maintainer extends the authorisation (Q11, Q12).
  - Tests first: one new contract case per outcome, written from this specification before the code. `validate`, each with `config`: the project policy with the three lists, and a scope and a branch type outside it with `expected` sorted (AC41); a section `policy` without the three lists, the defaults at `/policy/scopes` and `/policy/types`, and a task refused for a project without areas (AC42); both sources, and `policy: null` beside a project policy (AC43); the seven sections of AC44, one case each, the one with several errors fixing their order; a flag and an environment variable that give a policy, and no policy at all (AC45). `validate` without `config`: a repeated entry and empty types in the policy of the input, empty scopes and areas accepted (AC46); a `commit_scope` outside the policy in the YAML and the Markdown form, the default policy listed for a set that holds only a living specification, a project policy, a superseded specification (AC47). `config show`: `policy.scopes` with the source `default`, sorted, and as given from a project file (SPEC-0004 AC46). `validate` and `init`: 257 areas and 257 scopes refused with `config_schema`, 256 accepted (SPEC-0004 AC47). `init`: a repeated scope refused with `policy_entry_duplicate` before a repeated type; a project file with `scopes`, whose first `policy_set` holds no scope and whose `meta.defaults_applied` names none. Unit tests: the lists `validate` reads equal those `genesis` records for the same section; the guide of `init` holds the three commented keys.
  - Verification: contract test, TDD.
  - Release note: `changes/540.breaking.md` beside `changes/540.feature.md`: the change is marked breaking, with `!` in the commit header that carries it and in the title of the pull request, since `validate` refuses projects and inputs it accepted before (#540, decided by the maintainer on 2026-12-28). Added with the code, for a project lead: `wayloop validate` now checks commit types, scopes and areas against the policy of the project in `wayloop.toml`, with `policy.scopes` as a new key, and no longer against the policy of the Wayloop repository when the project has its own; a project that gave `policy` in the input beside its file must drop one of the two; a list of the policy with a repeated entry is now refused by `validate` too.
  - Depends on: #538 (merged). Q8 to Q13 are answered and the counter-review of 2026-12-27 is applied (#540, decided by the maintainer on 2026-12-27 and 2026-12-28).
  - Size: M, at its upper bound: about twenty new contract cases; if the change passes 800 lines, the contract part (the key, the bounds, `config show`, the envelope description, the guide) is committed first on the same branch. Maintainer (crates, contract change: `config/project`, envelope description).

## Verification

- [ ] T27 Review by risk tier of every task with an agent other than the implementer; the
  contract-auditor role on T5, T7 to T10 and T20; every acceptance criterion ticked in
  `spec.md` with the test that proves it; status `Done` set by the maintainer.
