# SPEC-0004: Plan

| | |
| --- | --- |
| Status | Draft |
| Specification | SPEC-0004, Approved on 2026-12-06 (#53) |
| Issues | #54 (registry and snapshots), #55 (envelope, errors, exit codes), #56 (configuration), #57 (`next`, `status`, `history`, `rulings`), #163 (`cost`), #221 (contract runner); #222 (other channels) stays in M3 |
| Prerequisites | SPEC-0002 T8 (#49), T9 (#50) and T10 (part of #51), and #52 (summaries), before T7 to T10 only |

This plan states how SPEC-0004 is built, in which order, and which choices it makes beside the
specification. The decisions D1 to D10 are recommendations until the maintainer approves this
plan; every task that depends on one names it in `tasks.md`. The plan questions PQ1 to PQ4 are
rules the specification leaves open for a task; the parts of tasks that depend on them wait.

## Design

### What exists on `main`

The first command, `validate`, built most of the machinery for itself (SPEC-0001 T1 to T5):

- `wayloop_schemas`: `Envelope<D>`, `Meta`, `Diagnostics`, `DefaultApplied`, `Outcome`,
  `ExitCode` (`envelope.rs`); `Error`, `ErrorReport`, `KeptErrors`, `Source`, `Related`
  (`error.rs`); the registry of contracts with `Area` and `Contract` (`contract/registry.rs`),
  embedded snapshots (`contract/embedded.rs`), `REPORT_ERRORS_MAX` and `QUOTED_CHARS`
  (`contract/rules.rs`); `SizeTokens` and `ProviderTokens` (`tokens.rs`); `StopReason`,
  `HoldReason` and the limits types of SPEC-0002 (`state.rs`, `event/machine.rs`).
- `wayloop_core`: the entry point `run(command, input, context)` (`lib.rs`); `Command` with one
  value, `Context` with `dry_run` and `command_version`, `parse_json` with the bounds of #416
  (`command.rs`); `input_hash` and `envelope_json` (`envelope.rs`); the schema interpreter and
  the closeness rule with `MAX_KEY_CHARS` (`schema/`); the bounds `MAX_INPUT_BYTES`,
  `MAX_INPUT_NESTING`, `counted_bytes` and the file bounds (`artifacts/locations.rs`); the codes
  of SPEC-0001 (`artifacts/codes.rs`) and of SPEC-0002, among them `limit_range`,
  `budget_missing` and `revision_stale` (`state/codes.rs`).
- `wayloop_runtime`: `open_regular` with or without a final link (`regular.rs`), the reader of
  a project (`project.rs`), the YAML reader built from parser events with lines, counted bytes
  and nesting (`yaml.rs`).
- `wayloop-cli`: `version` and `steps` printing bare JSON, `validate` with `--input`, paths,
  `--base` and `--command-version`, one envelope for exit codes 1, 2 and 3 (`main.rs`).
- `wayloop-schemagen` and `scripts/schema_snapshots.py`: generation, manifests (`index.json`),
  `--check` and `--diff-against` with the additive and breaking rules of ADR 0030 G6
  (`tests/process/test_schema_snapshots.py`).
- The contract runner of `validate`: `crates/wayloop-cli/tests/contract.rs` over
  `tests/contract/validate/v1/`, sending each case to the entry point and to the built binary
  through a file and through standard input (`tests/contract/README.md`).

No tool definition, configuration reader, TOML parser, paging, exit code table, cost totals
type or ledger loader exists yet. The state fold, `next_steps`, the ledger writer and loader,
replay and the summaries are tasks of SPEC-0002 and SPEC-0003 (prerequisites above).

### Boundary

Decisions stay in `wayloop-core` (ADR 0028): the order of checks, the resolution of the
configuration, paging, the exit code of an envelope, the data of every command. The runtime
finds and reads files (the TOML of the configuration, the ledger) and passes JSON values with
their lines. The command line translates arguments into the canonical input, the context and the
layers, and prints the envelope. `wayloop-schemas` holds every contract type, the registry of
commands and the one table from error code to exit code.

### Decisions of this plan

- **D1. Order.** The tasks follow the shortest path to #5 first: T1 (#54), T2 and T3 (#56), T4
  (#55, part); then #5 (SPEC-0001 T20); then T5 and T6, which close #55; then the commands that
  read the ledger (T7 to T9) and the runner (T10), which wait for SPEC-0002 and SPEC-0003.
  Section Order of delivery gives the reasons.
- **D2. Registry of commands.** `Contract` of `wayloop_schemas::contract` stays the registration
  of the schemas; each command gains one `CommandEntry` beside it, holding the attributes of R19
  (`reads_ledger`, `changes` as a list of `nothing`, `files`, `tracker`, `ledger`, `runs_loop`,
  `pageable` as the JSON pointer of the list or none, `owner` as the specification identifier,
  `person_only`, `idempotent`, `destructive`, `status`). One macro of `wayloop-schemas` lists
  the entries once and builds the enum `Command` of `wayloop-core` from the same list (ADR 0030
  G5); adding a command is one line of that list and one module. The command line maps
  `wayloop <a> <b>` to the identifier `a_b`, so that `config show` and `ledger verify` need no
  table of their own.
- **D3. Tool definitions.** A function of `wayloop-schemagen` (unpublished, at the adapter
  level) builds the tool definition of each command version from its snapshot (ADR 0030 G6), its
  registry entry (annotations and `_meta`, R19) and its cases `minimal.json` and `maximal.json`
  (examples, R38). Nothing is committed: a published crate cannot embed files of `tests/`, and
  the form the channels ship is decided by SPEC-0016 with #222. AC16 and AC36 are verified on the
  output of this function.
- **D4. Codes and their exit codes.** Every error code and warning code of every specification
  moves into one module, `wayloop_schemas::codes`, declared by one macro that writes the
  constant and its row of the exit code table together, so that each code is spelt once (AGENTS
  hard rule, one source). `artifacts/codes.rs` and `state/codes.rs` of the core keep re-exports
  only. `ExitCode::of(&Envelope)` derives the exit code from the table and from the stop property
  of R24; a report with codes of two exit codes, or with a code not in the table, becomes
  `internal_error`. The existing kinds of `Outcome` keep working until T5 and are then derived
  from the table.
- **D5. The module of the commands.** `crates/wayloop-core/src/command.rs` becomes the folder
  `command/`: `mod.rs` (`Command`, `Context`), `bounds.rs` (`MAX_INPUT_BYTES`,
  `MAX_INPUT_NESTING`, `counted_bytes`, moved from `artifacts::locations` under Q12, with the
  file bounds left where they are), `checks.rs` (the classes of R40), `page.rs` (R27), and one
  module per command of this specification. The data types live in
  `crates/wayloop-schemas/src/commands/`, one file per command, beside the shared `Page`
  (`page.rs`) and `PlannedChange` (`planned.rs`).
- **D6. Signature of the entry point.** `run(command, input, context, ledger, layers)`. T2 adds
  `layers: &Layers` (R36); T7 inserts `ledger: Option<&LoadedLedger>` before it (R20), the type
  that the loader of SPEC-0003 gives. Every caller changes once in each task; the command line
  passes empty layers between T2 and T3.
- **D7. Configuration.** `wayloop_schemas::config` holds one type `Configuration` with the
  sections of section Configuration and the root key `approvers`; the contracts `config/project`
  and `config/user` are generated from it, the second keeping the personal sections only. The
  defaults and minimums of the limits and budgets of SPEC-0002 and SPEC-0003 are one table of
  the core (`config/limits.rs`), read by the resolution (T2) and by `genesis` (SPEC-0002 T6a),
  which imports it instead of writing its own. The map from `WAYLOOP_<SECTION>_<KEY>` to a key
  is built once from the type, and the check of R35 (unique names, no root key that starts with
  a section name and `_`) is a function over a schema value, run by `wayloop-schemagen` and by a
  test with a test schema (AC33).
- **D8. TOML.** The runtime reads TOML with a parser that gives events or spans, and builds the
  JSON value itself, as `yaml.rs` does, so that lines, counted bytes, `MAX_NESTING` and
  `foreign_values` follow the rules of R34 whatever the parser accepts. The candidate is
  `toml_parser` of the toml-rs project; the choice is confirmed in T3 under
  `docs/en/project/dependencies.md` by the security-reviewer role with `cargo deny`. If no
  parser stops at `MAX_NESTING` before it builds the deeper value, the runtime counts the
  nesting from the events and stops there.
- **D9. Contract cases before the runner crate.** Until T10, every task adds its cases to the
  existing runner (`crates/wayloop-cli/tests/contract.rs`) and extends the case format of
  `tests/contract/README.md` with the members it needs (`context.read_only`,
  `context.person_terminal`, `context.output_budget`, `config`, `ledger`). T10 moves the runner
  into its crate. This avoids an early issue for the runner and keeps one runner at every time.
- **D10. The runner crate.** `crates/wayloop-contract-runner/`, unpublished (`publish = false`),
  at the adapter level (it may depend on every crate). The pseudo-terminal of R37 comes from a
  dev-dependency chosen in T10 under `docs/en/project/dependencies.md`, or from the `openpty`
  of `libc`, already in the tree for Unix; on Windows the case of a `person_only` command is
  sent through the entry point only, and the plan states it in the README of the runner.

### Order of delivery

The issue #5 (`wayloop init`, SPEC-0001 T20) needs from this specification: the registry with
the attributes of `init` (T1); the layers of the configuration at class 2 of R40, the refusal of
a user file for every command other than `version`, `steps` and `validate`, and `limit_range`
for the minimums in `wayloop.toml` (T2, T3); read-only mode, the context member
`person_terminal`, the refusal `person_only`, the order of R40, `--dry-run` and `PlannedChange`
(T4). It does not need the exit code table (T5), the flags generated from input schemas (T6),
paging (T7) or the runner crate (T10): the exit codes it shows (1, 2, 3) are those of the
current kinds of `Outcome`, and its inputs reach it through `--input`.

The order that reaches #5 soonest is therefore:

1. T1, closes #54.
2. T2, part of #56.
3. T3, closes #56.
4. T4, part of #55.
5. #5, SPEC-0001 T20, which verifies AC5, AC23, AC24 and AC34 for `init`.

Four tasks of this plan stand before #5, each of size M, all sequential: each changes the entry
point or the command line, so no two have disjoint files. After #5, T5 and T6 run in parallel
(disjoint files) and close #55. T7 to T10 start when their prerequisites of SPEC-0002 and
SPEC-0003 are on `main`; T9 and T10 run in parallel.

### Sizes and new issues

A pull request closes exactly one issue (AGENTS.md). Three issues of this specification cannot
be held by one pull request of size M at most:

- #56: the contracts and the resolution in the core (T2) and the TOML reader with a new
  dependency, the location of the user file and the gathering by the command line (T3) are
  about 1,500 changed lines together, and the second needs a security review the first does not.
- #55: the context and the order of checks (T4), the error report with the exit code table and
  the move of about 120 codes (T5), and the flags of the command line (T6) are three bodies of
  about 700 lines each; only T4 is on the path to #5.
- #57: paging with `history` (T7) needs the ledger loader (#50) only; `next`, `status` and
  `rulings` (T8) need `next_steps` (#49), replay (#51) and the summaries (#52), which arrive
  later.

Each therefore gets new issues for its earlier tasks, created with `scripts/roadmap.py new`
under the same epic after the maintainer confirms the roadmap change: T2 (part of #56), T4 and
T5 (part of #55), T7 (part of #57). The last task of each group closes the existing issue. No
other new issue is proposed.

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
| AC3 | T1 | Contract test (a case of `test_schema_snapshots.py` renaming an output member of `commands/version`) |
| AC4 | T7 | TDD |
| AC5 | #5 | End-to-end |
| AC6, AC30, AC41 | T9 | TDD, contract test |
| AC7 | T5 | Property test, also run on Windows (section Risks) |
| AC8, AC31, AC33 | T2 | TDD and contract test through the entry point |
| AC9 | T2 (entry point), T3 (a real variable through the command line) | TDD, end-to-end |
| AC10 to AC13, AC17, AC35, AC36 | T10 | Contract test |
| AC14 | T10, waiting for PQ2 | Contract test |
| AC15, AC38 | T4 | Contract test |
| AC16, AC40 | T1 | TDD, contract test |
| AC20 | T5 | Contract test |
| AC21 | T5 | TDD |
| AC22 | T5 (property of `stop_reason`), T8 (`next`, `status`), #76 (`run`) | TDD |
| AC23, AC24 | T8 for `status`; #5 for `init`; #76 for `run` | Contract test |
| AC25 | T7 (`history`, `config show`, `version`, defaults), T8 (`status`) | Property test |
| AC26, AC27, AC29 | T8 | Contract test |
| AC28 | T7 | Contract test |
| AC32 | T2 (clauses on the document), T3 (clauses on the file: size, link, nesting, date, `nan`) | Contract test |
| AC34 | T8, except `init` (#5); T3 builds the behaviour with unit tests | TDD |
| AC37, AC44 | T6 (the rules, on `validate`; the clause of `--set` without `=` built in T3); T7 and T8 (the literal clauses on `history` and `next`), as PQ4 decides | End-to-end, TDD |
| AC39 | T4, waiting for PQ1 | TDD |
| AC42 | T4 (order of the classes), T5 (exit codes); #76 (the request that changes the ledger) | Contract test |
| AC43 | T2, with the command it concerns; ticked by #55 | Contract test |
| AC45 | T2 (the `<name>_env` clause); T4, waiting for PQ1 (the `ledger_recover` clauses) | Contract test |

The mutation testing of the changed lines (ADR 0033) runs on every task that changes a pure
crate. Every task runs the checks of what it touches (AGENTS.md, item 5), `uv run just schemas`
when it writes snapshots.

## Documentation

- Reference, one page per command of this specification: `docs/en/reference/version.md` (with
  `steps`), `config-show.md`, `next.md`, `status.md`, `history.md`, `rulings.md`, `cost.md`, each
  stating the values of the constants it names; `docs/en/reference/command-line.md` (the three
  input forms, the generic flags, standard error); `docs/en/reference/configuration.md` (files,
  sections, variables, precedence); `docs/en/reference/errors.md` gains each new code and the
  exit code table. Each page with its navigation entry in `zensical.toml` and its Italian
  edition, stamped with `scripts/i18n.py stamp`.
- `docs/en/concepts/architecture.md`: the five arguments of the entry point, the registry of
  commands, the runner crate (T2, T7, T10).
- `tests/contract/README.md`: the case members `context`, `config`, `ledger` (T2, T4, T7) and the
  runner crate (T10).
- One fragment in `changes/` per task visible to users; T1 states the functional impact of Q2:
  scripts that parse the bare JSON of `wayloop version` read `data.name` and
  `meta.engine_version`.

## Risks and alternatives

- **Size of T2 and T5.** Both are near the upper bound of M. T2 splits, if needed, by moving the
  fifth argument and class 2 of R40 into T3; T5 splits by moving the codes into the table in a
  first pull request with no change of behaviour.
- **The move of codes (D4)** touches many files of the core in one change. It is mechanical and
  changes no spelling; `tests/process` and the contract cases prove that no code changed. The
  alternative, a table of strings beside the constants, spells each code twice and is refused by
  the rule of one source.
- **TOML nesting (D8).** A parser that recurses before the runtime sees the depth could exhaust
  the stack on an adversarial file. The parser is chosen for its events; the test of AC32 with a
  file nested deeper than `MAX_NESTING` runs with a small stack.
- **Prerequisites of SPEC-0002 and SPEC-0003.** T7 to T10 wait for the loader (#50), `next_steps`
  (#49), replay (#51) and the summaries (#52). Nothing on the path to #5 waits for them.
- **The runner waits for #57 (T10).** AC17 and AC11 use `status` and a ledger event, so #221
  closes after #57. The alternative, an early runner crate with its own issue, was rejected: the
  existing runner serves every case until then (D9), and a moved runner would be moved twice.
- **AC7 on two platforms.** CI runs on Linux only today. T5 runs the property test of the input
  hash in one job on `windows-latest` as well, within the budget of ADR 0033 C1, or in the job on
  three platforms that SPEC-0002 T9 adds, if it is on `main` first.
- **Tool definitions not committed (D3).** The alternative, files `v<N>.tool.json` written by
  `just generate`, adds a contract file before SPEC-0016 decides what a channel ships; it can be
  added then from the same function.
- **Windows and the pseudo-terminal (D10).** Without a pseudo-terminal on Windows, the binary
  is not checked there for a `person_only` command; the entry point is.

## Open questions

Each question names its location in the specification, the options and the recommendation. The
parts of tasks that depend on it wait; nothing else waits.

- [ ] **PQ1. Who verifies AC39 and the `ledger_recover` clauses of AC45?** Location: section
  Reading this specification (the row of #55 and the rule after the table), AC39, AC45, R5,
  R19. No command of this specification appends to the ledger: the inputs that carry
  `expected_revision` (`claim_requested` and the others of SPEC-0002 section Inputs) and the
  writer that refuses a stale one are SPEC-0002 T6a and T9; `ledger_recover` is a command of
  SPEC-0003 and enters the registry only with the pull request that implements it (R19). The row
  of #55 lists AC39 and AC45, while the rule after the table sends a clause that only a command
  of another specification can verify to the issue of that specification. Options: (a) by that
  rule, AC39 is verified by the SPEC-0002 issue that delivers the inputs and the writer, and the
  `ledger_recover` clauses of AC45 by the SPEC-0003 issue that delivers `ledger_recover`; T4
  builds class 3 of R40 with unit tests on a registry entry made in the test, and the place of
  classes 7 to 10 in the order, which the tasks of SPEC-0002 and SPEC-0003 fill; (b) #55
  stays open until both commands exist. Recommendation: (a), which keeps #55 closable and
  follows the general rule; the row of #55 is corrected in the specification with the decision.
  Waiting: the AC39 and AC45 parts of T4; the closing of #55 by T6.
- [ ] **PQ2. Which providers does AC14 cover, and where do their translations live?** Location:
  AC14, R14, the row of #221. Neither the specification nor ADR 0024 and ADR 0028 name the
  function-calling formats supported, and the channels other than the command line arrive with
  #222. Options: (a) AC14 moves to #222, with the channels; (b) the specification names the
  formats now and T10 adds one translation per format to the runner crate; (c) T10 verifies AC14
  with the canonical form only. Recommendation: (a); (c) proves nothing a provider sees. Waiting:
  the AC14 part of T10.
- [ ] **PQ3. Who verifies the clause of AC35 on `init`?** Location: AC35, R37, the rows of #221
  and #5, and the rule after the table. The rule sends a clause that uses `init` to #5 and adds no
  dependency, but the row of #5 does not list AC35, and the clause checks the routing of the
  runner to the entry point with `person_terminal` and to the binary under a pseudo-terminal,
  which T10 builds after #5. Options: (a) #221 verifies it, depending on #5, which is on `main`
  before T10 in the order of D1 in any case; (b) #5 verifies it with the existing runner
  extended by a pseudo-terminal; (c) it is verified with `ledger_recover` when SPEC-0003 delivers
  it. Recommendation: (a), recorded in the specification as an exception to the rule. Waiting:
  that clause of AC35 in T10.
- [ ] **PQ4. Who verifies AC37 and AC44, which name `history` and `next`?** Location: AC37,
  AC44, R39, the rows of #55 and #57, and the rule after the table. The rule lists a criterion
  that uses commands of several issues with the issue that delivers the last of them, here #57,
  but the table lists both with #55, which delivers no `history` or `next`. Options: (a) T6
  builds and tests R39 on `validate`, whose input has a string, a list of integers and a list of
  objects, and T7 and T8 add the literal clauses on `history` and `next`, which #57 ticks; the
  rows of #55 and #57 are corrected in the specification; (b) #55 stays open until #57 closes.
  Recommendation: (a): the rules are generic over the input schema, so the cases on `validate`
  prove them, and the literal cases follow the commands they name. Waiting: the ticking of
  AC37 and AC44 and the closing of #55 by T6; no implementation waits.
