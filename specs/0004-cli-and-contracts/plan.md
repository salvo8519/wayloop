# SPEC-0004: Plan

| | |
| --- | --- |
| Status | Approved by the maintainer on 2026-12-13 (#54) |
| Specification | SPEC-0004, Approved on 2026-12-06 (#53) |
| Issues | #54 (registry and snapshots), #55 (envelope, errors, exit codes), #56 (configuration), #57 (`next`, `status`, `history`, `rulings`), #163 (`cost`), #221 (contract runner); #222 (other channels) stays in M3 |
| Prerequisites | SPEC-0002 T8 (#49), T9 (#50) and T10 (part of #51), and #52 (summaries), before T7 to T10; SPEC-0002 T6a and #50 before #5 (PQ8) |

This plan states how SPEC-0004 is built, in which order, and which choices it makes beside the
specification. The maintainer approved the decisions D1 to D10 with this plan on 2026-12-13
(#54); every task that depends on one names it in `tasks.md`. The questions the plan raised were
decided the same day; section Decisions record lists them, and each answer is written into
`spec.md` at its place in the change that approves this plan. No question remains open.

## Design

### What exists on `main`

The first command, `validate`, built most of the machinery for itself (SPEC-0001 T1 to T5):

- `wayloop_schemas`: `Envelope<D>`, `Meta`, `Diagnostics`, `DefaultApplied`, `Outcome`,
  `ExitCode` (`envelope.rs`); `Error`, `ErrorReport`, `KeptErrors`, `Source`, `Related`
  (`error.rs`); the registry of contracts with `Area` and `Contract` (`contract/registry.rs`),
  embedded snapshots (`contract/embedded.rs`), `REPORT_ERRORS_MAX` and `QUOTED_CHARS`
  (`contract/rules.rs`); `SizeTokens` and `ProviderTokens` (`tokens.rs`); `StopReason`,
  `HoldReason` (`state.rs`); `Limits`, `LimitsChange`, `Budgets`, `BudgetsChange`,
  `LedgerBudgets`, `LedgerBudgetsChange` (`event/machine.rs`).
- `wayloop_core`: the entry point `run(command, input, context)` (`lib.rs`); `Command` with one
  value, `Context` with `dry_run` and `command_version`, `parse_json` with the bounds of #416
  (`command.rs`); `input_hash` and `envelope_json` (`envelope.rs`); the schema interpreter and
  the closeness rule with `MAX_KEY_CHARS` (`schema/`); the bounds `MAX_INPUT_BYTES`,
  `MAX_INPUT_NESTING`, `counted_bytes` and the file bounds (`artifacts/locations.rs`).
- Error codes in five files: `wayloop-schemas/src/error.rs` (32), `wayloop-schemas/src/envelope.rs`
  (3: `usage`, `input_unreadable`, `internal_error`), `wayloop-core/src/artifacts/codes.rs` (24),
  `wayloop-core/src/state/codes.rs` (54, among them `limit_range`, `budget_missing`,
  `revision_stale`), `wayloop-core/src/command.rs` (1: `command_input`); untyped as `Code` or
  typed by the shape of their `found` as `FoundCode<T>`.
- `wayloop_runtime`: `open_regular` with or without a final link (`regular.rs`), the reader of
  a project (`project.rs`), the YAML reader built from parser events with lines, counted bytes
  and nesting (`yaml.rs`).
- `wayloop-cli`: `version` and `steps` printing bare JSON, `validate` with `--input`, paths,
  `--base` and `--command-version`, one envelope for exit codes 1, 2 and 3 (`main.rs`).
- `wayloop-schemagen` and `scripts/schema_snapshots.py`: generation, manifests (`index.json`),
  `--check` and `--diff-against`. A breaking change of a version that no release holds is
  allowed (ADR 0030, amendment of 2026-11-20), so a test of AC3 needs a base where the version
  is released.
- The contract runner `crates/wayloop-cli/tests/contract.rs`: it reads
  `tests/contract/validate/v1/` only, sends each case to the entry point and to the built
  binary through a file and through standard input, and runs the binary with the environment
  of the test process.

No tool definition, configuration reader, TOML parser, paging, exit code table, cost totals
type or ledger loader exists yet. The state fold, `next_steps`, `genesis`, the ledger writer and
loader, replay and the summaries are tasks of SPEC-0002 and SPEC-0003.

### Boundary

Decisions stay in `wayloop-core` (ADR 0028): the order of checks, the resolution of the
configuration, paging, the data of every command. The table from error code to exit code, and
the one function that derives the exit code of an envelope, live in `wayloop-schemas` (R23).
The runtime finds and reads files (the TOML of the configuration, the ledger) and passes JSON
values with their lines. The command line translates arguments into the canonical input, the
context and the layers, and prints the envelope.

### Decisions of this plan

- **D1. Order.** The tasks follow the shortest path to #5 first: T1 (#54), T2 (#56), then T3
  (#56) and T4 (#55) in either order; then #5 (SPEC-0001 T20, after SPEC-0002 T6a and #50, PQ8);
  then T5 and T6, which complete #55; then the commands that read the ledger (T7 to T9) and the
  runner (T10), which wait for SPEC-0002 and SPEC-0003. Section Order of delivery gives the
  reasons.
- **D2. Registry of commands.** `Contract` of `wayloop_schemas::contract` stays the registration
  of the schemas; each command gains one `CommandEntry` beside it, holding the attributes of R19:
  `reads_ledger`; `changes`, a list of `files`, `tracker` and `ledger`, the empty list meaning
  that the command changes nothing; `runs_loop`; `pageable`, the JSON pointer of the list or
  none; `owner`, the specification identifier; `person_only`, `idempotent`, `destructive`,
  `status`. One macro of `wayloop-schemas` lists the entries once and builds the enum `Command` of
  `wayloop-core` from the same list (ADR 0030 G5); adding a command is one line of that list and
  one module. The command line maps its words to an identifier by the longest prefix of words
  that names a registry identifier joined by `_` (`config show` to `config_show`, `ledger
  verify` to `ledger_verify`); when no prefix names one, it prints a usage envelope whose
  `command` is the first word. A command is named only by its words (`config show`), never by
  its identifier written as one word (`config_show`), so that each command has one spelling on
  the command line (#54, decided by the maintainer on 2026-12-17). `wayloop --version` takes the options of `version`, and a usage
  envelope names as `command` the first word given, even when it is an option (#54, decided by the maintainer on 2026-12-17).
- **D3. Annotations, `_meta` and examples derived from the registry.** A function of
  `wayloop-schemagen` (unpublished, at the adapter level) gives, for each command version, the
  annotations `readOnlyHint`, `destructiveHint` and `idempotentHint` and the `_meta` with the
  version and the status, whose keys are `command_version` and `status` (#54, decided by the maintainer on 2026-12-17), from its
  registry entry (R19), and the examples, from its cases
  `minimal.json` and `maximal.json` (R38). It is not a whole tool definition: the inlining
  without `$ref` and the optional values written as `anyOf` with `null` of ADR 0024 stay with
  the adapter that ships tool definitions (SPEC-0016, #222). Nothing is committed: a published
  crate cannot embed files of `tests/`. AC16 and the examples clause of AC36 are verified on the
  output of this function in T1.
- **D4. Codes and their exit codes.** Every code of the five files above moves into one module,
  `wayloop_schemas::codes`, declared by one macro that writes the constant, untyped (`Code`) or
  typed by the shape of its `found` (`FoundCode<T>`), and its row of the exit code table together,
  so that each code is spelt once (AGENTS hard rule, one source). `artifacts/codes.rs`,
  `state/codes.rs` and `command.rs` of the core keep re-exports only. One function of
  `wayloop-schemas` derives the exit code of an envelope from the table and from the stop
  property of R24; a report with codes of two exit codes, or with a code not in the table,
  becomes `internal_error`. The existing kinds of `Outcome` keep working until T5 and are then
  derived from the table. The table holds the codes that exist in code; each task adds the codes
  it implements, and a process test reports every code named in the section Errors of a
  specification and missing from the code (PQ6).
- **D5. The module of the commands.** `crates/wayloop-core/src/command.rs` becomes the folder
  `command/`: `mod.rs` (`Command`, `Context`), `bounds.rs` (`MAX_INPUT_BYTES`,
  `MAX_INPUT_NESTING`, `counted_bytes`, moved from `artifacts::locations` under Q12, with the
  file bounds left where they are; T1 updates the paragraph of `spec.md` that names their
  module), `checks.rs` (the classes of R40), `page.rs` (R27), and one module per command of this
  specification. The data types live in `crates/wayloop-schemas/src/commands/`, one file per
  command, beside the shared `Page` (`page.rs`) and `PlannedChange` (`planned.rs`).
- **D6. Signature of the entry point** (PQ7; R14, R20; ADR 0028 as amended on 2026-12-13). One
  entry point: `run(command, input, context, ledger, layers)`, where `input` is the canonical
  input as a JSON value, its text as received, or an input that could not be read with its
  reason, and `ledger` is the result of loading the ledger with its errors. The core decides the
  whole order of R40: classes 1 to 4 before it reads the input text, class 7 from the errors of
  the load. A channel reads and passes what it read or why it could not; it checks no class. T2
  changes the input argument to this form and adds the layers (R36); T7 adds the ledger argument
  (R20); every caller changes once in each task, and the command line passes empty layers
  between T2 and T3.
- **D7. Configuration.** `wayloop_schemas::config` holds one type `Configuration` with the
  sections of section Configuration and the root key `approvers`; the contracts `config/project`
  and `config/user` are generated from it, the second keeping the personal sections only. The
  sections `limits`, `budgets` and `ledger_budgets` reuse `LimitsChange`, `BudgetsChange` and
  `LedgerBudgetsChange` of `wayloop_schemas::event::machine`, so that a key of the files and the
  member of `limits_set` it becomes are one type. The defaults and minimums of the limits and
  budgets are one table of the core: whichever of T2 and SPEC-0002 T6a (`genesis`) lands first
  defines it, and the other imports it (noted in the tasks of both). The map from
  `WAYLOOP_<SECTION>_<KEY>` to a key is built once from the type, and the check of R35 (unique
  names, no root key that starts with a section name and `_`) is a function over a schema value,
  run by `wayloop-schemagen` and by a test with a test schema (AC33).
- **D8. TOML.** The runtime reads TOML with `toml_parser` of the toml-rs project, an event
  parser with spans, and builds the JSON value itself, as `yaml.rs` does, so that lines, counted
  bytes, `MAX_NESTING` and `foreign_values` follow R34. Counting events alone cannot stop the
  recursion of the parser, so the receiver stops it at `MAX_NESTING` through the boolean that
  `EventReceiver::array_open` and `EventReceiver::inline_table_open` return. The parser reads
  TOML 1.1, and `docs/en/reference/configuration.md` states it. Cargo resolver 3 keeps the
  releases compatible with the minimum supported Rust version. The security-reviewer role
  confirms the dependency in T3 under `docs/en/project/dependencies.md` with `cargo deny`.
- **D9. Contract cases before the runner crate.** Until T10, every task adds its cases to the
  existing runner (`crates/wayloop-cli/tests/contract.rs`) and extends it and the case format
  of `tests/contract/README.md` with what it needs: T1 makes it loop over every command version
  of the registry; T2 adds the member `config` and sends such cases to the entry point only (R37,
  Q35); T3 runs the binary in a temporary working directory, with an empty home folder and no
  `WAYLOOP_` variable; T4 adds `context.read_only` and `context.person_terminal` and sends
  `person_only` cases through the entry point only; T7 adds `context.output_budget` and
  `ledger`. T10 moves the runner into its crate. One runner exists at every time.
- **D10. The runner crate.** `crates/wayloop-contract-runner/`, unpublished (`publish = false`),
  at the adapter level (it may depend on every crate). The pseudo-terminal of R37 comes from a
  dev-dependency chosen in T10 under `docs/en/project/dependencies.md`; the workspace forbids
  `unsafe_code`, so no direct call of `openpty` is written. Under PQ9 the dependency is
  `portable-pty` (MIT), used to run the binary cases of a `person_only` command on Unix and on
  Windows, when it passes the security review and builds with Rust 1.89 (the minimum supported version raised from 1.85: #50, decided by the maintainer on 2026-12-20) under resolver 3;
  otherwise those cases run on Windows through the entry point only, with the exception written
  in the README of the runner. T10 records which rule applied. The routing to the pseudo-terminal is tested with a
  `person_only` entry made in the test, and the cases of `init` run with every other case, under
  the rule of 2026-12-07, with no exception for AC35.

### Order of delivery

The issue #5 (`wayloop init`, SPEC-0001 T20) needs from this specification: the registry (T1);
the layers of the configuration at class 2 of R40, the refusal of a user file for every command
other than `version`, `steps` and `validate`, and `limit_range` for the minimums in
`wayloop.toml` (T2, T3); read-only mode, the context member `person_terminal`, the refusal
`person_only`, the order of R40, `--dry-run` and `PlannedChange` (T4). It does not need the exit
code table (T5), the flags generated from input schemas (T6), paging (T7) or the runner crate
(T10): the exit codes it shows (1, 2, 3) are those of the current kinds of `Outcome`, and its
inputs reach it through `--input`. Since `init` writes the configuration through `genesis`
(SPEC-0002 R53, PQ8), #5 also needs SPEC-0002 T6a and the writer (#50).

The order that reaches #5 soonest is therefore T1, then T2, then T3 and T4 in either order,
then #5, which also waits for SPEC-0002 T6a and #50. T3 and T4 both change
`crates/wayloop-cli/src/main.rs`, so they run one after the other, in the order the lanes allow.
No task of this plan waits for a decision. After #5, T5 then T6 complete #55. T7 to T10 start when
their prerequisites of SPEC-0002 and SPEC-0003 are on `main`; T9 and T10 run in parallel.

### Issues and lanes

No new issue is proposed. A task is one pull request; it links its issue with `Refs`, and the
last task of the issue uses `Closes`:

| Issue | Tasks |
| --- | --- |
| #54 | T1 (`Closes`) |
| #56 | T2 (`Refs`), T3 (`Closes`) |
| #55 | T4, T5 (`Refs`), T6 (`Closes`) |
| #57 | T7 (`Refs`), T8 (`Closes`) |
| #163 | T9 (`Closes`) |
| #221 | T10 (`Closes`) |

`scripts/sprint.py` places an issue in one lane only, so the tasks of one issue run one after
the other in one lane: T5 then T6 for #55, T2 then T3 for #56, T7 then T8 for #57.

### Measure of the empty page (section Output budget and paging)

Before the constants of R27 are written, T7 measures the canonical JSON of the envelope of an
empty page of `history`, with its meta (two defaults: the command version and
`default_output_budget`), the warning `output_truncated` and `meta.revision`, on the envelopes of
its contract cases. An estimate made for this plan with representative messages gives 718 bytes,
180 size tokens at `BYTES_PER_SIZE_TOKEN` 4 (SPEC-0001 Q6), against `MIN_OUTPUT_BUDGET` 256 size
tokens: a margin of 76 size tokens. If the measure exceeds `MIN_OUTPUT_BUDGET`, T7 stops and asks
the maintainer, since the value of R27 is a rule of the specification.

## Contract changes

All are new contracts or additive changes of versions that no release holds (ADR 0030, amendment
of 2026-11-20). Each task that writes a snapshot is a contract change and waits for the
maintainer's approval.

| Task | Contract | Change |
| --- | --- | --- |
| T1 | `commands/version` v1, `commands/steps` v1 | New, with their manifests; the command line prints their envelope in place of bare JSON (Q2) |
| T1 | Registry of `wayloop-schemas` | `CommandEntry` with the attributes of R19 for `validate`, `version`, `steps`; not a schema |
| T2 | `config/project` v1, `config/user` v1 | New area `config` (`Area` gains `config`), rule (B) of ADR 0030 |
| T2 | `commands/config_show` v1 | New; `meta.input_hash` under R41 |
| T4 | `envelope/result` v1 | `meta.revision`, optional, additive (R12) |
| T4 | `PlannedChange` | New shared type, used by the output of `init` (#5) and `run` (#76) |
| T7 | `commands/history` v1; `Page` | New; `Page` shared by every pageable command |
| T8 | `commands/next` v1, `commands/status` v1, `commands/rulings` v1 | New |
| T9 | `commands/cost` v1; cost totals | New; the cost totals type is shared with `ledger/summary` v1 (R10): whichever of T9 and #52 lands first defines it, the other imports it; `model_turns` added |

Error codes added (ADR 0009 C8): `read_only`, `person_only` (T4); `config_schema`,
`config_not_personal` (T2); warnings `config_variable_unknown`, `user_config_ignored`,
`user_config_absent` (T2), `output_truncated` (T7); default reason `default_output_budget` (T7).
T5 moves every code into the one table without renaming any.

## Test strategy

Tests are written and committed first in each task and fail for the expected reason before the
code exists. Expected values come from the specification, never from the code under test; input
hashes of contract cases are computed apart with Python 3, as `tests/contract/README.md`
states. A criterion that uses a command of a later task is verified by that task, and its issue
ticks it when it closes (section Reading this specification of the specification).

| Criterion | Task | Technique |
| --- | --- | --- |
| AC1, AC18, AC19 | T5 for `validate`, `version`, `steps`, `config_show`; T7, T8, T9 add a case for each of their commands | Contract test |
| AC2 | T5 | Property test over the golden inputs of every command |
| AC3 | T1, on a base fixture where `commands/version` v1 is released (`introduced_in` set, or a tag), so that the rename is breaking | Contract test |
| AC4 | T7 | TDD |
| AC5 | #5 | End-to-end |
| AC6, AC30, AC41 | T9 | TDD, contract test |
| AC7 | T5 | Property test, also run on Windows (section Risks) |
| AC8, AC31, AC33 | T2 | TDD and contract test through the entry point |
| AC9 | T2 (entry point), T3 (a real variable through the command line) | TDD, end-to-end |
| AC10 to AC13, AC17, AC35 | T10 | Contract test |
| AC14 | #222 (M3), with the channels (PQ2) | Contract test |
| AC15, AC38 | T4 | Contract test |
| AC16, AC40 | T1 | TDD, contract test |
| AC20 | T5 | Contract test |
| AC21 | T5, on the codes that exist in code, with the process test of the missing codes (PQ6) | TDD |
| AC22 | T5 (property of `stop_reason`), T8 (`next`, `status`), #76 (`run`) | TDD |
| AC23, AC24 | T8 for `status`; #5 for `init`; #76 for `run` | Contract test |
| AC25 | T7 (`history`, `config show`, `version`, defaults), T8 (`status`) | Property test |
| AC26, AC27, AC29 | T8 | Contract test |
| AC28 | T7 | Contract test |
| AC32 | T2 (clauses on the document), T3 (clauses on the file: size, link, nesting, date, `nan`) | Contract test |
| AC34 | T8, except `init` (#5); T3 builds the behaviour with unit tests | TDD |
| AC36 | T1 (the examples clause), T10 (the runner fails on a missing case) | Contract test |
| AC37, AC44 | T7 and T8 (#57), on `history` and `next` (PQ4); T6 builds and tests the rules on `validate`, T3 the clause of `--set` without `=` | End-to-end, TDD |
| AC39 | #50 (SPEC-0002 T9, with the inputs of T6a) (PQ1) | TDD |
| AC42 | T4 (order of the classes), T5 (exit codes); #76 (the request that changes the ledger) | Contract test |
| AC43 | T2, ticked by #56 when T3 closes it (PQ5) | Contract test |
| AC45 | T2 for the `<name>_env` clause, ticked by #56 (PQ5); the issue of SPEC-0003 that delivers `ledger recover` for the `ledger_recover` clauses (PQ1) | Contract test |

Mutation testing runs at release time only, not on a task (ADR 0033, amendment of 2026-12-19;
#471, decided by the maintainer on 2026-12-19). Every task runs the targeted checks of what it touches (AGENTS.md, item 5; ADR 0033 C5),
`uv run just schemas` when it writes snapshots.

## Documentation

- Reference, one page per command of this specification: `docs/en/reference/version.md` (with
  `steps`, T1), `config-show.md` (T3), `next.md`, `status.md`, `rulings.md` (T8), `history.md`
  (T7), `cost.md` (T9), each stating the values of the constants it names;
  `docs/en/reference/command-line.md` (the three input forms, the generic flags, standard error;
  T3 to T6); `docs/en/reference/configuration.md` (files, sections, variables, precedence, TOML
  1.1; T3); `docs/en/reference/errors.md` gains each new code with the task that adds it, and the
  exit code table (T5). Each page with its navigation entry in `zensical.toml` and its Italian
  edition, stamped with `scripts/i18n.py stamp`.
- `docs/en/concepts/architecture.md`: the arguments of the entry point, the registry of commands,
  the runner crate (T2, T7, T10).
- `tests/contract/README.md`: the case members and the channels of each case (T1 to T4, T7, T10).
- One fragment in `changes/` per task visible to users. T1 states the functional impact of Q2:
  scripts that parse the bare JSON of `wayloop version` read `data.name` and
  `meta.engine_version`. The configuration reaches users with T3, which carries its fragment;
  T2 is not visible from the command line, which passes empty layers until T3.

## Risks and alternatives

- **Size of T2 and T5.** Both are near the upper bound of M. T2 splits, if needed, by moving the
  layers argument and class 2 of R40 into T3; T5 splits by moving the codes into the table in a
  first pull request with no change of behaviour, both pull requests with `Refs: #55`.
- **The move of codes (D4)** touches the five files of codes in one change. It is mechanical and
  changes no spelling; `tests/process` and the contract cases prove that no code changed. The
  alternative, a table of strings beside the constants, spells each code twice and is refused by
  the rule of one source.
- **TOML nesting (D8).** If the receiver did not stop the parser, an adversarial file could
  exhaust the stack; the test of AC32 with a file nested deeper than `MAX_NESTING` runs with a
  small stack.
- **Prerequisites of SPEC-0002 and SPEC-0003.** T7 to T10 wait for the loader (#50), `next_steps`
  (#49), replay (#51) and the summaries (#52). #5 waits for `genesis` (SPEC-0002 T6a) and the
  writer (#50) (PQ8), so the path to #5 is as long as the longer of T1 to T4 and those tasks.
- **The runner waits for #57 (T10).** AC17 and AC11 use `status` and a ledger event, so #221
  closes after #57. The alternative, an early runner crate, would be moved twice; the existing
  runner serves every case until then (D9).
- **AC7 on two platforms.** CI runs on Linux only today. T5 runs the property test of the input
  hash in one job on `windows-latest` as well, within the budget of ADR 0033 C1, or in the job on
  three platforms that SPEC-0002 T9 adds, if it is on `main` first.
- **Tool definitions not committed (D3).** The alternative, files written by `just generate`,
  adds a contract file before SPEC-0016 decides what a channel ships; it can be added then from
  the same function.

## Decisions record

The plan raised nine questions. The maintainer decided eight of them on 2026-12-13 (#54); PQ3 was
withdrawn by the critic's review of the plan. Each answer is written into `spec.md` at its place,
in the form `(#54, decided by the maintainer on 2026-12-13)`, and listed in its section Decided
questions.

| Question | Decision | Where in `spec.md` | Effect on the tasks |
| --- | --- | --- | --- |
| PQ1. Who verifies AC39 and the `ledger_recover` clauses of AC45? | (a) The issue that delivers the command each uses: AC39 by #50 (SPEC-0002 T9, with the inputs of T6a); the `ledger_recover` clauses of AC45 by the issue of SPEC-0003 that delivers `ledger recover` | Section Reading this specification (table of issues); SPEC-0003 has no tasks file, so the note is a row of that table | T4 builds class 3 with an entry made in the test and keeps the place of classes 7 to 10; SPEC-0002 T9 covers AC39 |
| PQ2. Which providers does AC14 cover? | (a) AC14 is verified by #222, with the channels; SPEC-0004 is Done only after M3 | Section Reading this specification (a row for #222 and the sentence after the table) | T10 has no AC14 |
| PQ3. Who verifies the clause of AC35 on `init`? | Withdrawn: the rule of 2026-12-07 applies without exception | None | T10 tests the routing with an entry made in the test; the cases of `init` run with every case |
| PQ4. Who verifies AC37 and AC44? | (a) #57, with `history` and `next`; #55 builds and tests R39 on `validate` | Section Reading this specification | T6 tests on `validate`; T7 and T8 add the literal clauses |
| PQ5. Who verifies AC43 and the `<name>_env` clause of AC45? | (a) #56, with R41 | Section Reading this specification | T2 builds them; T3 ticks them when it closes #56 |
| PQ6. Which codes does the exit code table hold? | (b) The codes that exist in code; each task adds its codes; a process test reports a code named in a section Errors and missing from the code | R23, AC21 | T5 builds the table and the process test; every later task adds its codes |
| PQ7. How does the entry point keep the order of R40? | (a) One entry point: the input as a value, a text or an input that could not be read with its reason; the ledger as the result of its load with its errors; the core decides the whole order | R14, R20; ADR 0028, amendment of 2026-12-13 | D6; T2, T4 and T7 follow it and wait for nothing |
| PQ8. Does `init` write the configuration through `genesis`? | (a) Yes: #5 depends on SPEC-0002 T6a and #50 | Section Reading this specification (the row of #5) | SPEC-0001 T20 depends on SPEC-0004 T1 to T4, SPEC-0002 T6a and #50 |
| PQ9. Does Windows run the binary cases of a `person_only` command? | (b) with a fallback: `portable-pty` (MIT) as a dev-dependency on Unix and Windows, if it passes the security review and builds with Rust 1.89 (the minimum supported version raised from 1.85: #50, decided by the maintainer on 2026-12-20) under resolver 3; otherwise (a), on Windows through the entry point only, the exception written in the README of the runner | R37 | D10; T10 records which rule applied |
