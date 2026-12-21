# SPEC-0004: Tasks

Rules: one task per pull request; it links its issue with `Refs`, and the last task of the issue
uses `Closes`; `[P]` tasks touch disjoint files and can run in parallel; every task names its
verification technique; tick a task only when the targeted checks of what it touches pass
(AGENTS.md, How work is done here, item 5; ADR 0033 C5). Tests are written and committed first,
and fail for the expected reason before the code exists.

Size: S up to about 300 changed lines with tests, M up to about 800. No task is larger.

Merge: a task marked **Maintainer** changes `crates/` or `schemas/` and waits for the
maintainer's confirmation (AGENTS.md, Merging); one with new snapshots under `schemas/` is a
contract change and needs the maintainer's approval. The decisions D1 to D10 and the
decisions record of PQ1 to PQ9 are in `plan.md`; the plan was approved by the maintainer on
2026-12-13 (#54), and no task waits for a decision.

Order (plan, D1): T1, T2, then T3 and T4 in either order, then #5 (SPEC-0001 T20, also after
SPEC-0002 T6a and #50), then T5 and
T6; T7 to T10 when their prerequisites are on `main`, T9 and T10 in parallel. Task numbers follow
that order.

Issues and lanes (plan, Issues and lanes): no new issue. `scripts/sprint.py` places an issue in
one lane only, so the tasks of one issue run one after the other in one lane: T2 then T3 (#56),
T4, T5 then T6 (#55), T7 then T8 (#57).

Prerequisites outside this specification:
- SPEC-0002 T6a (`genesis`) and #50 (the writer) before #5 (plan, PQ8).
- SPEC-0002 T9 (#50, the ledger loader) before T7.
- SPEC-0002 T8 (#49, `next_steps`), SPEC-0002 T10 (part of #51, replay and the state) and #52
  (the active rulings, `ruling_revoked`) before T8.

## Tests (written first where they pay)

No task of this specification holds tests alone: each task below lists its tests under "Tests
first", committed first on its branch. Contract cases go to `tests/contract/<command>/v1/`
with input hashes computed apart (`tests/contract/README.md`); until T10, they run through the
existing runner `crates/wayloop-cli/tests/contract.rs`, which each task extends as plan D9
states.

## Implementation

- [x] **T1 Define every command once in the registry, with `version` and `steps` in the envelope**
  - Covers: R4, R9, R19, R38 (the cases and the examples); Q2, Q12; AC3, AC16, AC40, and the
    examples clause of AC36; plan D2, D3, D5. Issue: `Closes #54`.
  - Files: `crates/wayloop-schemas/src/contract/{registry,mod,embedded}.rs` (`CommandEntry` and
    the macro of the list), `crates/wayloop-schemas/src/commands/{mod,version,steps}.rs`,
    `crates/wayloop-schemas/src/lib.rs`, `crates/wayloop-schemas/snapshots/commands/`,
    `schemas/commands/version/`, `schemas/commands/steps/`,
    `crates/wayloop-core/src/command/{mod,bounds,version,steps}.rs` (from `command.rs`),
    `crates/wayloop-core/src/artifacts/locations.rs` (the bounds moved out, Q12),
    `crates/wayloop-core/src/lib.rs`, `crates/wayloop-cli/src/main.rs`,
    `crates/wayloop-cli/tests/contract.rs` (a loop over every command version of the registry),
    `crates/wayloop-schemagen/src/{lib,tools}.rs`, `tests/process/test_schema_snapshots.py`,
    `tests/contract/{validate,version,steps}/v1/` (`minimal.json`, `maximal.json`),
    `tests/contract/README.md`, `specs/0004-cli-and-contracts/spec.md` (the paragraph that names
    the module of `MAX_INPUT_BYTES`, `MAX_INPUT_NESTING` and `counted_bytes`, now
    `wayloop_core::command`), `docs/en/reference/version.md`, `zensical.toml` and the Italian
    editions, `changes/`.
  - Tests first: the registry lists `validate`, `version` and `steps` once each, with the
    attributes of their rows of section Commands, `changes` empty for each; the core enum
    `Command` has exactly the entries of the registry; the runner reads the cases of every
    command version of the registry and fails on a folder of `tests/contract/` that names no
    entry; for each version, `readOnlyHint` is true exactly when `changes` is empty,
    `destructiveHint` equals `destructive`, `idempotentHint` equals `idempotent`, `_meta` holds
    the version and the status `preview`, and the examples equal the inputs of `minimal.json`
    and `maximal.json`; `wayloop nope` prints an envelope with `command` `nope`, the code `usage`
    and exit code 2, and `wayloop config nope` one with `command` `config`; `wayloop version` and
    `wayloop steps` print an envelope with `data` and exit code 0, and `wayloop --version`
    prints the envelope of `wayloop version` byte for byte; `just generate` writes the snapshots
    and manifests of the two new commands and a second run changes no byte; on a base fixture
    where `commands/version` v1 is released (`introduced_in` set, or a tag), renaming an output
    member without a new version fails `schema_snapshots.py --diff-against`; `MAX_INPUT_BYTES`,
    `MAX_INPUT_NESTING` and `counted_bytes` have one definition, in `command::bounds`.
  - Verification: TDD, contract test.
  - Depends on: the approval of this plan.
  - Size: M. Maintainer (crates, contract change).

- [x] **T2 Resolve the configuration in the core and add `config show` through the entry point**
  - Covers: R7 (the user file accepts personal keys only), R13, R33, R34 (the checks of the
    core: contracts, `foreign_values`, `<name>_env`, the bounds of the environment and flag
    layers), R35 (the map of variables and the checks of the generator), R36 (resolution,
    precedence, the warning `user_config_absent`), R41; section Configuration; AC8, AC31, AC33;
    AC9 through the entry point; AC32 for the clauses on the document; AC43 and the
    `<name>_env` clause of AC45, ticked by #56 (PQ5); plan D7. The layers argument of R36, class
    2 of R40 and plan D6 moved into T3 (split below). Issue: `Refs #56`.
  - Interim behaviour: until T3, the command line passes empty layers, so every command runs on
    the defaults only and `wayloop config show` lists every key with the source `default`; the
    reference pages and the release fragment of the configuration come with T3.
  - Files: `crates/wayloop-schemas/src/config.rs` (`Configuration`, reusing `LimitsChange`,
    `BudgetsChange` and `LedgerBudgetsChange` of `event/machine.rs`; the entry of a
    configuration file; the layers), `crates/wayloop-schemas/src/commands/config_show.rs`,
    `crates/wayloop-schemas/src/contract/{registry,mod}.rs` (area `config`, the entry
    `config_show`), `crates/wayloop-schemas/src/lib.rs`,
    `crates/wayloop-schemas/snapshots/{config,commands/config_show}/`, `schemas/config/project/`,
    `schemas/config/user/`, `schemas/commands/config_show/`,
    `crates/wayloop-core/src/config/{mod,layers,environment,resolve,limits}.rs` (`limits.rs`
    defines the defaults and minimums, or imports them if SPEC-0002 T6a defined them first),
    `crates/wayloop-core/src/command/{mod,config_show}.rs`, `crates/wayloop-core/src/lib.rs` (the
    input argument as a value, a text or an unreadable input with its reason, the layers
    argument and class 2, plan D6), `crates/wayloop-cli/src/main.rs`
    (empty layers), `crates/wayloop-schemagen/src/lib.rs` (the check of R35),
    `crates/wayloop-cli/tests/contract.rs` and `tests/contract/README.md` (the member `config`;
    such cases go to the entry point only), `tests/contract/config_show/v1/`,
    `docs/en/reference/errors.md`, `docs/en/concepts/architecture.md` and their Italian editions.
  - Tests first: a project key in the user layer, `approvers` and the section `project`
    included, is refused with `config_not_personal`, the reason `conflict`, its pointer and no
    `fix` (AC8); `WAYLOOP_LIMITS_ATTEMPTS` in the environment layer gives the value with the
    source `environment` (AC9); `data.values` sorted by key with the sources of AC31, the
    unset budgets in `data.unset`, `channel.read_only` false and `channel.output_budget_tokens`
    with the source `default`, and the value of a `<name>_env` variable nowhere in the envelope;
    the clauses of AC32 on `limit`, a `foreign_values` entry of a date and of `nan`, a user
    section `limits` without `source`, and an environment layer beyond `MAX_DOCUMENT_BYTES`
    counted bytes; every clause of AC33, among them the generator refusing a test schema with
    the root key `limits_extra`; a list key replaced whole by a higher layer, and each layer
    winning in turn as the higher ones are removed (AC34, first two clauses, as unit tests);
    a value of `limits` below its minimum refused with `limit_range` at its pointer; `--set`
    given twice for one key, as a flags layer, refused with `duplicate` at `/flags/1/key`; a
    refused user layer gives `version`, `steps` and `validate` one warning `user_config_ignored`
    with `found` and the reason of the first error, while `config show` returns the errors; a
    user layer absent with `no_home` gives `user_config_absent`; two inputs that differ only in
    an environment value have the same `meta.input_hash` (AC43); a `token_env` set to
    `WAYLOOP_TOKEN` in a test section gives `config_schema` with `syntax`, and `MY_TOKEN` is
    accepted (AC45, first clause); a case with `config` is sent to the entry point and not to
    the binary.
  - Examples: replaces the hand-written minimal and maximal inputs of section config show of
    `spec.md` with links to `tests/contract/config_show/v1/minimal.json` and `maximal.json`
    (R38; #54, decided by the maintainer on 2026-12-17).
  - Verification: TDD, contract test.
  - Depends on: T1; D6, D7.
  - Size: M; if it is larger, the layers argument and class 2 move into T3 (plan, Risks).
    Maintainer (crates, contract change).
  - Split applied (#56, by the size rule above, on 2026-12-20): T2 delivered the contracts
    `config/project`, `config/user` and `commands/config_show`, the resolution in the core, the
    check of R35 in the generator and the contract cases of `config show`. The input argument as a
    value, a text or an unreadable input, the layers as the fifth argument of the entry point,
    class 2 of R40 (`user_config_ignored` for `version`, `steps` and `validate`, the refusal of
    every other command) and the member `config` of the cases moved into T3, with their tests of
    this task and `docs/en/concepts/architecture.md`.

- [x] **T3 Read the configuration files and the environment on the command line**
  - Covers: R7 (the places of the files), R34 (the runtime: TOML within `MAX_FILE_BYTES`,
    `MAX_DOCUMENT_BYTES` and `MAX_NESTING`, lines, `foreign_values`, `open_regular` without a
    final link for `wayloop.toml` and with one for the user file), R35 (the command line passes
    every `WAYLOOP_` variable and no other), R36 (the layers reach every command; `no_home`),
    R39 (`--set` and its usage error without `=`); section Configuration (`$XDG_CONFIG_HOME`,
    `~/.config`, `%APPDATA%`); AC32 for the clauses on the file; AC9 end to end; plan D8.
    Issue: `Closes #56` (AC8, AC9, AC31, AC32, AC33, AC43, AC45 for the `<name>_env` clause).
  - Files: `crates/wayloop-runtime/src/{config,toml}.rs`, `crates/wayloop-runtime/src/lib.rs`,
    `crates/wayloop-runtime/Cargo.toml`, `Cargo.lock`, `deny.toml` if the licence list needs it,
    `crates/wayloop-runtime/tests/config.rs`, `crates/wayloop-cli/src/main.rs`,
    `crates/wayloop-cli/tests/config.rs`, `crates/wayloop-cli/tests/contract.rs` (the binary runs
    in a temporary working directory, with an empty home folder and no `WAYLOOP_` variable),
    `docs/en/reference/{configuration,config-show,command-line}.md`,
    `docs/en/project/dependencies.md` if the dependency needs a note, `zensical.toml` and the
    Italian editions, `changes/`.
  - Tests first: a `wayloop.toml` larger than `MAX_FILE_BYTES` gives `length` with `source`
    `{file: "wayloop.toml"}` and no line; a `wayloop.toml` that is a symbolic link gives
    `input_unreadable`, `state` and exit code 3; a file nested deeper than `MAX_NESTING` gives
    `syntax`, the receiver stopping the parser at the bound, under a small stack; a TOML date and
    `nan` reach the core as `foreign_values`; the lines of the project file are those of its
    keys; a user file under `$XDG_CONFIG_HOME` when it is absolute, else `~/.config`, else
    `%APPDATA%` on Windows; neither variable nor home folder gives the user layer `absent` with
    `no_home`; `wayloop config show` with `WAYLOOP_LIMITS_ATTEMPTS=4` reports the value with the
    source `environment`; only `WAYLOOP_` variables reach the engine; `--set limits.attempts`
    without `=` prints a usage envelope and exits with 2; a refused `wayloop.toml` refuses
    `version` with `config_schema` and exit code 1, since only a refused user file is ignored
    by `version`, `steps` and `validate` (R36, Q15 (4)), and `config show` returns its errors;
    the contract cases pass with the binary run in a working directory without `wayloop.toml`,
    an empty home folder and no `WAYLOOP_` variable.
  - Examples: `docs/en/reference/config-show.md` takes its minimal and maximal inputs from the
    cases `tests/contract/config_show/v1/minimal.json` and `maximal.json` of T2, and section
    config show of `spec.md` keeps the links T2 wrote, with no hand-written input
    (R38; #54, decided by the maintainer on 2026-12-17).
  - Verification: contract test, end-to-end.
  - Moved from T2 (split of 2026-12-20): the input argument as a value, a text or an
    unreadable input with its reason, and the layers as the fifth argument of the entry point (plan
    D6), class 2 of R40, the member `config` of the cases sent to the entry point only, and their
    tests of T2: a refused user layer gives `version`, `steps` and `validate` one warning
    `user_config_ignored` with `found` and the reason of the first error, while every other
    command is refused; a case with `config` is sent to the entry point and not to the binary.
  - To decide in this task (review of #56, 2026-12-20): the form in which the layers carry a
    configuration file the runtime could not open (`input_unreadable` with the reason `state`:
    a symbolic link for `wayloop.toml`, a file that is not regular), since the entry of a file
    has the formats `document`, `unreadable` and `absent` only; and `Schemas::embedded()` of
    `wayloop_core::config`, which loads the two schemas and rebuilds the index of keys at each
    call, built once for the process, as an index of identifiers is (AGENTS.md, one source).
  - Depends on: T2; D8; the security-reviewer role on `toml_parser`. Not parallel with T4 (both
    change `crates/wayloop-cli/src/main.rs`); either may go first.
  - Size: M. Maintainer (crates); security review (dependency).
  - Settled in this task (#56, 2026-12-21): `Schemas::embedded()` loads the two schemas and
    builds the index of keys once for the process (`OnceLock`), and every call shares it. The
    entry point is `run(command, input, context, layers)` with `Input` a value, a text or an
    unreadable input with its reason; the ledger argument of D6 comes with T7, before the layers.
  - Questions raised by the implementation, answered (#56, decided by the maintainer on
    2026-12-21), each written into the specification at its place:
    - T3-Q1. A configuration file the runtime found and did not open is the format `unopened`
      of its entry, with no other member, refused with `input_unreadable`, reason `state`
      (R34, section config show).
    - T3-Q2. A `WAYLOOP_` variable whose name or value is not Unicode text is passed by its name
      only in `unreadable_variables`; the core refuses it with `input_unreadable`, reason
      `state`, at `/environment`, naming the variable and never its value; `config show` reports
      it the same way; the channel decides nothing (R35, section config show).
    - T3-Q3. A home folder that is set but not an absolute path is absent, as for
      `XDG_CONFIG_HOME`; the message of `user_config_absent` says that no home folder holds an
      absolute path (section Configuration).
    - T3-Q4. A value without a JSON form in a list is null in its place, with one error naming
      it: the schema reports no second error at a pointer of `foreign_values` (R34).
  - Review of #56 (2026-12-21), fixed in the same pull request: the path of a header counted
    for every pair under it (B1); every format of a project file in `expected` (B2); one message
    per file not opened (S3); the message of the parser quoted in a `syntax` error (S4); the
    feature `unsafe` of `toml_parser` banned in `deny.toml`; the memory of a parse and the limit
    of `open_regular` on Windows stated; the command line keeps only the `WAYLOOP_` variables.

- [x] **T4 Pass the settings of the channel in the context and check every command in the order of R40**
  - Covers: R1, R3, R8, R12 (the member `meta.revision` and its setter; the commands that read
    state set it from T7), R18, R19 (`person_only` exposed only on an interactive terminal),
    R25, R26 (`PlannedChange` and `data.changes`), R40 (classes 1 to 6, and the place of 7 to
    10, class 9 checked by SPEC-0002 T9, which verifies AC39 under PQ1); R5; section Interfaces (the context members `read_only` and
    `person_terminal`); `--dry-run` and `person_terminal` on the command line (standard input is
    a terminal); AC15, AC38, AC42 (the order of the classes; an unknown version and text that is
    not JSON give `enum` then `syntax`); class 3 tested with a `person_only` entry made in the
    test, the `ledger_recover` clauses of AC45 being verified by SPEC-0003 (PQ1). Issue:
    `Refs #55`.
  - Files: `crates/wayloop-schemas/src/envelope.rs` (`meta.revision`),
    `crates/wayloop-schemas/src/planned.rs`, `crates/wayloop-schemas/src/lib.rs`,
    `crates/wayloop-schemas/snapshots/envelope/result/`, `schemas/envelope/result/`, the output
    snapshots of every command (the envelope they embed),
    `crates/wayloop-core/src/command/{mod,checks}.rs`, `crates/wayloop-core/src/lib.rs` (plan
    D6), `crates/wayloop-cli/src/main.rs`, `crates/wayloop-cli/tests/contract.rs`
    and `tests/contract/README.md` (the members `context.read_only` and
    `context.person_terminal`; a `person_only` case goes through the entry point only until T10),
    `tests/contract/{validate,version,steps,config_show}/v1/`,
    `docs/en/reference/{errors,command-line}.md`, `docs/en/concepts/architecture.md` and the
    Italian editions, `changes/`.
  - Tests first: one unknown and one missing member give `error` with both errors, no `data`
    and exit code 1 (AC15); every case gives an envelope with `command`, exactly one of `data`
    and `error`, the three lists of `diagnostics` and the members of `meta`, every default
    listed (AC38); a request that fails classes 1 to 6 at once reports the first class only,
    and removing the faults in order reveals each class with its code (AC42 for the commands
    that exist); a registry entry made in the test that changes files is refused in read-only
    mode with `read_only`, `state` and the pointer `""`, and with `--command-version 9` the
    report holds only `enum`; `channel.read_only` of a layer sets read-only mode and the context
    wins over it; a `person_only` entry made in the test is refused with `person_only` without
    `person_terminal` and runs with it; a dry run of a command that changes nothing gives its
    data with `meta.dry_run` true; `PlannedChange` serialises in its three forms and refuses
    any other; `meta.revision` is absent for `validate`, `config show`, `version` and `steps`.
  - Verification: contract test, TDD.
  - Depends on: T2. Not parallel with T3.
  - Size: M. Maintainer (crates, contract change).
  - Built in this task (#55, 2026-12-21): the classes 1 to 4 of R40 in
    `wayloop_core::command::checks`, which read the attributes of a command from its registry
    entry, so that the entries made in the tests check classes 3 and 4 before a command that
    changes anything or is `person_only` exists; the read-only mode of the layers is the value
    of `channel.read_only` in the configuration that class 2 resolves, so a refused user file
    that `version`, `steps` or `validate` ignore sets no mode. The command line has no flag for
    `read_only` (R39 lists `--command-version`, `--dry-run` and `--set` only): read-only mode
    reaches it through `channel.read_only`.
  - Question raised by the implementation (#55, 2026-12-21), open for the maintainer:
    - T4-Q1. Plan D9 sends the cases of a `person_only` command through the entry point only;
      it does not say where a case that gives `context.read_only` or `context.person_terminal`
      runs, members the command line has no flag for. Options: (a) the entry point only, as for
      `config` (implemented, `tests/contract/README.md`); (b) the binary too, without the
      member, which agrees only while the member changes nothing for the command of the case.
      Recommendation: (a), since a case sent to the binary without a member of its request is
      another request, and the rule holds for the commands that change state when they come.

- [ ] **T5 Bound and report errors under one set of rules, with exit codes from one table**
  - Covers: R2, R11, R21, R22 for every command; R23 (the table of `wayloop-schemas` and the
    function of the exit code), R24 (the property of `stop_reason` and `hold_reason`); sections
    Errors and Exit codes; AC1, AC2, AC7, AC18, AC19, AC20, AC21 (on the codes that exist in code, PQ6),
    AC22 (the property of `stop_reason`), AC42 (the exit code clauses); plan D4. Issue:
    `Refs #55`.
  - Files: `crates/wayloop-schemas/src/codes.rs` (the macro for `Code` and `FoundCode<T>`, every
    code and the table), `crates/wayloop-schemas/src/{error,envelope,state,lib}.rs`,
    `crates/wayloop-core/src/artifacts/codes.rs`, `crates/wayloop-core/src/state/codes.rs` and
    `crates/wayloop-core/src/command/mod.rs` (re-exports), `crates/wayloop-core/src/command/bounds.rs`,
    `crates/wayloop-core/tests/exit_codes.rs`, `crates/wayloop-core/tests/input_hash.rs`,
    `tests/contract/{validate,version,steps,config_show}/v1/` (new cases only),
    `.github/workflows/ci.yml` (the property test of AC7 on `windows-latest`),
    `scripts/error_codes.py`, `tests/process/test_error_codes.py`, `justfile` (the recipe
    `process`), `docs/en/reference/errors.md` and its Italian edition, `changes/`.
  - Rule for later tasks: every task that implements a code adds it to the table of
    `wayloop_schemas::codes` in the same pull request (PQ6).
  - Tests first: every code of the table gives the exit code of its row of its section Errors
    (AC21); the process test reports a code named in the section Errors of a specification and
    missing from the code, and passes when it is added; a report
    with `command_input` and `input_unreadable`, or with a code missing from the table, becomes
    `internal_error` with exit code 5; the stop property of every `stop_reason` value equals the
    list of R24, and a `hold_reason` value has it exactly when the table Holds of SPEC-0002 needs
    an act of a person (AC22); a fixture envelope of a command that runs the loop with
    `approval_required` gives 4, with `awaiting_checks` only 0; each typed code keeps the shape of
    its `found`; for each command, three independent errors (AC1), `REPORT_ERRORS_MAX` plus 50
    unknown members with `errors_omitted` 50 and three with 0 (AC18), the `fix` and quoting
    clauses of AC19, the bounds of AC20 with exactly 4,095 bytes left unread; every field of a
    golden input changed or left out in turn gives a pointer the client can act on (AC2); the
    same input with keys in other orders gives one `input_hash` (AC7).
  - Verification: TDD, property test, contract test.
  - Depends on: T4; runs after #5, which adds codes to the files it moves. Same lane as T6
    (#55), before it.
  - Size: M; if it is larger, the move of the codes into the table lands first, with no change
    of behaviour, as a pull request with `Refs #55`. Maintainer (crates).

- [ ] **T6 Take the input of a command from flags generated from its input schema**
  - Covers: R16 (the command line), R39 (the three forms, flags generated one to one from the
    input schema of the requested version, the type rule of R35, no flag for a member of
    objects, the generic flags, usage errors, one envelope on standard output, the message on
    standard error with control and ignorable characters escaped and nothing there for exit
    codes 0 and 4, the generator refusing a colliding member); the rules of AC37 and AC44,
    tested on `validate`, whose literal clauses #57 verifies (PQ4). Issue: `Closes #55` (AC1,
    AC2, AC7, AC15, AC18 to AC21, AC22 for the property of `stop_reason`, AC38, AC42 except the
    request for a command that changes the ledger).
  - Files: `crates/wayloop-cli/src/{main,flags}.rs`, `crates/wayloop-cli/tests/flags.rs`,
    `docs/en/reference/command-line.md` and its Italian edition, `changes/`.
  - Tests first, on `validate` (`language`, a string; `adrs`, a list of integers; `documents`, a
    list of objects): `--language en` with `--adrs 9 --adrs 10` and the same input through
    `--input -` give the same envelope; flags with `--input -`, `--language` given twice, an
    unknown flag, `--adrs nine` and `--documents x` each print a usage envelope and exit with 2;
    a control character in a path shows escaped on standard error and the envelope holds no
    path; standard error is empty on success; a test input schema with a member `set` or
    `dry_run` makes the generator fail naming the member and the flag; the gathered form of
    `validate` (paths, `--base`) keeps working, and a path given with a flag of its input
    members is a usage error.
  - Verification: end-to-end, TDD.
  - Depends on: T5 (same lane, #55) and #5 (both change `crates/wayloop-cli/src/main.rs`).
  - Size: M. Maintainer (crates, adapter).

- [ ] **T7 Page a list within the output budget, with `history`**
  - Covers: R6, R12 (set by the commands that read state), R20 (the ledger argument, the result
    of the load with its errors, plan D6; the command line loads the ledger when the entry reads it), R27 (`Page`,
    `BYTES_PER_SIZE_TOKEN`, `DEFAULT_OUTPUT_BUDGET`, `MIN_OUTPUT_BUDGET`, the context member
    `output_budget`, the minimum from the context and from a layer at class 2; T7 imports
    `DEFAULT_OUTPUT_BUDGET` and `MIN_OUTPUT_BUDGET` from `wayloop_core::config`, where T2 defined
    them with the values of R27 as `SizeTokens`, and its measure confirms them or stops,
    `output_truncated`, `default_output_budget`), R30; the measure of the empty page (plan,
    Measure of the empty page); AC4, AC28; AC25 except its `status` clause; AC37 for `history`
    (PQ4); plan D6. Issue: `Refs #57`.
  - Files: `crates/wayloop-schemas/src/{page,tokens,lib}.rs`,
    `crates/wayloop-schemas/src/commands/history.rs`, `crates/wayloop-schemas/src/contract/registry.rs`,
    `crates/wayloop-schemas/snapshots/commands/history/`, `schemas/commands/history/`,
    `crates/wayloop-core/src/command/{mod,page,history}.rs`, `crates/wayloop-core/src/config/resolve.rs`
    (the minimum from a layer), `crates/wayloop-core/src/lib.rs`, `crates/wayloop-cli/src/main.rs`,
    `crates/wayloop-cli/tests/contract.rs` and `tests/contract/README.md` (`context.output_budget`,
    `ledger`), `tests/contract/_ledgers/`, `tests/contract/history/v1/`,
    `docs/en/reference/{history,errors}.md`, `zensical.toml` and the Italian editions, `changes/`.
  - Tests first: the measure of the empty page against `MIN_OUTPUT_BUDGET` (stop and ask the
    maintainer if it exceeds it); on a ledger of 1,000 events, `returned` is the largest count
    whose envelope fits, `total` is 1,000, the warning has `/offset` and `fix` `offset` plus
    `returned`, and following each `fix` lists every event once, in order (AC25, property test);
    an offset at or beyond the total gives no item, no warning and no error; a budget smaller
    than one event gives one event with the warning; a budget below `MIN_OUTPUT_BUDGET` in the
    context gives `command_input`, `range`, pointer `""`, and in the user layer
    `config_schema`, `range` at `/user/document/channel/output_budget_tokens` for `config show`
    and the warning `user_config_ignored` for `version`; no budget anywhere lists
    `DEFAULT_OUTPUT_BUDGET` with `default_output_budget`; an output larger than the budget is
    cut with a way to page (AC4); `history` with `issue` 12 and `kinds` [`ruling_recorded`]
    gives those events as recorded, `from_seq` 10 and `to_seq` 5 give `conflict` at `/to_seq`,
    and two clock times on one revision give one envelope (AC28); `meta.revision` is the hash of
    the last valid event; `history` with three unknown members lists them (AC1, AC18, AC19);
    `wayloop history --issue 12` and `--input -` with `{"issue": 12}` give one envelope, and
    `--issue 12 --input -`, `--issue 12 --issue 13` and `--issux 12` exit with 2 (AC37, PQ4).
  - Examples: replaces the hand-written minimal and maximal inputs of section history of
    `spec.md` with links to `tests/contract/history/v1/minimal.json` and `maximal.json`
    (R38; #54, decided by the maintainer on 2026-12-17).
  - Verification: TDD, property test, contract test.
  - Depends on: T4, T3, T6 (the flags of AC37); SPEC-0002 T9 (#50).
  - Size: M. Maintainer (crates, contract change).

- [ ] **T8 Report the next steps, the status and the rulings**
  - Covers: R28, R29, R31; AC22 for `next` and `status`, AC23 and AC24 for `status`, AC25 for
    its `status` clause, AC26, AC27, AC29, AC34 except `init`; AC44 for `next` (PQ4).
    Issue: `Closes #57`.
  - Files: `crates/wayloop-schemas/src/commands/{next,status,rulings}.rs`,
    `crates/wayloop-schemas/src/contract/registry.rs`,
    `crates/wayloop-schemas/snapshots/commands/{next,status,rulings}/`,
    `schemas/commands/{next,status,rulings}/`,
    `crates/wayloop-core/src/command/{mod,next,status,rulings}.rs`, `crates/wayloop-core/src/lib.rs`,
    `tests/contract/_ledgers/`, `tests/contract/{next,status,rulings}/v1/`,
    `docs/en/reference/{next,status,rulings}.md`, `zensical.toml` and the Italian editions,
    `changes/`.
  - Tests first: `next` on the fixture of SPEC-0002 AC117 with `verifiers` [A, B] equals
    `next_steps` byte for byte and appends nothing; a repeated verifier gives `duplicate`,
    `free_workers` -1 gives `range`; a broken ledger gives only the stop `ledger_broken` and a
    warning naming the first broken event (AC26); `status` with `issue` 12, 99 and none, with
    the counts of SPEC-0003 R25 and no plan or gate (AC27); `next` and `status` exit with 0 with
    stops that wait for a person (AC22); `status` in read-only mode and in a dry run returns its
    data (AC23, AC24); a budget below the minimum in the user file refuses `status` (AC25);
    three rulings with one revoked, `include_revoked`, and a milestone filter on the latest plan
    (AC29); the layers of AC34 with `status`, `version`, `steps`, `validate` and `config show`,
    except `init`; each command with three unknown members (AC1, AC18, AC19);
    `wayloop next --free-workers 2 --input -`, `--free-workers two` and `--verifiers x` exit with
    2 (AC44, PQ4).
  - Examples: replaces the hand-written minimal and maximal inputs of sections next, status
    and rulings of `spec.md` with links to the cases `minimal.json` and `maximal.json` of
    `tests/contract/{next,status,rulings}/v1/` (R38; #54, decided by the maintainer on 2026-12-17).
  - Verification: contract test, TDD.
  - Depends on: T7, T6; SPEC-0002 T8 (#49) and T10 (part of #51); #52.
  - Size: M; if #52 lags, `rulings` follows `next` and `status` in the same branch, which waits.
    Maintainer (crates, contract change).

- [ ] **T9 Report the cost of executor calls by issue, phase, role and executor**
  - Covers: R10, R32; the cost totals type shared with `ledger/summary` (plan, Contract
    changes); AC6, AC30, AC41. Issue: `Closes #163`.
  - Files: `crates/wayloop-schemas/src/commands/cost.rs`, the cost totals type in
    `crates/wayloop-schemas/src/` (beside the summaries if #52 placed them),
    `crates/wayloop-schemas/src/contract/registry.rs`, `crates/wayloop-schemas/snapshots/commands/cost/`,
    `schemas/commands/cost/`, `crates/wayloop-core/src/command/{mod,cost}.rs`,
    `crates/wayloop-core/src/lib.rs`, `tests/contract/_ledgers/`, `tests/contract/cost/v1/`,
    `docs/en/reference/cost.md`, `zensical.toml` and the Italian editions, `changes/`.
  - Tests first: on a ledger fixture the totals equal the sum of the events in the range
    (AC6); calls of issues 3 and 12 in EUR and USD grouped by issue, with `amounts` sorted by
    currency and `data.total` equal on every page to the sum of every page; a call without an
    issue first; `group_by` [`issue`, `role`] ordered by issue then role; `from` not before `to`
    gives `conflict` at `/to`; `group_by` [`issue`, `issue`] gives `duplicate` (AC30); amounts of
    two currencies never summed; `meta.revision` of `status`, `history`, `rulings`, `cost` and
    `next` is the hash of the last event, absent for `validate`, `config show`, `version` and
    `steps`, and the last valid event on a broken ledger (AC41, its clauses on `next`, `status`
    and `rulings` once T8 is on `main`, when #163 closes); `cost` with three unknown members
    (AC1, AC18, AC19).
  - Examples: replaces the hand-written minimal and maximal inputs of section cost of
    `spec.md` with links to `tests/contract/cost/v1/minimal.json` and `maximal.json`
    (R38; #54, decided by the maintainer on 2026-12-17).
  - Verification: TDD, contract test.
  - Depends on: T7 (paging and the ledger argument). Not parallel with T8, since both change
    `contract/registry.rs` and the dispatch of `lib.rs`: the two run one after the other in
    either order. Parallel with T10 (disjoint files).
  - Size: M. Maintainer (crates, contract change).

## Adapters and documentation

- [ ] **T10 Run every contract case through one runner on every channel of its list**
  - Covers: R14, R15, R16, R17, R20 (parity for one loaded ledger), R37, R38 (the runner fails
    on a missing case); section Contract runner; AC10, AC11, AC12, AC13, AC17, AC35, AC36 (the
    runner clause; the examples clause is T1); the pseudo-terminal of R37 through `portable-pty`
    on Unix and Windows, or, if it fails the security review or does not build with Rust 1.89 (the minimum supported version raised from 1.85: #50, decided by the maintainer on 2026-12-20)
    under resolver 3, through the entry point only on Windows, the task recording which rule
    applied (PQ9); plan D9, D10. AC14 is verified by #222 (PQ2). Issue: `Closes #221`.
  - Files: `crates/wayloop-contract-runner/` (new crate: `Cargo.toml`, `src/{lib,case,channels,checks}.rs`,
    `tests/contract.rs`, `README.md` with the rule of PQ9 that applied), `Cargo.toml` (workspace
    members), `Cargo.lock`, `docs/en/project/dependencies.md` for `portable-pty`,
    `crates/wayloop-cli/tests/contract.rs` (moved), `tests/contract/README.md`,
    `scripts/check_core_io.py` if its crate list needs the new crate,
    `docs/en/concepts/architecture.md` and its Italian edition.
  - Tests first: every case gives the same envelope through the entry point and the command line
    in-process, and the binary through a file and through standard input, byte for byte with
    `envelope_json` (AC10); an envelope with a clock time, a host name or an absolute path fails
    with its pointer, and two clock times on one revision give one envelope (AC11); a refused
    input carries the same envelope in every native error form of the list (AC12); a channel
    that drops an output member fails naming the channel and the pointer (AC13); one ledger
    loaded from two worktrees gives one `status` envelope (AC17); two working directories and
    two home folders give one envelope; a driver writing its path into a message and a channel
    reporting exit code 0 for a refused envelope fail naming the channel; a `person_only` entry
    made in the test is routed to the entry point with `person_terminal` and to the binary under
    a pseudo-terminal only, and the cases of `init` run with every other case; a case with
    `config` reaches only the entry point, the command line in-process and the MCP driver when
    it exists, and the binary runs the others without `wayloop.toml`, with an empty home folder
    and no `WAYLOOP_` variable (AC35); a command version without `minimal.json` or
    `maximal.json` fails naming the command and the case (AC36).
  - Verification: contract test.
  - Depends on: T8 (`status`, for AC17 and AC11); D10; the security-reviewer role on
    `portable-pty` and a build with Rust 1.89, which decide the rule of PQ9. Parallel with T9
    (disjoint files).
  - Size: M. Maintainer (crates).

The reference pages, the Italian editions and the release fragments are part of each task above,
so that no task leaves documentation behind (AGENTS.md, Documentation stays in sync).

## Verification

- [ ] **T11 Review by risk tier and tick every acceptance criterion in its issue**
  - Covers: every requirement and acceptance criterion of SPEC-0004 against the table of plan,
    Test strategy. The decisions of 2026-12-13 are already in `spec.md` (plan, Decisions
    record).
  - Files: none of the code; the bodies of #54, #55, #56, #57, #163 and #221 through
    `scripts/roadmap.py edit`, as the criteria are ticked.
  - Tests first: none.
  - Verification: one `reviewer` pass with the `simplifier` lens on each substantial task, a
    `contract-auditor` pass on T1, T2, T4, T5, T7, T8 and T9, a separate `simplifier` pass on
    each task that touches the pure crates; every finding fixed in the same pull request.
  - Depends on: each task, as it lands.
  - Size: not measured in code. Small tier for the edits of issue bodies.
