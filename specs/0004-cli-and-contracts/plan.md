# SPEC-0004: Plan

| | |
| --- | --- |
| Status | Draft |
| Specification | SPEC-0004, Approved on 2026-12-06 (#53) |
| Issues | #54 (registry and snapshots), #55 (envelope, errors, exit codes), #56 (configuration), #57 (`next`, `status`, `history`, `rulings`), #163 (`cost`), #221 (contract runner); #222 (other channels) stays in M3 |
| Prerequisites | SPEC-0002 T8 (#49), T9 (#50) and T10 (part of #51), and #52 (summaries), before T7 to T10 only |

This plan states how SPEC-0004 is built, in which order, and which choices it makes beside the
specification. The decisions D1 to D10 are recommendations until the maintainer approves this
plan; every task that depends on one names it in `tasks.md`. The plan questions of section Open
questions are rules the specification or the plan leaves open; the parts of tasks that depend on
them wait. Each answer is written into `spec.md` at its place, with its date and origin, in the
pull request that approves this plan, not later.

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
  (#56) and T4 (#55) in either order; then #5 (SPEC-0001 T20, with the prerequisites of PQ8);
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
  `command` is the first word.
- **D3. Annotations, `_meta` and examples derived from the registry.** A function of
  `wayloop-schemagen` (unpublished, at the adapter level) gives, for each command version, the
  annotations `readOnlyHint`, `destructiveHint` and `idempotentHint` and the `_meta` with the
  version and the status, from its registry entry (R19), and the examples, from its cases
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
  derived from the table. Which codes the table holds is PQ6.
- **D5. The module of the commands.** `crates/wayloop-core/src/command.rs` becomes the folder
  `command/`: `mod.rs` (`Command`, `Context`), `bounds.rs` (`MAX_INPUT_BYTES`,
  `MAX_INPUT_NESTING`, `counted_bytes`, moved from `artifacts::locations` under Q12, with the
  file bounds left where they are; T1 updates the paragraph of `spec.md` that names their
  module), `checks.rs` (the classes of R40), `page.rs` (R27), and one module per command of this
  specification. The data types live in `crates/wayloop-schemas/src/commands/`, one file per
  command, beside the shared `Page` (`page.rs`) and `PlannedChange` (`planned.rs`).
- **D6. Signature of the entry point.** Decided by PQ7, which blocks T2, T4 and T7: the classes
  1 to 4 of R40 must be checked before the channel reads the input, and class 7 needs the result
  of loading the ledger with its errors. Whatever the answer, the entry point gains the layers
  of the configuration in T2 (R36) and the ledger in T7 (R20), and every caller changes once in
  each task; the command line passes empty layers between T2 and T3.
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
  `unsafe_code`, so no direct call of `openpty` is written. Whether Windows runs the binary cases
  of a `person_only` command is PQ9. The routing to the pseudo-terminal is tested with a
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
inputs reach it through `--input`. Whether it also needs `genesis` (SPEC-0002 T6a) and the
writer (#50) is PQ8.

The order that reaches #5 soonest is therefore T1, then T2, then T3 and T4 in either order,
then #5. T3 and T4 both change `crates/wayloop-cli/src/main.rs`, so they run one after the
other, in the order the lanes allow. T2, T4 and T7 wait for PQ7, which decides the signature of
the entry point; #5 also waits for PQ8. After #5, T5 then T6 complete #55. T7 to T10 start when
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
| AC14 | T10, waiting for PQ2 | Contract test |
| AC15, AC38 | T4 | Contract test |
| AC16, AC40 | T1 | TDD, contract test |
| AC20 | T5 | Contract test |
| AC21 | T5, its scope waiting for PQ6 | TDD |
| AC22 | T5 (property of `stop_reason`), T8 (`next`, `status`), #76 (`run`) | TDD |
| AC23, AC24 | T8 for `status`; #5 for `init`; #76 for `run` | Contract test |
| AC25 | T7 (`history`, `config show`, `version`, defaults), T8 (`status`) | Property test |
| AC26, AC27, AC29 | T8 | Contract test |
| AC28 | T7 | Contract test |
| AC32 | T2 (clauses on the document), T3 (clauses on the file: size, link, nesting, date, `nan`) | Contract test |
| AC34 | T8, except `init` (#5); T3 builds the behaviour with unit tests | TDD |
| AC36 | T1 (the examples clause), T10 (the runner fails on a missing case) | Contract test |
| AC37, AC44 | T6 (the rules, on `validate`; the clause of `--set` without `=` built in T3); T7 and T8 (the literal clauses on `history` and `next`), as PQ4 decides | End-to-end, TDD |
| AC39 | T4, waiting for PQ1 | TDD |
| AC42 | T4 (order of the classes), T5 (exit codes); #76 (the request that changes the ledger) | Contract test |
| AC43 | T2, with the command it concerns; the ticking issue as PQ5 decides | Contract test |
| AC45 | T2 (the `<name>_env` clause, its ticking issue as PQ5 decides); T4, waiting for PQ1 (the `ledger_recover` clauses) | Contract test |

The mutation testing of the changed lines (ADR 0033) runs on every task that changes a pure
crate. Every task runs the targeted checks of what it touches (AGENTS.md, item 5; ADR 0033 C5),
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
  (#49), replay (#51) and the summaries (#52). Nothing on the path to #5 waits for them, unless
  PQ8 is answered with (a).
- **The runner waits for #57 (T10).** AC17 and AC11 use `status` and a ledger event, so #221
  closes after #57. The alternative, an early runner crate, would be moved twice; the existing
  runner serves every case until then (D9).
- **AC7 on two platforms.** CI runs on Linux only today. T5 runs the property test of the input
  hash in one job on `windows-latest` as well, within the budget of ADR 0033 C1, or in the job on
  three platforms that SPEC-0002 T9 adds, if it is on `main` first.
- **Tool definitions not committed (D3).** The alternative, files written by `just generate`,
  adds a contract file before SPEC-0016 decides what a channel ships; it can be added then from
  the same function.

## Open questions

Each question names its location, the options and, where one is given, the recommendation. The
parts of tasks that depend on it wait; nothing else waits. Each answer is written into `spec.md`
at its place, with its date and origin, in the pull request that approves this plan.

- [ ] **PQ1. Who verifies AC39 and the `ledger_recover` clauses of AC45?** Location: section
  Reading this specification (the row of #55 and the rule after the table), AC39, AC45, R5,
  R19. No command of this specification appends to the ledger: the inputs that carry
  `expected_revision` (`claim_requested` and the others of SPEC-0002 section Inputs) and the
  writer that refuses a stale one are SPEC-0002 T6a and T9; `ledger_recover` is a command of
  SPEC-0003 and enters the registry only with the pull request that implements it (R19).
  Options: (a) by the rule after the table, AC39 is verified by the SPEC-0002 task that delivers
  the inputs and the writer, and the `ledger_recover` clauses of AC45 by the SPEC-0003 issue that
  delivers `ledger_recover`; this needs an entry in the tasks of SPEC-0002 (T6a or T9, AC39) and
  a task of SPEC-0003 for `ledger_recover` that covers those clauses; T4 builds class 3 of R40
  with unit tests on a registry entry made in the test, and the place of classes 7 to 10 in the
  order; (b) #55 stays open until both commands exist. Recommendation: (a). Waiting: the AC39
  and AC45 parts of T4; the closing of #55 by T6.
- [ ] **PQ2. Which providers does AC14 cover, and where do their translations live?** Location:
  AC14, R14, the row of #221. Neither the specification nor ADR 0024 and ADR 0028 name the
  function-calling formats supported, and the channels other than the command line arrive with
  #222. Options: (a) AC14 moves to #222, which gains a row in the table of issues of `spec.md`;
  SPEC-0004 then cannot be Done before M3, when #222 closes; (b) the specification names the
  formats now and T10 adds one translation per format to the runner crate; (c) T10 verifies AC14
  with the canonical form only. Recommendation: (a); (c) proves nothing a provider sees.
  Waiting: the AC14 part of T10.
- [x] **PQ3. Who verifies the clause of AC35 on `init`?** Withdrawn by the critic's review of
  this plan: no exception to the rule of 2026-12-07 is needed. T10 tests the routing of a
  `person_only` command to the entry point with `person_terminal` and to the binary under a
  pseudo-terminal with an entry made in the test, and the cases of `init` run with every case
  once #5 has added them (D10).
- [ ] **PQ4. Who verifies AC37 and AC44, which name `history` and `next`?** Location: AC37,
  AC44, R39, the rows of #55 and #57, and the rule after the table. The rule lists a criterion
  that uses commands of several issues with the issue that delivers the last of them, here #57,
  but the table lists both with #55. Options: (a) T6 builds and tests R39 on `validate`, whose
  input has a string, a list of integers and a list of objects, and T7 and T8 add the literal
  clauses on `history` and `next`, which #57 ticks; the rows of #55 and #57 are corrected in the
  specification; (b) #55 stays open until #57 closes. Recommendation: (a). Waiting: the ticking
  of AC37 and AC44 and the closing of #55 by T6; no implementation waits.
- [ ] **PQ5. Who verifies AC43 and the first clause of AC45, which use `config show`?**
  Location: AC43, AC45, R41, R34, the rows of #55 and #56. Both use only `config show`, delivered
  by #56, but are listed with #55; T2 builds R41 and the rule of `<name>_env` with the command
  they concern. Options: (a) R41, AC43 and the first clause of AC45 move to the row of #56, and
  T3 ticks them when it closes #56; (b) they stay with #55, which ticks them when T6 closes it,
  since #56 is on `main` before. Recommendation: (a), the rule after the table. Waiting: the
  ticking only.
- [ ] **PQ6. Which codes does the exit code table hold (AC21)?** Location: R23, AC21, sections
  Errors and Exit codes. Options: (a) every code of the sections Errors of SPEC-0001 to SPEC-0004,
  including codes no implemented check reports yet, each declared by the macro of D4 when T5
  lands; (b) the codes that exist in code when T5 lands, each later code entering the table with
  the task that implements it, and a process test reporting the codes of the specifications that
  are not yet in the table. Waiting: the scope of the test of AC21 in T5.
- [ ] **PQ7. How does the entry point check classes 1 to 4 of R40 before the input is read, and
  receive the result of loading the ledger?** Location: R14, R20, R22, R36, R40, ADR 0028 as
  amended on 2026-12-06; plan D6. Classes 1 to 4 (the version, the configuration, `person_only`,
  read-only mode) come before class 5 (reading the input), so a channel that reads the input
  first breaks the order; class 7 needs the errors of the load, not only a loaded ledger.
  Options: (a) one entry point whose input argument is a value, a text or an input that could not
  be read with its reason, and whose ledger argument is the result of the load with its errors;
  the core decides the whole order; (b) two steps: a core function checks classes 1 to 4, then the
  channel opens the input and calls the entry point. Recommendation: (a), one function and one
  place for the order. Waiting: T2, T4 and T7 follow the answer; T2 does not start before it.
- [ ] **PQ8. Does #5 (`init`) write the configuration through `genesis`?** Location: SPEC-0002
  R53, AC53; SPEC-0001 T20; the row of `init` in section Commands (changes: files, ledger).
  `genesis` and the writer are SPEC-0002 T6a and T9 (#50). Options: (a) #5 depends on SPEC-0002
  T6a and #50 and records the first `limits_set` and `policy_set`; (b) version 1 of `init`
  creates files only, and the ledger is created by a later version or command. Waiting: the
  dependencies of SPEC-0001 T20 on SPEC-0002, and the registry entry of `init`.
- [ ] **PQ9. Does Windows run the binary cases of a `person_only` command?** Location: R37,
  AC35, plan D10. Options: (a) on Windows such cases go through the entry point with
  `person_terminal` only, and the README of the runner states the exception; (b) the runner
  drives the binary under a Windows pseudo console through a dev-dependency; (c) the binary
  cases of `person_only` commands run on Unix only in CI, and Windows is not a CI platform for
  them. Waiting: the Windows part of T10.
