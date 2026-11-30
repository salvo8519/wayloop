# SPEC-0004: Command-line interface and JSON contracts

| | |
| --- | --- |
| Status | Draft |
| Milestone | M1 · Engine core |
| Owner | @salvo8519 |
| Related | ADR 0009, ADR 0010, ADR 0024, ADR 0028, ADR 0030; SPEC-0001, SPEC-0002, SPEC-0003; #12, #53, #54, #55, #56, #57, #163, #221, #222, #416 |
| Commit scope | cli |

## Problem
Agents and people drive the engine through commands. Every command must speak the same JSON, fail the same way and stay stable across versions, on every channel. The first command, `validate`, fixed most of these rules for itself; the next commands (`next`, `status`, `history`, `rulings`, `cost`, `config show`) need them as rules of every command, together with the configuration file, the output budget and one runner that checks every channel against the engine.

## Scope
**In scope:** The command set and its registry; the envelope, the error report, the error codes and the exit codes common to every command (ADR 0009); the bounds of an input; the context of the entry point (version, dry run, read-only mode, output budget) and the loaded ledger as a fourth argument for commands that read state (ADR 0028); paging within the output budget; the commands `next`, `status`, `history`, `rulings`, `cost` and `config show`, with their inputs, data and examples; the configuration files, their schema, the environment variables and the precedence of ADR 0010; the command-line mapping of inputs to flags; the channel-independent contract runner and the channel reconciler (#221).

**Out of scope:** The data of the commands owned by other specifications (`validate` and `init`: SPEC-0001; the inputs that change the state of the loop: SPEC-0002; `ledger verify`, `ledger recover`, `ledger snapshot`: SPEC-0003; `run`: SPEC-0006; `survey`: SPEC-0011; `plan` and `issues`: Q11), which follow the rules of this specification. Language bindings (SPEC-0014, SPEC-0015) and the MCP server (SPEC-0016), except the rules every channel follows (R14 to R17, R37, ADR 0028). The members of the sections of the configuration owned by other specifications (section Configuration).

## User stories
- As an agent, I want every command to return JSON with a stable shape, so that I parse it without guessing.
- As a developer, I want clear exit codes, so that scripts and CI can react to failures.
- As an agent with a small context, I want every list cut to a budget I choose and a way to page, so that one call never floods my context.
- As a maintainer, I want one configuration file reviewed with the code and one place for my own choices, with the source of every effective value shown, so that no setting changes the loop silently.
- As a maintainer, I want every channel checked against the engine with the same cases, so that a channel never answers differently from the engine.

## Reading this specification

History: drafted on 2026-11-19; completed on 2026-11-30 against ADR 0009 as amended on 2026-11-30, ADR 0010, ADR 0024, ADR 0028 and ADR 0030 (#53). Requirement numbers are identities, not an order (SPEC-0001 R20): R1 to R18 and AC1 to AC15 keep their numbers; R19 to R39 and AC16 to AC41 are new. A requirement written with the recommended answer of an open question cites it as "(Q<n>, recommended)"; the maintainer confirms or changes each answer before approval.

Numbers that live in code are named by their constant, never restated: `REPORT_ERRORS_MAX` (`wayloop_schemas::contract::rules`), `QUOTED_CHARS` (same module), and `MAX_INPUT_BYTES`, `MAX_INPUT_NESTING`, `MAX_FILE_BYTES`, `MAX_DOCUMENT_BYTES`, `MAX_NESTING` and `VALUE_COST_BYTES` (`wayloop_core::artifacts::locations`; Q12). The reference page of each command states their values for people.

## Requirements (EARS)
- **R1**: THE ENGINE SHALL return every result in the envelope of ADR 0009 C1, with meta.envelope_version and meta.command_version.
- **R2**: THE ENGINE SHALL report every refusal as {code, message, pointer, pointers, reason, expected, fix, source, document, related} and list every input error found in one pass in errors; `source` locates the faulty value in the repository (`{file, line}` with `line` only when it is known (the optional line is a breaking change of version 1 of `envelope/result`, which no release holds, made under the amendment of ADR 0030 of 2026-11-20), `{issue}`, `{milestone}`, or `{ledger, line}` for a line of a ledger segment, with its path relative to the git common directory, an additive form decided by the maintainer on 2026-11-22, SPEC-0003 section Contracts of the ledger) and is absent for a document sent directly (SPEC-0001 Errors); `document`, an additive optional field (decided by the maintainer on 2026-11-20), is the index from 0 of the document in the input array `documents` for every error that belongs to a document, whose `pointer` is then relative to that document, and is absent for an error of the input itself; `related`, an additive optional field (decided by the maintainer on 2026-11-25, ADR 0009 amendment of that date), lists the other places of the same condition, each `{document, pointer}` in another document with the members of its `source` in the entry itself, flat so that the envelope keeps at most four levels of objects (ADR 0009 C4), and is absent when there is none, never `[]`.
- **R3**: THE ENGINE SHALL treat absent and null as not given and list every default applied in meta.defaults_applied; an entry of a default that belongs to a document carries `document`, an additive optional field with the meaning it has in R2, its `pointer` then relative to that document (decided by the maintainer on 2026-11-25).
- **R4**: THE ENGINE SHALL snapshot every command input and output schema and bump the command version on a breaking change (ADR 0009 C5).
- **R5**: WHEN a command changes state, THE ENGINE SHALL require the expected revision and refuse a stale one with reason stale.
- **R6**: THE ENGINE SHALL bound the pageable list of every command that declares one by the output budget of the context, counted in size tokens, and SHALL report every list it cut and the offset of the next page (R27, section Output budget and paging).
- **R7**: THE ENGINE SHALL read the project file `wayloop.toml` and the user file `~/.config/wayloop/config.toml`, accept only keys marked personal in the user file, and apply the precedence flags, environment (`WAYLOOP_<SECTION>_<KEY>`), user file, project file, defaults (ADR 0010).
- **R8**: WHEN a command changes files or the tracker, THE ENGINE SHALL support a dry run that reports the changes without applying them.
- **R9**: THE ENGINE SHALL publish the JSON Schema of every command input and output.
- **R10**: THE ENGINE SHALL report, with the command `cost`, the provider tokens in and out, the cost amounts per currency, the duration, the executor calls and the model turns (`model_turns`, SPEC-0003 R45; never the turns of SPEC-0002) of the `executor_call_recorded` events of the ledger whose `recorded_at` is in a time range, as one total and grouped by any of issue, phase, role and executor (#163).
- **R11**: THE ENGINE SHALL compute `meta.input_hash` as the SHA-256 of the input serialised as canonical JSON (RFC 8785), after removing the members of objects set to null at any depth (they are not given, ADR 0009 C2; elements of arrays are kept); for text the engine refuses to read as JSON (text that is not JSON, that repeats a key in one object, or that holds a number beyond the range of a double), or when no input was read, as the SHA-256 of the bytes received (decided by the maintainer on 2026-11-20). For such bytes parity across channels is not guaranteed: two channels that send the same text with other line endings or with a byte order mark get different hashes.
- **R12**: THE ENGINE SHALL report the revision, the hash of the latest ledger event, in `meta.revision` of every result that reads state (ADR 0009 C6), an additive optional member of `envelope/result` v1, absent for a command that reads no state; while the chain is broken or the ledger regressed, the revision is the hash of the last valid event (SPEC-0003 R33).
- **R13**: THE ENGINE SHALL return the effective configuration with the source of every value with `wayloop config show`.
- **R14**: THE ENGINE SHALL expose one entry point that takes a command, its canonical input and a context (output budget, read-only mode, dry run) and returns the envelope; every channel SHALL call it and SHALL only translate its native input to the canonical input and the envelope to its native output (ADR 0028).
- **R15**: THE ENGINE SHALL return, for the same input and the same context, the same envelope byte for byte in canonical JSON on every channel and platform, and SHALL place in the envelope no clock time of the call, no host name and no absolute path; recorded times of the state at `meta.revision`, such as `recorded_at` and `merged_at` of the ledger, may be returned (decided by the maintainer on 2026-11-22, SPEC-0003 Q11).
- **R16**: WHEN a command is refused, EVERY CHANNEL SHALL carry the whole envelope in its native error form: exit code of ADR 0009 C7 for the command line, a typed exception holding the envelope for the SDKs, an error result holding the envelope for the MCP server.
- **R17**: THE PROJECT SHALL check every channel with a channel reconciler that sends each golden contract case through the translation of the channel, rebuilds the envelope with the inverse translation and compares it with the envelope of the entry point, reporting the channel and the JSON pointer of every difference.
- **R18**: WHEN a command is refused or fails, THE ENGINE SHALL put the error report in the top-level field `error` of the envelope and leave `data` out; a result that succeeded has `data` and no `error` (ADR 0009 C1, amended on 2026-11-20).
- **R19**: THE ENGINE SHALL define every command once, in the registry of contracts of `wayloop-schemas` and the enum `Command` of `wayloop-core` built from it (ADR 0030 G5), with its identifier, its current version, whether it reads the ledger, what it changes (nothing, files, the tracker, the ledger), its pageable list if any and the specification that owns its data, as section Commands lists them, `version` and `steps` included (Q2, recommended); every channel SHALL expose exactly the commands of the registry, and the annotations `readOnlyHint`, `destructiveHint` and `idempotentHint` of their tool definitions (ADR 0024) SHALL be derived from the registry, never written by hand.
- **R20**: WHEN a command reads the ledger, THE ENGINE SHALL take the ledger as the runtime loaded it (SPEC-0003, section Replay and snapshots) as a fourth argument of the entry point, beside the command, the canonical input and the context, and SHALL return the same envelope for the same input, context and loaded ledger on every channel; the core reads no file to obtain it (Q3, recommended, an amendment of ADR 0028).
- **R21**: THE ENGINE SHALL build the error report of every command under one set of rules (ADR 0009 C3 as amended on 2026-11-30): `errors` lists the first `REPORT_ERRORS_MAX` errors in the order the command defines and `errors_omitted`, always present, counts the others, 0 when every error is listed; warnings are not bounded; the errors of the input itself (`command_input`) come first and stop the command, so that no later check runs; `fix` is a value valid at `pointer` (the closest member for an unknown member, the closest accepted value for a value refused with `enum`, under the closeness rule of `validate`, and absent when none is close or the text is longer than the rule allows) and `expected` lists the accepted values; a message quotes at most `QUOTED_CHARS` characters of a key, a value or a message it repeats.
- **R22**: THE ENGINE SHALL refuse, for every command, an input of more than `MAX_INPUT_BYTES` bytes of JSON text, or whose value takes more than `MAX_INPUT_BYTES` counted bytes (`counted_bytes`, `VALUE_COST_BYTES` per value), or holds a value at `MAX_INPUT_NESTING` levels, with the code `command_input` and the reason `length` at the root, counting while the text is read so that reading stops at the bound, before any check runs and alone in its report, except that a refused version of the command comes first (#416, decided by the maintainer on 2026-11-30); EVERY CHANNEL that reads an input from a stream or a file SHALL read at most one byte beyond `MAX_INPUT_BYTES` and SHALL open a path that is not a regular file without waiting on it and refuse it as `input_unreadable` with the reason `state` before any byte is read.
- **R23**: THE ENGINE SHALL derive the exit code of an envelope from the codes of its report through one table of `wayloop-schemas`, which lists every error code of every specification with its exit code (section Errors and section Exit codes): 0 for data, 4 for the data of R24, the exit code of the codes of the report otherwise; IF a report would hold codes of two exit codes, or a code the table does not list, THEN THE ENGINE SHALL return instead the failure `internal_error` (exit code 5) naming the defect.
- **R24**: WHEN a command that runs the loop ends because every action it may still take waits for a person (a gate or a hold of SPEC-0002), THE ENGINE SHALL return its data with the stop reasons and exit code 4 (ADR 0009 C7), with `data` and no `error`; no other command exits with 4, and `next` reports stop reasons with exit code 0.
- **R25**: WHILE the context sets read-only mode, THE ENGINE SHALL refuse a command whose registry entry changes files, the tracker or the ledger with the code `read_only`, the reason `state` and the pointer `""`, before any check of its input, after a refused version of the command in the same report, and SHALL run every other command as usual.
- **R26**: WHEN the context sets a dry run, THE ENGINE SHALL report in `meta.dry_run` true, list in `data.changes`, in the order it would apply them, every change a command that changes files, the tracker or the ledger would make, each `{target, action, path | issue}`, apply none of them and record nothing; a command that changes nothing SHALL run as usual with `meta.dry_run` true (Q13, recommended).
- **R27**: THE ENGINE SHALL return, of the pageable list of a command, the items from the input member `offset` (absent: from the first item) in the order of the list, as many as keep the canonical JSON of the envelope it writes, warning included, within the output budget of the context times four bytes, and at least one when one remains; SHALL report in `data.page` `{offset, returned, total}`; WHEN items remain after those returned, SHALL add the warning `output_truncated` with the reason `length`, the pointer `/offset` and in `fix` the offset of the next page; and WHEN the context gives no budget, SHALL apply `DEFAULT_OUTPUT_BUDGET` of `wayloop-core` and list it in `meta.defaults_applied` with the pointer `""` and the reason `default_output_budget` (Q4, recommended).
- **R28**: WHEN `next` runs, THE ENGINE SHALL return in `data` the actions, the ready work and the stop reasons of `next_steps(state, integrity, free_workers, verifiers)` of SPEC-0002 R5, in its order, with `free_workers` and `verifiers` taken from the input and `integrity` from the loaded ledger, and SHALL append nothing.
- **R29**: WHEN `status` runs, THE ENGINE SHALL return in `data.project` the state of SPEC-0002 without the states of its issues and with the counts of SPEC-0003 R25 in place of the map of input hashes and the set of external identifiers, and in `data.issues`, its pageable list, the state of each planned task issue by issue number, each with `issue` and the codes of every unmet condition of readiness (SPEC-0002 R19) in `unmet`, only the issue the input names when it names one, and `[]` when the state holds no such issue.
- **R30**: WHEN `history` runs, THE ENGINE SHALL return in `data.events`, its pageable list, the events of the loaded ledger as recorded, in ledger order, that every filter of the input holds for (`issue`, `session`, `kinds`, `from_seq`, `to_seq`, combined with "and"), and nothing else of the ledger.
- **R31**: WHEN `rulings` runs, THE ENGINE SHALL return in `data.rulings`, its pageable list, the active rulings (SPEC-0003 R42) in the order of their events, each `{decision, reason, cost_if_wrong, event, actor, issue, recorded_at}` as the summary of SPEC-0003 gives them, filtered by `issue` and `milestone` combined with "and", and WHEN the input sets `include_revoked`, also the revoked ones, each with `revoked_by`, the hash of its `ruling_revoked` event.
- **R32**: WHEN `cost` runs, THE ENGINE SHALL count every `executor_call_recorded` whose `recorded_at` is at or after `from` and before `to`, each bound absent meaning unbounded, and whose issue and milestone match the filters of the input; SHALL return `data.total` and, in `data.groups`, its pageable list, one entry per distinct key of the members named by `group_by`, in the order of their keys; and SHALL never sum amounts of different currencies.
- **R33**: WHEN `config show` runs, THE ENGINE SHALL return in `data.values` one entry `{key, value, source}` per key that has a value, sorted by key, `source` being `flag`, `environment`, `user_file`, `project_file` or `default`, and in `data.unset` the keys that have neither a value nor a default, sorted; a key that names a secret (`<name>_env`) SHALL show the name of its variable, never the value of that variable.
- **R34**: THE ENGINE SHALL read the project file and the user file as TOML documents parsed by the runtime into JSON values within `MAX_FILE_BYTES`, `MAX_DOCUMENT_BYTES` and `MAX_NESTING`, as `validate` reads a stored file, and SHALL check them against the contracts `config/project` and `config/user`, generated from one type (section Configuration), refusing an unknown section or key, a value of another type and a TOML date or time with `config_schema`, and a key of a section that is not personal in the user file with `config_not_personal`; neither file SHALL hold a secret: a key that needs one is named `<name>_env` and holds the name of the environment variable that holds it (ADR 0010).
- **R35**: THE ENGINE SHALL map every key `<section>.<key>` of the configuration to the one environment variable `WAYLOOP_<SECTION>_<KEY>`, in upper case, generated from the schema, whose names the generator checks to be unique; SHALL read its value as the text itself for a key of type string and as JSON text for every other type; SHALL refuse a value that does not read as its type with `config_schema`; and SHALL report a variable that starts with `WAYLOOP_` and names no key as the warning `config_variable_unknown`, with the closest name in `fix` and never its value (Q10, recommended); EVERY CHANNEL SHALL pass to the engine every environment variable whose name starts with `WAYLOOP_`, and no other.
- **R36**: THE ENGINE SHALL resolve the configuration with one pure function of the core over its layers, in the precedence of ADR 0010 (flags, environment, user file with personal keys only, project file, defaults), the value of a key in a higher layer replacing the whole value of that key in the lower ones, lists included, which are never merged; WHEN a layer is refused for a command other than `config show`, THE ENGINE SHALL return the envelope of that command with the errors of the configuration and exit code 1, read no input, and report as `meta.input_hash` the SHA-256 of no bytes (Q9, recommended).
- **R37**: THE PROJECT SHALL run every contract case of every command version through one channel-independent runner that sends it to the entry point and to every channel of one list, in-process or through a driver program, and checks for each envelope the expectations of the case, the open output snapshot and its closed form, the reading back into its type, the input hash recomputed by an implementation of its own, the parity of R15 with the envelope of the entry point, and the absence of the paths, home folder and host name of the run, the case run from two working directories and two home folders giving the same envelope (#221).
- **R38**: THE PROJECT SHALL keep, for every version of every command, a contract case `minimal.json` and a case `maximal.json` whose inputs are the examples of section Commands, and SHALL generate the examples of the tool definitions of that version (ADR 0024) from them.
- **R39**: THE COMMAND LINE SHALL take the canonical input of every command either from `--input <file|->` or from flags generated one to one from the members of its input schema (`--<member>` with hyphens for underscores, a list member given once per element), never both, with the generic flags `--command-version <n>`, `--dry-run` and `--set <section>.<key>=<value>`; SHALL refuse an unknown flag, a flag given twice that is not a list member, and both forms together as a usage error (exit code 2); and SHALL print one envelope on one line of standard output for every outcome, exactly as the engine wrote it, with the message for a person on standard error, its control and ignorable characters escaped.

## Acceptance criteria
- **AC1** (R2): Given each command, when run with an input holding three independent errors, then errors lists all three, each with pointer, reason, expected and fix. Verification: contract test.
- **AC2** (R2): Given a golden input with each field changed or left out in turn, when validated, then every pointer names a field the client can act on. Verification: property test.
- **AC3** (R4): Given a schema snapshot, when an output field is renamed without a version bump, then CI fails. Verification: contract test.
- **AC4** (R6): Given an output larger than the budget, when returned, then it is truncated with a warning and a way to page. Verification: TDD.
- **AC5** (R8): Given a dry run of init, when executed, then no file changes and the planned changes are listed. Verification: end-to-end.
- **AC6** (R10): Given a ledger fixture, when wayloop cost runs, then totals equal the sum of the events in the range. Verification: TDD.
- **AC7** (R11): Given the same input with keys in different orders, when hashed on two platforms, then `input_hash` is identical. Verification: property test.
- **AC8** (R7): Given a project key in the user file, when the configuration is read, then it is refused with the pointer and the fix. Verification: TDD.
- **AC9** (R7, R13): Given a value set by an environment variable, when `wayloop config show` runs, then the value and the source environment are reported. Verification: TDD.
- **AC10** (R14, R15): Given every golden contract case, when run through the entry point and through the command line, then the two envelopes are identical in canonical JSON. Verification: contract test.
- **AC11** (R15): Given an envelope that holds the clock time of the call, a host name or an absolute path, when checked by the contract runner, then the check fails with the pointer of the value; given the same command run at two clock times on the same revision, whose envelope holds the `recorded_at` of a ledger event, then the two envelopes are identical and the check passes. Verification: contract test.
- **AC12** (R16): Given a refused input, when sent through every channel, then each native error form carries the same envelope. Verification: contract test.
- **AC13** (R17): Given an adapter that drops one output field, when the channel reconciler runs, then it fails naming the channel and the pointer of the field. Verification: contract test.
- **AC14** (R14, R15): Given the same input in the function-calling format of each supported provider, when translated, then every translation gives the same `input_hash`. Verification: contract test.
- **AC15** (R2, R18): Given an input with one unknown field and one missing field, when validated, then the envelope has `error` with both errors in `errors`, no `data`, and exit code 1. Verification: contract test.
- **AC16** (R19): Given the registry, when it is enumerated, then each command of section Commands appears once with its identifier, version, ledger read, changes, pageable list and owner, and the annotations of its generated tool definition are `readOnlyHint` true exactly for the commands that change nothing and `destructiveHint` true exactly for those that change files, the tracker or the ledger; given `wayloop nope`, then the envelope has `command` `nope`, the code `usage` and exit code 2; given `wayloop version` and `wayloop steps`, then each prints an envelope with `data` and exit code 0. Verification: TDD.
- **AC17** (R20): Given one ledger fixture loaded from two worktrees of one clone, when `status` runs in each with the same input and context, then the two envelopes are identical byte for byte and `meta.revision` is the hash of the last event; given the same command sent to the entry point with the same loaded ledger through each channel, then the envelopes are identical. Verification: contract test.
- **AC18** (R21): Given, for each command, an input with 150 unknown members, when run, then `error.errors` lists 100 errors in the order the command defines, `error.errors_omitted` is 50 and the first error equals the top level of `error`; given an input with three unknown members, then `errors_omitted` is 0; given a refused input, then no warning of a later check is reported and `diagnostics.checks` is empty. Verification: contract test.
- **AC19** (R21): Given, for each command, an input member `offsat` beside a member `offset` of its schema, when run, then the error `unknown_field` at `/offsat` has `fix` `offset`; given a value refused with `enum` one edit from an accepted value, then `fix` is that value and `expected` lists every accepted value; given a key of 65 characters, then the error has no `fix` and its message quotes at most `QUOTED_CHARS` characters of it. Verification: contract test.
- **AC20** (R22): Given, for each command, text of `MAX_INPUT_BYTES` plus 4,096 bytes on standard input, when run through the command line, then the envelope has `command_input`, the reason `length` at the root, exit code 1, and exactly 4,095 bytes are left unread; given a value nested at `MAX_INPUT_NESTING` levels sent as a value and as text, then both are refused with `length` at the root; given also `--command-version 9`, then the report lists the reasons `enum` and `length` in that order; given `--input /dev/null`, then `input_unreadable` with the reason `state` and exit code 3. Verification: contract test.
- **AC21** (R23): Given every code of the sections Errors of SPEC-0001, SPEC-0002, SPEC-0003 and this specification, when looked up in the table of exit codes, then each gives the exit code its row states; given a report built with `command_input` and `input_unreadable` together, or with a code missing from the table, then the envelope is the failure `internal_error` with exit code 5 and a message naming the defect. Verification: TDD.
- **AC22** (R24): Given a fixture whose only remaining action waits at a merge gate, when `run` ends, then the envelope has `data` with the stop reason that SPEC-0002 gives for a pending merge gate, naming the gate, no `error`, and exit code 4; given the same state, when `next` runs, then it reports the same stop reason with exit code 0. Verification: end-to-end.
- **AC23** (R25): Given the context in read-only mode, when `init` runs, then the envelope has `read_only`, the reason `state`, the pointer `""`, exit code 1, and no file of the project and no line of the ledger changed; given the same context and `--command-version 9`, then the report lists `enum` then `read_only`; given the same context, when `status` runs, then it returns its data. Verification: contract test.
- **AC24** (R26, R8): Given a dry run of `init` on an empty repository, when it runs, then `meta.dry_run` is true, `data.changes` lists each file to create with `target` `file`, `action` `create` and its path in the order of creation, no file exists afterwards and no ledger is created; given a dry run of `status`, then its data equals the data of the same command without the dry run and `meta.dry_run` is true. Verification: contract test.
- **AC25** (R27, R6): Given a ledger of 1,000 events and a budget, when `history` runs, then `data.page.returned` is the largest count whose envelope, warning included, fits the budget, `data.page.total` is 1,000, the warning `output_truncated` has the pointer `/offset` and `fix` equal to `offset` plus `returned`, and the pages read by following each `fix` list every event once, in order; given an offset equal to the total, then `returned` is 0 and no warning is given; given a budget smaller than one event, then one event is returned with the warning; given no budget in the context, then `meta.defaults_applied` holds `DEFAULT_OUTPUT_BUDGET` with the pointer `""` and the reason `default_output_budget`. Verification: property test.
- **AC26** (R28): Given the fixture of SPEC-0002 AC117 and `verifiers` [A, B], when `next` runs, then `data` equals the output of `next_steps` for that state, byte for byte in canonical JSON, and no event is appended; given `verifiers` holding one identity twice, then `command_input` with the reason `duplicate` at the second; given `free_workers` -1, then `command_input` with the reason `range` at `/free_workers`; given a broken ledger, then `data` holds only the stop `ledger_broken` and a warning names the first broken event. Verification: contract test.
- **AC27** (R29): Given a ledger fixture with issues 3, 7 and 12, when `status` runs with `issue` 12, then `data.issues` holds issue 12 only, with `unmet` listing the codes of its unmet readiness conditions; given `issue` 99, which the state does not hold, then `data.issues` is `[]`; given no `issue`, then the issues come in the order 3, 7, 12 and `data.project` holds `input_hashes_count` and `external_ids_count` and no map of input hashes. Verification: contract test.
- **AC28** (R30, R15): Given a ledger fixture, when `history` runs with `issue` 12 and `kinds` [`ruling_recorded`], then `data.events` holds exactly the `ruling_recorded` events whose header names issue 12, in ledger order, each as recorded with its `recorded_at`; given `from_seq` 10 and `to_seq` 5, then `command_input` with the reason `conflict` at `/to_seq`; given the same input run at two clock times on the same revision, then the two envelopes are identical. Verification: contract test.
- **AC29** (R31): Given a ledger with three rulings of issue 12, one revoked, when `rulings` runs with `issue` 12, then two rulings are listed in the order of their events; given `include_revoked` true, then three, the revoked one with `revoked_by` the hash of its `ruling_revoked`; given `milestone` M1 and issue 12 of milestone M2 in the latest plan, then none. Verification: contract test.
- **AC30** (R32, R10): Given calls of issues 3 and 12 in EUR and USD, when `cost` runs with `group_by` [`issue`], then one group per issue in issue order, each with its totals and its `amounts` per currency sorted by currency, and `data.total` equal to the sum of the groups per member; given a call without an issue, then its group has no member `issue`; given `from` not before `to`, then `command_input` with the reason `conflict` at `/to`; given `group_by` [`issue`, `issue`], then `command_input` with the reason `duplicate`. Verification: TDD.
- **AC31** (R33, R13): Given a project file that sets `limits.turns_per_issue` 30, the variable `WAYLOOP_LIMITS_ATTEMPTS` set to `4` and a user file that sets `channel.output_budget_tokens`, when `config show` runs, then `data.values` is sorted by key with the sources `project_file`, `environment` and `user_file` and every other limit with the source `default`, the budgets without a value are in `data.unset`, and a key `<name>_env` shows the name of its variable while the value of that variable appears nowhere in the envelope. Verification: contract test.
- **AC32** (R34): Given a project file with the section `limit`, when `config show` runs, then `config_schema` with the reason `unknown_field`, the pointer `/project/document/limit`, `fix` `limits` and `source` `{file: "wayloop.toml", line: 1}`; given a TOML date as a value, then the reason `type`; given a file larger than `MAX_FILE_BYTES`, then the reason `length` with `source` `{file: "wayloop.toml"}` and no line; given a user file with the section `limits`, then `config_not_personal` with the reason `conflict` at `/user/document/limits` and no `source`. Verification: contract test.
- **AC33** (R35): Given `WAYLOOP_LIMITS_TURNS_PER_ISSUE` set to `30`, when the configuration is resolved, then the key has the value 30 with the source `environment`; given `abc`, then `config_schema` with the reason `type` at `/environment/WAYLOOP_LIMITS_TURNS_PER_ISSUE`; given `WAYLOOP_LIMITS_TURNZ_PER_ISSUE` set to `x9secret`, then the warning `config_variable_unknown` with `fix` `WAYLOOP_LIMITS_TURNS_PER_ISSUE` and the text `x9secret` nowhere in the envelope; given the schema of every section, when the generator runs, then every generated variable name is unique. Verification: TDD.
- **AC34** (R36, R7): Given a list key set in the project file to two entries and in the environment to one, when resolved, then the effective value is the one entry of the environment; given one key set in every layer, then the flag wins, then the environment, the user file and the project file in turn as each higher layer is removed; given a refused project file, when `status` runs through the command line, then the envelope has `command` `status`, the code `config_schema`, exit code 1, `meta.input_hash` the SHA-256 of no bytes, and no input was read. Verification: TDD.
- **AC35** (R37, R17): Given every contract case of every command version, when the runner runs, then it sends each to the entry point, to the command line through a file and through standard input, and to every other channel of its list, and every check of R37 passes; given a case run from two working directories with two home folders, then the envelopes are identical; given a channel driver that writes the absolute path of its working directory into a message, then the runner fails naming the channel and the pointer of the message. Verification: contract test.
- **AC36** (R38): Given a command version without `minimal.json` or `maximal.json`, when the runner runs, then it fails naming the command and the missing case; given the tool definitions generated for every command version, then their examples equal the inputs of these two cases. Verification: contract test.
- **AC37** (R39, R16): Given `wayloop history --issue 12` and `wayloop history --input -` with `{"issue": 12}` on standard input, when run, then the two envelopes are identical byte for byte; given `--issue 12 --input -`, `--issue 12 --issue 13` or `--issux 12`, then each prints a usage envelope and exits with 2; given a control character in a path named on the command line, then standard error shows it escaped and the envelope holds no path. Verification: end-to-end.
- **AC38** (R1, R3): Given every contract case of every command, when run through the entry point, then the envelope has `command`, exactly one of `data` and `error`, `diagnostics` with its three lists and `meta` with its members of ADR 0009 C1, and every default the command applies is listed in `meta.defaults_applied` with its pointer, value and reason. Verification: contract test.
- **AC39** (R5): Given a command that changes state with an `expected_revision` that an event recorded after it made stale for its subject (SPEC-0002 section Revisions), when it runs, then it is refused with `revision_stale`, the reason `stale`, the current revision in `expected`, exit code 1, and nothing is appended; given the command without `expected_revision`, then `command_input` with the reason `missing` at `/expected_revision`. Verification: TDD.
- **AC40** (R9, R4): Given the registry, when `just generate` runs, then every command version has `schemas/commands/<command>/v<N>.json` and `v<N>.output.json` and its manifest, and a second run changes no byte. Verification: contract test.
- **AC41** (R12): Given a ledger fixture, when `status`, `history`, `rulings`, `cost` and `next` run, then `meta.revision` is the hash of its last event; given `validate`, `config show`, `version` and `steps`, then `meta` has no `revision`; given a broken ledger, then `meta.revision` is the hash of the last valid event. Verification: contract test.

## Commands

Every command is one row of the registry (R19). "Reads ledger" means the runtime loads the ledger and passes it to the entry point (R20). "Changes" decides read-only mode (R25), dry run (R26) and the tool annotations (ADR 0024). A command owned by another specification follows every rule of this one; its data and its own codes are in its specification.

| Identifier | Command line | Owner of the data | Reads ledger | Changes | Pageable list |
| --- | --- | --- | --- | --- | --- |
| `validate` | `wayloop validate` | SPEC-0001 | no | nothing | none |
| `init` | `wayloop init` | SPEC-0001 (#5) | no | files, ledger | none |
| `next` | `wayloop next` | this specification | yes | nothing | none |
| `status` | `wayloop status` | this specification | yes | nothing | `/data/issues` |
| `history` | `wayloop history` | this specification | yes | nothing | `/data/events` |
| `rulings` | `wayloop rulings` | this specification | yes | nothing | `/data/rulings` |
| `cost` | `wayloop cost` | this specification | yes | nothing | `/data/groups` |
| `config_show` | `wayloop config show` | this specification | no | nothing | none |
| `version` | `wayloop version` | this specification (Q2) | no | nothing | none |
| `steps` | `wayloop steps` | this specification (Q2) | no | nothing | none |
| `run` | `wayloop run` | SPEC-0006 | yes | ledger, tracker | none |
| `plan`, `issues` | `wayloop plan`, `wayloop issues` | Q11 | yes | tracker | none |
| `survey` | `wayloop survey` | SPEC-0011 | no | files | none |
| `ledger_verify`, `ledger_snapshot`, `ledger_recover` | `wayloop ledger verify`, `snapshot`, `recover` | SPEC-0003 | yes | nothing, ledger, ledger | none |

`init` and `ledger_recover` are person-only (SPEC-0003, section Person-only commands): they are in the registry, and no channel other than an interactive terminal exposes them. The inputs that change the state of the loop (`claim_requested`, `step_requested`, `handover_submitted` and the others of SPEC-0002 section Inputs) are sent by the runtime and by `run`; this specification gives them the rules of R5, R21 and R22, and SPEC-0002 their members.

A filter that names an issue, a session or a milestone the state does not hold is not an error: the list is empty. An integer member is an integer from 0 unless its row says otherwise; times are `Timestamp` values of SPEC-0003 R27 (whole seconds of UTC with `Z`).

### validate

Input, data and codes: `docs/en/reference/validate.md` and SPEC-0001. Minimal and maximal inputs:

```json
{"documents": []}
```

```json
{"documents": [{"format": "markdown", "text": "# SPEC-0009: Example\n", "origin": {"file": "specs/0009-example/spec.md"}}],
 "base": [{"id": "SPEC-0009", "status": "draft"}], "policy": {"types": ["feat"], "scopes": ["cli"], "areas": ["cli"]},
 "adrs": [9, 10], "milestones": ["M1"], "locations": ["specs"], "language": "en"}
```

### next

| Member | Type | Required | Meaning |
| --- | --- | --- | --- |
| `free_workers` | integer from 0 | yes | Workers free for actions that need one (SPEC-0002 R5) |
| `verifiers` | list of `{executor, holder}` | yes | The identities the caller can dispatch (SPEC-0002 R86); `[]` means none; an identity given twice is refused with `duplicate` |

Data: `{actions, ready, stops}`, the output of `next_steps` in the contract types of SPEC-0002.

```json
{"free_workers": 0, "verifiers": []}
```

```json
{"free_workers": 3, "verifiers": [{"executor": "claude", "holder": "agent-1"}, {"executor": "codex", "holder": "agent-2"}]}
```

### status

| Member | Type | Required | Meaning |
| --- | --- | --- | --- |
| `issue` | issue number from 1 | no | Only this issue in `data.issues`; absent: every planned task issue |
| `offset` | integer from 0 | no | First item of `data.issues` (R27); absent: the first |

Data: `{project, issues, page}` (R29).

```json
{}
```

```json
{"issue": 12, "offset": 0}
```

### history

| Member | Type | Required | Meaning |
| --- | --- | --- | --- |
| `issue` | issue number from 1 | no | Events whose header names this issue |
| `session` | session identifier (SPEC-0003 R47) | no | Events whose header names this session |
| `kinds` | list of event kinds of the catalogue of SPEC-0003 | no | Events of these kinds; a kind given twice is refused with `duplicate`, an unknown kind with `enum` |
| `from_seq`, `to_seq` | integer from 0 | no | Events with `seq` at least `from_seq` and at most `to_seq`; `to_seq` below `from_seq` is refused with `conflict` at `/to_seq` |
| `offset` | integer from 0 | no | As for `status` |

Data: `{events, page}` (R30).

```json
{}
```

```json
{"issue": 12, "session": "session-0a1b2c3d-2026-11-30-01", "kinds": ["ruling_recorded", "step_started"], "from_seq": 10, "to_seq": 500, "offset": 40}
```

### rulings

| Member | Type | Required | Meaning |
| --- | --- | --- | --- |
| `issue` | issue number from 1 | no | Rulings of this issue |
| `milestone` | milestone identifier | no | Rulings of the issues of this milestone in the latest `plan_observed` |
| `include_revoked` | boolean | no | Also the revoked rulings; absent: active rulings only, the meaning of absence and not a default |
| `offset` | integer from 0 | no | As for `status` |

Data: `{rulings, page}` (R31).

```json
{}
```

```json
{"issue": 12, "milestone": "M1", "include_revoked": true, "offset": 20}
```

### cost

| Member | Type | Required | Meaning |
| --- | --- | --- | --- |
| `from`, `to` | `Timestamp` | no | Range of `recorded_at`, `from` included and `to` excluded; `from` not before `to` is refused with `conflict` at `/to` |
| `issue` | issue number from 1 | no | Calls of this issue |
| `milestone` | milestone identifier | no | Calls charged to this milestone (SPEC-0002 R29) |
| `group_by` | list of `issue`, `phase`, `role`, `executor` | no | Members of the key of a group, written in this fixed order whatever the order given; a value given twice is refused with `duplicate`; absent or `[]`: no group |
| `offset` | integer from 0 | no | As for `status` |

Data: `{total, groups, page}`. `total` and each group hold the cost totals `{tokens_in, tokens_out, duration_ms, executor_calls, calls_without_cost, model_turns, amounts}`, `amounts` a list of `{currency, cost_micros}` sorted by currency (the type of the summary of SPEC-0003, Q7); each group adds `key`, an object with the members of `group_by`, where a member is absent when the calls of the group have none, such as a call of a project step without an issue.

```json
{}
```

```json
{"from": "2026-11-01T00:00:00Z", "to": "2026-12-01T00:00:00Z", "issue": 12, "milestone": "M1", "group_by": ["issue", "phase", "role", "executor"], "offset": 0}
```

### config show

| Member | Type | Required | Meaning |
| --- | --- | --- | --- |
| `project` | entry `{format, document, lines, error}` | no | The project file, with the members and rules of an entry of `documents` of `validate` (one type): `document` with its `lines`, or `unreadable` with its `error`; absent: there is no project file |
| `user` | entry `{format, document, error}` | no | The user file, as `project` without `lines`; absent: there is no user file |
| `environment` | object from a variable name to its text | no | The variables whose name starts with `WAYLOOP_` (R35); absent or `{}`: none |
| `flags` | list of `{key, value}`, both text | no | The values of `--set`, in the order given; a key given twice is refused with `config_schema`, reason `duplicate` |

Data: `{values, unset}` (R33).

```json
{}
```

```json
{"project": {"format": "document", "document": {"limits": {"turns_per_issue": 30}}, "lines": {"/limits": 1, "/limits/turns_per_issue": 2}},
 "user": {"format": "document", "document": {"channel": {"output_budget_tokens": 6000}}},
 "environment": {"WAYLOOP_LIMITS_ATTEMPTS": "4"}, "flags": [{"key": "channel.read_only", "value": "true"}]}
```

### version and steps

Input: the empty object, both minimal and maximal: `{}`. Data of `version`: `{name}`, `wayloop`, the engine version being in `meta.engine_version`; data of `steps`: `{issue_steps}`, the steps of the issue cycle in their order (Q2).

## Configuration

The project file is `wayloop.toml` at the root of the project, committed and reviewed. The user file is `$XDG_CONFIG_HOME/wayloop/config.toml` when that variable holds an absolute path, and `~/.config/wayloop/config.toml` otherwise (ADR 0010; Windows: Q6). The runtime finds and reads the files, parses TOML into a JSON value with the lines of the project file, and passes them to the core; the core decides everything else (R34 to R36). Errors of the project file carry `source` `{file: "wayloop.toml", line}`; errors of the user file and of the environment carry no `source`, since their place is outside the project and its path is absolute (R15).

Both files have one schema, generated from one type of `wayloop-schemas` into two contracts of the new area `config`: `config/project` holds every section, `config/user` the personal sections only. They follow rule (B) of ADR 0030, as the area `inputs`. A section whose owner specification is not approved has no member in version 1 and gains its members additively with that specification.

| Section | Owner of its members | Personal | Version 1 |
| --- | --- | --- | --- |
| `governance` | SPEC-0002 (`approvers`, R44; Q5) | no | yes |
| `limits` | SPEC-0002 section Limits and budgets | no | yes |
| `budgets` | SPEC-0002 section Limits and budgets | no | yes |
| `ledger_budgets` | SPEC-0003 R37 | no | yes |
| `policy` | SPEC-0021 and SPEC-0002 section Autonomy profiles | no | yes |
| `channel` | this specification: `output_budget_tokens` (size tokens, minimum `MIN_OUTPUT_BUDGET`, Q4), `read_only` (boolean) | yes | yes |
| `roles`, `tracker` | SPEC-0008, SPEC-0005 | no | no members |
| `executors`, `routing`, `notifications` | SPEC-0008, SPEC-0008, SPEC-0007 | yes | no members |

The default of a key is given by its owner; a key without a default and without a value is listed in `data.unset` of `config show` (R33) and is not an error there; the command that needs it refuses its absence under its own specification (for example `budget_missing` of SPEC-0002 R53). The configuration a decision of the loop uses is the one recorded by `limits_set` and `policy_set` (SPEC-0002 R7), carried by `run_start_requested`; the files are never read at the time of a decision.

The command line builds the context of every command from the resolved configuration: `channel.output_budget_tokens` gives the output budget, `channel.read_only` the read-only mode; `--command-version` and `--dry-run` are flags only. A key absent from every layer leaves the setting out of the context, and the engine applies and reports its default (R27).

## Output budget and paging

A pageable list is the one list of the data of a command that grows with the ledger or the plan (section Commands). The budget is counted in size tokens, the bytes of the canonical JSON divided by four, rounded up (SPEC-0002 section Limits and budgets), with the type `SizeTokens`. The engine computes the size of the envelope it writes once per candidate count, adding the sizes of the items one by one, so that the work stays linear in the size of the list. Only the pageable list is cut: the error report is bounded by `REPORT_ERRORS_MAX` (R21), warnings are not bounded (ADR 0009, amendment of 2026-11-30), and a command without a pageable list ignores the budget and lists no default for it.

`data.page` is one type, `Page`, defined once and used by every pageable command: `offset`, the offset applied, from 0; `returned`, the items in this page; `total`, the items of the list at `meta.revision`. A client that pages compares `meta.revision` of each page: when it changed, the pages may overlap or skip an item, except for `history`, whose list only grows.

## Errors

Codes common to every command (decided by the maintainer on 2026-11-20, completed on 2026-11-30 with #53). The codes of each command are in its specification and its reference page; every code of every specification is in the one table of R23.

| Code | Reasons | Exit code | Meaning |
| --- | --- | --- | --- |
| `command_input` | `syntax`, `duplicate`, `missing`, `unknown_field`, `type`, `enum`, `length`, `range`, `requires`, `conflict` | 1 | The input of the command is refused: it is not JSON (`syntax`), a number is beyond the range of a double (`range`), it repeats a key (`duplicate`), it is beyond the bounds of R22 (`length`, at the root), it breaks the input schema or a rule of the input, or the context requests a version of the command the engine does not run (`enum`, the known versions in `expected`) or a setting outside its range (`range`, pointer `""`) |
| `read_only` | `state` | 1 | The context is in read-only mode and the command changes files, the tracker or the ledger (R25) |
| `config_schema` | `syntax`, `duplicate`, `missing`, `unknown_field`, `type`, `enum`, `length`, `range` | 1 | A layer of the configuration breaks its schema: a file that does not parse (`syntax`, with its line when the parser gives one), a file beyond `MAX_FILE_BYTES` or `MAX_DOCUMENT_BYTES` (`length`), an unknown section or key (`unknown_field`, the closest name in `fix`), a value of another type, a TOML date or time included, or an environment or flag value that does not read as its type (`type`), a value outside its range (`range`), a key given twice in `flags` (`duplicate`) |
| `config_not_personal` | `conflict` | 1 | The user file sets a key of a section that is not personal (ADR 0010); no `fix` |
| `revision_stale` | `stale` | 1 | Owned by SPEC-0002 (R41): the expected revision of a command that changes state is stale; the current revision in `expected` |
| `usage` | `syntax` | 2 | The channel was not used as documented, for example a command line its adapter does not understand (R39); `command` is the command named, empty when none |
| `input_unreadable` | `missing`, `state` | 3 | The channel could not read what the command needs from the environment, the input, a file, a folder or a configuration file: it does not exist (`missing`) or cannot be read (`state`); the envelope holds no path |
| `ledger_missing`, `ledger_locked`, `ledger_storage_unsupported` | as SPEC-0003 gives them | 3 | Owned by SPEC-0003 (R63, section One writer and concurrency, R51): the ledger cannot be used |
| `internal_error` | `internal` | 5 | The engine could not compute the result; the input may be valid |

Warnings common to every command:

| Code | Reason | Pointer | Meaning |
| --- | --- | --- | --- |
| `output_truncated` | `length` | `/offset` | The pageable list has items after this page; `fix` is the offset of the next page (R27) |
| `config_variable_unknown` | `unknown_field` | `/environment/<name>` | A variable that starts with `WAYLOOP_` names no key; `fix` is the closest name, the value is never quoted (R35) |

The integrity codes of the ledger (SPEC-0003, section Integrity) are warnings of the commands that read state (SPEC-0003 R33) and refusals of an append, with exit code 3 (Q14, recommended).

The command line prints an envelope for every outcome of a command, exit codes 2 and 3 included, with `error` and no `data`; the message for a person goes to standard error. When no input was read (usage, unreadable input, refused configuration), `meta.input_hash` is the SHA-256 of no bytes. A report holds codes of one exit code only (R23): the input is checked before the ledger is loaded, so a refused input never meets a ledger error in one report.

## Exit codes

One table of `wayloop-schemas`, `ExitCode::code`, is the one source of each number (ADR 0009 C7).

| Exit code | When |
| --- | --- |
| 0 | The command succeeded: the envelope has `data` |
| 1 | The input, the configuration or the request in its context is refused: the envelope has `error` with a code of exit code 1 |
| 2 | The channel was not used as documented: the envelope has `error` with the code `usage` |
| 3 | What the command needs from the environment cannot be read or used: the envelope has `error` with a code of exit code 3; or standard output cannot be written, and no envelope is printed |
| 4 | A command that runs the loop stopped because every remaining action waits for a person: the envelope has `data` with the stop reasons (R24) |
| 5 | The engine failed: the envelope has `error` with the reason `internal` |

## Contract runner

The cases are the files `tests/contract/<command>/v<N>/<case>.json` in the format of `tests/contract/README.md`, extended additively: `context` may hold `command_version`, `dry_run`, `read_only` and `output_budget`; `ledger` names a fixture ledger under `tests/contract/_ledgers/<name>/` for a command that reads it. Expected values come from the specifications, never from the code under test.

The runner is one library of a workspace crate that is not published, at the adapter level of the crate layout, used by the tests of every channel. Its list of channels holds the entry point, the command line in-process, the built binary through a file and through standard input, and, as each is built, the SDKs and the MCP server through a driver program. A driver reads one request `{command, input | input_text, context, ledger}` as JSON on standard input, sends it through its native form and writes on standard output the envelope rebuilt by its inverse translation, with its exit code; it decides nothing. The runner compares every envelope with the envelope of the entry point in canonical JSON, and the output of the binary also byte for byte with `envelope_json`; a difference fails with the channel, the case and the pointer.

## Interfaces
- Commands added, each with `schemas/commands/<command>/v1.json`, `v1.output.json` and its manifest, generated from its types (ADR 0030): `next`, `status`, `history`, `rulings`, `cost`, `config_show`, `version`, `steps` (Q2). New contracts, additive.
- `envelope/result` v1, which no release holds: `meta.revision` (R12), optional, additive.
- Contract area `config` with `config/project` v1 and `config/user` v1 (R34), new; `Area` gains the value `config`.
- Shared types defined once in `wayloop-schemas`: `Page` (R27), `PlannedChange` `{target, action, path | issue}` with `target` `file`, `tracker` or `ledger` and `action` `create`, `update` or `delete` (R26), the cost totals shared with `ledger/summary` (Q7), and the table from error code to exit code (R23).
- `ledger/summary` v1, which no release holds: the cost totals gain `model_turns` when Q7 is answered yes; a change of the area `ledger` before its first release, allowed by the amendment of ADR 0030 of 2026-11-22.
- Context of the entry point: `read_only` and `output_budget` added beside `dry_run` and `command_version`; the entry point gains the loaded ledger as a fourth argument for the commands that read it (R20, Q3), an amendment of ADR 0028.
- Error codes added (ADR 0009 C8): `read_only`, `config_schema`, `config_not_personal`; warnings `output_truncated`, `config_variable_unknown`; default reason `default_output_budget`. No code is renamed or reused.
- Command line: `wayloop version` and `wayloop steps` print an envelope in place of their bare JSON (Q2); there was no contract for their output, so no contract breaks.
- Constants added to `wayloop-core`: `DEFAULT_OUTPUT_BUDGET` and `MIN_OUTPUT_BUDGET` (Q4).

## Open questions
- [ ] **Q1. Human-readable output in addition to JSON, or JSON only with a separate renderer?** Recommendation: JSON only from every channel; a renderer for people, if any, reads the envelope outside the contract, so that parity (R15) never depends on a text format.
- [ ] **Q2. Do `version` and `steps` become commands of the registry that print the envelope?** Recommendation: yes, as written in R19 and section Commands; today they print bare JSON outside R1, the only outputs of the command line that do.
- [ ] **Q3. May the entry point take the loaded ledger as a fourth argument?** ADR 0028 names three (command, canonical input, context). Recommendation: yes, by an amendment of ADR 0028, as R20 says; the alternative, the state inside the context, would give the context two meanings (channel settings and data).
- [ ] **Q4. Value of `DEFAULT_OUTPUT_BUDGET` and `MIN_OUTPUT_BUDGET`?** Recommendation: 8,000 and 256 size tokens; 256 is the floor of the ledger budgets of SPEC-0003 R37, and 8,000 keeps one page well inside the context of current agents.
- [ ] **Q5. Where does the list of approvers live in `wayloop.toml`?** ADR 0010 names no section for it. Recommendation: `governance.approvers`, a section of its own, so that `limits` keeps numbers only and the variable `WAYLOOP_GOVERNANCE_APPROVERS` follows R35.
- [ ] **Q6. Location of the user file on Windows?** ADR 0010 gives the XDG location only. Recommendation: `%APPDATA%\wayloop\config.toml`, with `$XDG_CONFIG_HOME` first when it is set, as on other platforms.
- [ ] **Q7. One type for the cost totals of `cost` and of the summaries, with `model_turns` added to both?** Recommendation: yes; one type keeps one meaning, and `ledger/summary` v1 is unreleased.
- [ ] **Q8. Is `data.documents` of `validate` a pageable list?** It can hold `MAX_FILES` entries. Recommendation: not in version 1; its size is bounded by the set, and a version 2 can page it when a user needs it.
- [ ] **Q9. Exit code of a refused configuration: 1 (input error) or 3 (environment error)?** Recommendation: 1, as R36 and section Errors say: the person fixes a file of the project or a variable, as for an input; 3 stays for what cannot be read.
- [ ] **Q10. Is an unknown `WAYLOOP_` variable a warning or an error?** Recommendation: a warning with its fix (R35): a variable of another tool or of a later version must not stop every command, and the warning keeps the typo visible.
- [ ] **Q11. Which specifications own `plan` and `issues`?** Recommendation: SPEC-0013 for both (generation of plan items and idempotent issues, ADR 0017), with the tracker calls in SPEC-0005.
- [ ] **Q12. The bounds of every input live in `wayloop_core::artifacts::locations`, a module of `validate`. Move them?** Recommendation: move `MAX_INPUT_BYTES`, `MAX_INPUT_NESTING` and `counted_bytes` to the module of the commands in the task that adds the second command, keeping one definition and the file bounds where they are.
- [ ] **Q13. Is a dry run of a command that changes nothing accepted?** Recommendation: yes, with no effect and `meta.dry_run` true (R26), so that an agent can set it for every call of a session.
- [ ] **Q14. Exit code of a refusal for a broken or regressed ledger?** SPEC-0003 refuses every append and gives no exit code. Recommendation: 3, an environment error, as `ledger_missing` and `ledger_locked`: the store, not the input, must be repaired, by a person (SPEC-0003 R34).
