# Reference

This section is for the reference of the commands, the JSON contracts and the error codes of
Wayloop. There is no release yet; what comes next is in the [roadmap](../project/roadmap.md).

## Commands of a build from source

The `wayloop` binary built from `crates/wayloop-cli` answers the commands below, the commands
of the registry of the engine. Each prints one envelope on one line of standard output, with
`data` when it succeeds and `error` otherwise, and exits with the exit code of the envelope. Each
takes its input from `--input <file|->`, the version of the command from
`--command-version <n>` and keys of the configuration from `--set <section>.<key>=<value>`;
without `--input`, `version` and `steps` send the empty object, `validate` reads the project,
`init` reads what exists of its structure and of its ledger, and `config show` sends the layers
of the configuration. Every command reads the configuration
first ([Configuration](configuration.md)); the options and the output are described on
[The command line](command-line.md).

| Command | Data | Page |
| --- | --- | --- |
| `wayloop version` (also `wayloop --version`) | The name of the engine; its version is `meta.engine_version` | [wayloop version and wayloop steps](version.md) |
| `wayloop steps` | The identifiers of the steps of the issue cycle, in order | [wayloop version and wayloop steps](version.md) |
| `wayloop validate` | The validation of a set of artifacts and inputs | [wayloop validate](validate.md) |
| `wayloop config show` | The value of every key of the configuration with its source, and the keys without a value | [wayloop config show](config-show.md) |
| `wayloop init` | The changes that create the structure of a project and its ledger | [wayloop init](init.md) |

A command of several words, such as `config show`, is named by its words, its identifier
`config_show` split at the underscores; the identifier written as one word names no command.
Any other command, or no command, prints on standard
output the envelope of a usage error (code `usage`, described in
[wayloop validate](validate.md#errors)) whose `command` is the first word given, prints a usage
line on standard error, and exits with code 2:

```console
$ cargo run -q -p wayloop-cli 2>&1 >/dev/null
wayloop: No command was given. Commands: config show, init, steps, validate, version, each with [--input <file|->] [--command-version <n>] [--dry-run] [--set <section>.<key>=<value>]...; validate also [<path>...] [--base <ref>] without --input; init also --run-by <handle> without --input.
```

When standard output cannot be written, for example because the reading end of a pipe is
closed, the command prints the cause on standard error and exits with code 3, an environment
error. The exit codes follow
[ADR 0009](../project/adr/0009-contract-guidelines.md) (C7).

The step identifiers that `wayloop steps` gives are described on
[wayloop version and wayloop steps](version.md). Other spellings, such as the labels of the
issue tracker, are produced by the adapters from these values. Adding a step is an additive
change; renaming or removing a step is a breaking change of the contract.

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
| Input and result of `wayloop version` ([wayloop version and wayloop steps](version.md)) | `schemas/commands/version/index.json` |
| Input and result of `wayloop steps` ([wayloop version and wayloop steps](version.md)) | `schemas/commands/steps/index.json` |
| Envelope of every command result ([ADR 0009](../project/adr/0009-contract-guidelines.md), C1) | `schemas/envelope/result/index.json` |
| Event of the ledger, one contract per kind ([Ledger](../concepts/ledger.md)) | `schemas/events/<kind>/index.json` |
| Projection `state.yaml` of the ledger: the revision, the `seq` and the state of the engine by value, with the sizes of the members that grow with the ledger ([Ledger](../concepts/ledger.md)) | `schemas/ledger/projection/index.json` |
| State of the engine as a snapshot holds it: the same state with those members in full, and no map of the events of the segment. The engine checks the rules its schema cannot state when it writes the state and when it reads it back: a dispatch of `review` gives its items due, one of `verify` both its lists or neither, and every item due is an item of the checklist ([Ledger](../concepts/ledger.md)) | `schemas/ledger/state/index.json` |
| Result of the step `pull_request`: the pull request and the head of its branch after the step, required | `schemas/results/pull_request/index.json` |
| Result of the steps `reanalysis`, `checklist`, `build` and `review`: the context, the rulings, the items declared and the marks on items already defined, and a question of an agent | `schemas/results/<step>/index.json` |
| Result of the step `counter_review`: the same members and the objections, each with the ruling that settles it | `schemas/results/counter_review/index.json` |
| Result of the step `verify`: the head verified, the conclusion of each check of the dispatch, the facts of each item it lists, and the first error of a failure, at most 1,000 characters, the bound of every `first_error` | `schemas/results/verify/index.json` |

The schema of an event is its header, common to every kind, with the payload of its kind and the
constants `kind` and `schema_version` of its contract. The kinds registered are
`approval_recorded`, `artifact_status_changed`, `attempt_failed`, `branch_changes_observed`,
`budget_exhausted`, `budget_restored`, `checklist_item_checked`, `checklist_item_confirmed`,
`checklist_item_refuted`, `checklist_items_defined`, `checkout_acquired`, `checkout_released`,
`coverage_planned`, `coverage_verdict`, `executor_call_recorded`, `gate_bypassed`,
`gate_opened`, `gate_resolved`, `gate_waived`, `gate_withdrawn`, `handover_recorded`,
`hold_removed`, `input_ignored`, `issue_blocked`, `issue_done`, `issue_unblocked`, `lease_renewed`,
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

An item of type task of `plan_observed` carries its `title`, required, as the tracker gives it:
the engine derives the branch of the claim of the task from it, never from the claim.

A `pull_request_opened` carries `closing_issues`, required: the issues its body closes with a
closing keyword, read as `wayloop validate` reads the links of a pull request, sorted by number,
each once, `[]` when it closes none, and at most two: when the body closes more than one, the
first two in the order of the body, where the reading stops. The body itself stays on the
tracker.

A `gate_waived` of a question carries the fixed resolution of its category. For a question
`lane_overlap`, the resolution is read from the options of the question: `rebuild` when it
offers `rebuild`, else `wait` when it offers `wait`; a question that offers neither is not
waived, and its gate is opened for a person.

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

The question of a gate of kind `question` names, for the category `lane_overlap`, the `lane`
whose active work the changed paths overlap and the overlapping `paths`, at least one; both are
refused for any other category. Every removal of a hold is recorded by `hold_removed`, with the
reason of the hold, its gate for a question, and the final state of the issue after the whole
input, the same for every removal of one input; the removal of the last hold is followed by
`issue_unblocked`, which resumes the issue at that state and does not repeat the reason of
the hold.

A version, once released, changes only additively: a new optional input member, a new output
member, a new `enum` value. Any other change is a new version, published beside the earlier
one, which never changes. Clients accept members and `enum` values they do not know
([ADR 0009](../project/adr/0009-contract-guidelines.md), C5).
