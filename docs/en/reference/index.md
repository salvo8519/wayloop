# Reference

This section is for the reference of the commands, the JSON contracts and the error codes of
Wayloop. There is no release yet; what comes next is in the [roadmap](../project/roadmap.md).

## Commands of a build from source

The `wayloop` binary built from `crates/wayloop-cli` answers the commands below. Each prints one
line of JSON on standard output. `version` and `steps` exit with code 0; the version is the one
of the workspace manifest. `validate` checks artifacts and inputs against their schemas and is
described on its own page, [wayloop validate](validate.md).

| Command | Output |
| --- | --- |
| `wayloop version` (also `wayloop --version`) | The name and the version of the engine |
| `wayloop steps` | The identifiers of the steps of the issue cycle, in order |
| `wayloop validate --input <file\|->` | The envelope of the validation of a set of artifacts ([wayloop validate](validate.md)) |

```console
$ cargo run -q -p wayloop-cli -- version
{"name":"wayloop","version":"0.0.0"}
$ cargo run -q -p wayloop-cli -- steps
{"issue_steps":["claim","reanalysis","counter_review","checklist","build","verify","review","pull_request","merge"]}
```

Any other command, or no command, prints on standard output the envelope of a usage error
(code `usage`, described in [wayloop validate](validate.md#errors)), prints a usage line on
standard error, and exits with code 2:

```console
$ cargo run -q -p wayloop-cli 2>&1 >/dev/null
wayloop: No command was given. Commands: version, steps, validate [<path>...] [--base <ref>] [--command-version <n>], validate --input <file|-> [--command-version <n>].
```

When standard output cannot be written, for example because the reading end of a pipe is
closed, the command prints the cause on standard error and exits with code 3, an environment
error. The exit codes follow
[ADR 0009](../project/adr/0009-contract-guidelines.md) (C7).

The step identifiers are `snake_case` values of the contract, as every enum value of the JSON
contracts ([ADR 0009](../project/adr/0009-contract-guidelines.md), C4), and have the same
spelling in every channel. Other spellings, such as the labels of the issue tracker, are
produced by the adapters from these values. Adding a step is an additive change; renaming or
removing a step is a breaking change of the contract. They are the values of `step` in the
hand-over record and the hand-over input. The steps themselves are described in
[The loop](../concepts/the-loop.md#the-issue-cycle).

## JSON contracts

The schemas of the contracts are published with this site, each at the URL of its `$id`, under
`https://salvo8519.github.io/wayloop/schemas/`. The history of every contract, with the files
of each version and their SHA-256, is in `schemas/index.json` at the same address, and in
`index.json` in the folder of each contract.

| Contract | History, with the current version and the file of each version |
| --- | --- |
| Brief ([wayloop validate](validate.md)) | `schemas/artifacts/brief/index.json` |
| Council report ([wayloop validate](validate.md)) | `schemas/artifacts/council_report/index.json` |
| Gate issue ([wayloop validate](validate.md)) | `schemas/artifacts/gate/index.json` |
| Milestone ([wayloop validate](validate.md)) | `schemas/artifacts/milestone/index.json` |
| Epic ([wayloop validate](validate.md)) | `schemas/artifacts/epic/index.json` |
| User story ([wayloop validate](validate.md)) | `schemas/artifacts/story/index.json` |
| Living specification, in normalised form ([wayloop validate](validate.md)) | `schemas/artifacts/specification/index.json` |
| Change delta ([wayloop validate](validate.md)) | `schemas/artifacts/change/index.json` |
| Task ([wayloop validate](validate.md)) | `schemas/artifacts/task/index.json` |
| Hand-over record and hand-over input ([wayloop validate](validate.md)) | `schemas/artifacts/handover/index.json` |
| Pull request input ([wayloop validate](validate.md#pull-request-and-commit-inputs)) | `schemas/inputs/pull_request/index.json` |
| Commit input ([wayloop validate](validate.md#pull-request-and-commit-inputs)) | `schemas/inputs/commit/index.json` |
| Input and result of `wayloop validate` ([wayloop validate](validate.md)) | `schemas/commands/validate/index.json` |
| Envelope of every command result ([ADR 0009](../project/adr/0009-contract-guidelines.md), C1) | `schemas/envelope/result/index.json` |
| Event of the ledger, one contract per kind ([Ledger](../concepts/ledger.md)) | `schemas/events/<kind>/index.json` |
| Result of the step `pull_request`: the pull request and the head of its branch after the step, required | `schemas/results/pull_request/index.json` |

The schema of an event is its header, common to every kind, with the payload of its kind and the
constants `kind` and `schema_version` of its contract. The kinds registered are
`approval_recorded`, `artifact_status_changed`, `attempt_failed`, `branch_changes_observed`,
`budget_exhausted`, `budget_restored`, `checklist_item_checked`, `checklist_item_confirmed`,
`checklist_item_refuted`, `checklist_items_defined`, `checkout_acquired`, `checkout_released`,
`coverage_planned`, `coverage_verdict`, `executor_call_recorded`, `gate_bypassed`,
`gate_opened`, `gate_resolved`, `gate_waived`, `gate_withdrawn`, `handover_recorded`,
`input_ignored`, `issue_blocked`, `issue_done`, `issue_unblocked`, `lease_renewed`,
`ledger_created`, `limits_set`, `min_engine_version_raised`, `plan_observed`, `policy_set`,
`pull_request_checks_completed`, `pull_request_closed`, `pull_request_merged`,
`pull_request_opened`, `pull_request_reopened`, `pull_request_review_submitted`,
`pull_request_synchronized`, `question_answered`, `reconciliation_required`, `result_rejected`,
`ruling_recorded`, `session_ended`, `session_started`, `step_completed`, `step_failed`,
`step_retried`, `step_started` and `torn_tail_discarded`. A kind that is not registered is not
read. Every change of a released version of an event contract is a new version, additive
changes included, because an older engine refuses a member it does not know. The error codes
that the events carry, and those of the guards of the state machine, are on
[Error codes of the ledger and the state machine](errors.md).

The identifier of an item of a checklist is in the named format `item-id`, `C` and a number
from 1 to 4294967295 without a leading zero, and lists of identifiers are ordered by that
number, `C9` before `C10`. An item is `{id, phase, kind}` with the one target member of its
evidence kind: `check` for `command`, the name of a check as the policy names it; `path` for
`file`, a project path; `test` for `test`, `{file, name}`; `requirement` for `requirement`, a
requirement `<spec>/R<k>` or an acceptance criterion `<spec>/R<k>/AC<k>`, in the named format
`requirement-ref`. A choice between members is written as a discriminant and the member it
names, and the other members are refused: the evidence of a check names its `form`
(`head_sha`, `red_commit` or `citations`), and an approval names what it `approves` (`gate` or
`status_change`).

A version, once released, changes only additively: a new optional input member, a new output
member, a new `enum` value. Any other change is a new version, published beside the earlier
one, which never changes. Clients accept members and `enum` values they do not know
([ADR 0009](../project/adr/0009-contract-guidelines.md), C5).
