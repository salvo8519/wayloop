# Error codes of the ledger, the state machine, the channel and the configuration

Some codes of the error report of
[ADR 0009](../project/adr/0009-contract-guidelines.md) (C3) are carried by an event of the
ledger rather than by the envelope of a command: a result or an observation that the engine does
not refuse is recorded, with its code, by `result_rejected` or `input_ignored`. The codes below
are defined with the contracts of the events (`wayloop-schemas`) or with the guards of the state
machine (`wayloop-core`, SPEC-0002 section Errors), each with one meaning and, when it has one, the
one shape of its member `found`. The codes of `wayloop validate` are on its own
page ([wayloop validate](validate.md#errors)).

| Code | Reason | Recorded by | `expected` | `found` | Meaning |
| --- | --- | --- | --- | --- | --- |
| `result_head_mismatch` | `state` | `result_rejected` | None for the result of `verify`; for the result of `pull_request`, the head that `verify` verified | The head the result named: the full name of a commit, 40 or 64 lower-case hexadecimal digits, and no other shape | A result names a head other than the one its step must check or produce: `verify` names a head that the pull request has left, or the recorded head while a failed required check asks for a new head (`head_pending`, SPEC-0002 Q23); `pull_request` names a head other than the verified head while the pull request has not moved after `verify` |
| `head_unchanged` | `state` | `input_ignored` | The recorded head | None | A `pull_request_synchronized` names the head already recorded for the pull request; nothing else changes |
| `checklist_items_unchecked` | `missing` | `result_rejected` | The items of the phase that are not checked | None | A result would move the issue out of a cycle phase while an item of that phase is not checked |
| `checklist_confirmation_missing` | `missing` | `result_rejected` | The items due of the dispatch of `review` that the result does not answer | None | A result of a dispatch of `review` does not answer, `confirmed` or `refuted`, every item due for its confirmation |
| `checklist_item_invalid` | `enum`, `missing`, `conflict`, `requires`, `state`, `length` | `result_rejected` | For `enum`, the phases the step may declare (empty for a lens of `review`), the evidence form of the kind of the item, or the kind of the item; none for the other reasons | For `length` only: the count the items declared by agents for the issue would reach, an integer | An entry of the checklist part of a result that the rules of the checklists do not admit, at the pointer of the entry: `enum`, an item of a phase the step may not declare, evidence of another form than that of the kind of the item, or a verification entry of another kind; `missing`, an item of `exploration` or `analysis_and_planning` declared without `evidence`; `conflict`, `evidence` on a declared item whose phase the step does not check; `requires`, a target or a unit of `covers` that the task or the policy does not admit; `state`, an item that is not defined, a check of an item that is not open, a confirmation of an item that is not due, a refutation that R71 does not accept, or a verification entry of an item that the dispatch of `verify` does not list; `length`, declared items that would bring the items declared by agents for the issue above 1,024 (`ISSUE_ITEMS_MAX`), the items the engine derives not counted |
| `checks_incomplete` | `missing` | `result_rejected` | The checks of `checks` and the items of `items_due` of the dispatch of `verify` that the result does not report | None | A passing result of `verify` does not report every check and every item that its dispatch lists; a failing result is never refused for this |
| `check_unexpected` | `enum` | `result_rejected` | The checks of `checks` of the dispatch of `verify` | None | A result of `verify`, passing or failing, names a check that its dispatch does not list; checked before the result is read as a pass or a failure, so that the failing checks of an attempt are always checks of the dispatch |
| `question_below_threshold` | `range` | `result_rejected` | None | The `redo_turns` the question gives, an integer | A question of the categories `decision` and `methodology_choice` declares fewer `redo_turns` than `limits.question_min_redo_turns` |
| `question_limit` | `range` | `result_rejected` | None | The count of questions of the categories `decision` and `methodology_choice` recorded for the issue, an integer | A further question of those categories is raised once `limits.questions_per_issue` of them are recorded for the issue |
| `context_not_fresh` | `conflict` | `result_rejected` | None | None | The context a result names, at `/context`, is not the dispatch it answers |
| `result_kind_mismatch` | `enum` | `result_rejected` | The result kinds and outcomes the step of the dispatch accepts | None | A result of a kind or an outcome that the step of its dispatch does not accept |
| `result_schema` | The reasons of the schema interpreter: `missing`, `unknown_field`, `type`, `enum`, `length`, `range`, `syntax`, `requires`; and of the contract types: `duplicate`, `conflict` | `result_rejected` | As the schema interpreter gives them | None | A result that does not validate against the schema of its step, for example a list of marks out of order (`syntax`) or with an item twice (`duplicate`), or a member that another choice of the entry requires (`conflict`) |
| `checkout_mismatch` | `conflict` | `result_rejected` | The branch and worktree names of the checkout | None | The result of `claim` names a branch or a worktree other than those the engine derived for the checkout |
| `checklist_incomplete` | `missing` | `result_rejected` | The coverage units of the task that no `covers` of a `test` item names, then the cited requirements without acceptance criteria that no `requirement` item of `development` targets, each list in code point order | None | The checklist after the result of `checklist` does not cover the task |
| `objection_unruled` | `missing` | `result_rejected` | None; the objections without a ruling in `pointers` | None | The result of `counter_review` leaves an objection without a ruling and raises no question |
| `vote_missing` | `missing` | `result_rejected` | The coverage units without a vote | None | The result of a lens of `review` does not give one vote per coverage unit |
| `question_invalid` | `missing` | `result_rejected` | The missing members of the question | None | A question without its context, its options with their cost or its recommendation |
| `verdict_commit_stale` | Defined by SPEC-0003 (R17) | `result_rejected` | As SPEC-0003 gives it | None | The evidence of a verdict was produced on a commit other than the head it judges |
| `verdict_tree_dirty` | Defined by SPEC-0003 (R17) | `result_rejected` | As SPEC-0003 gives it | None | The evidence of a verdict was produced on a working tree with changes that are not committed |
| `actor_not_authorised` | `requires` | `input_ignored` | None | None | An approval, an answer, a review or a request of a person who is not a recorded approver |
| `option_unknown` | `enum` | `input_ignored` | `retry`, `stop` for `repeated_failure`; `proceed`, `rebuild` at `build` or a later state and, while the issue has no pull request, `wait` for `lane_overlap` | None | An answer that is not one of the fixed options of its question |
| `subject_invalid` | `requires` | `input_ignored` | None | None | The approval of a gate whose subject is not valid; the first error of the subject in `message` |
| `question_unanswered` | `requires` | `input_ignored` | None | None | The approval of a council report with a question not answered |
| `checks_not_green` | `requires` | `input_ignored` | None | None | The approval of a merge gate while the required checks are not all `success` at the recorded head |
| `plan_changed` | `requires` | `input_ignored` | None | None | The approval of a roadmap change that no longer applies to the current plan |
| `proposal_hash_mismatch` | `conflict` | `input_ignored` | The SHA-256 of the proposal of the gate | None | The content an approval carries does not match the proposal of its gate |
| `configuration_unchanged` | `requires` | `input_ignored` | None | None | The approval of a configuration gate whose proposal no longer differs from the recorded configuration |
| `transition_refused` | Defined by SPEC-0001 (R13) | `input_ignored` | As SPEC-0001 gives it | None | A status change that a person asks for and that the artifact type does not allow |
| `head_stale` | `stale` | `input_ignored` | The recorded head | None | A check run or a review names a head that the pull request had before; the conclusions of a check run are kept at that head |
| `no_effect` | `state` | `input_ignored` | None | None | An observation that changes nothing |

The state machine (`wayloop-core`, SPEC-0002 section Errors) also defines codes that no event
carries, for its guards and for the configuration that `wayloop init` and a run give: a refusal
is the refused outcome of the command it refuses, and nothing is recorded; a readiness code tells
why an issue is not ready to be claimed. Each keeps one meaning:

| Code | Reason | Severity | `expected` | `found` | Meaning |
| --- | --- | --- | --- | --- | --- |
| `dispatch_stale` | `stale` | refusal | The open dispatch, when one exists | None | A result names a dispatch that is not the open dispatch of its issue |
| `step_mismatch` | `state` | refusal | The current state | None | A command for a step other than the current state of the issue |
| `session_not_open` | `state` | refusal | None | None | A claim in a session that is not open |
| `transition_not_allowed` | `state` | refusal, readiness | The states from which the transition is allowed | None | An input that no transition of the current state takes, or a claim of an issue that is `done` or `superseded` |
| `issue_on_hold` | `state` | readiness, refusal | None | None | The issue has a hold: it is not ready, and no new dispatch starts |
| `checkout_held` | `conflict` (SPEC-0003 R10) | readiness | None | `{holder, lease_ends_at}`: the holder of the checkout, an actor identifier, and the end of the lease of its session, a `Timestamp` | The issue is checked out by a session |
| `checkout_not_held` | `state` (SPEC-0003 R48) | refusal | None | The holder of the checkout of the issue, or of the session named, an actor identifier; absent when the issue has no checkout | The sender does not hold the checkout or the session it acts on |
| `lane_busy` | `conflict` | readiness | None | The issue that occupies the lane, an issue number | Another issue occupies the lane of the issue, or the lane the issue waits for |
| `not_in_lane` | `missing` | readiness | None | None | The issue is in no lane, or its area is not an area of the recorded policy |
| `awaiting_external` | `state` | readiness | None | None | The issue waits for a person or the tracker, not for an agent |
| `task_not_approved` | `state` | readiness | The accepted statuses | None | The task is not `approved` or `implementing` |
| `plan_not_approved` | `state` | readiness | The accepted statuses | None | The epic or the milestone of the task is not `approved` or `implementing` |
| `specification_not_approved` | `state` | readiness | The accepted statuses | None | A specification the task cites is not `approved`, `implementing` or `done` |
| `dependency_not_done` | `state` | readiness | `done` | None | A task the issue depends on is not `done` |
| `dispatch_open` | `state` | refusal | None | The open dispatch, a `DispatchRef` | A dispatch is requested while one is open |
| `verifier_not_independent` | `conflict` | refusal | None; the step the verifier ran in `pointers` | None | The agent named to check work is an agent that did that work |
| `lens_not_expected` | `state` | refusal | The lens expected next | None | A dispatch of `review` for a lens other than the one expected next |
| `head_not_observed` | `state` | refusal | `verified_head`, whose changed paths are not yet recorded | None | A dispatch of `review` before the changed paths at the verified head are recorded |
| `handover_budget` | `length` (SPEC-0003 R12) | refusal | None; the budget in `message` | The measured size, in size tokens, an integer | A hand-over larger than its budget |
| `handover_input` | Defined by SPEC-0001 (R22) | refusal | As SPEC-0001 gives it | None | A hand-over that is not valid (S2, S5), or none when the session that ends holds a checkout (S3) |
| `input_class` | `missing`, `unknown_field` | refusal | The field the class requires (`dispatch` or `external_id`); none for `unknown_field` | None | A result without `dispatch` or an observation without `external_id` (`missing`), or an input with a field its class forbids (`unknown_field`) |
| `revision_stale` | `stale` | refusal | The current revision | None | A command whose expected revision is stale |
| `budget_exhausted` | `range` | readiness, refusal | None | None | A budget scope of the issue, or of the brief for a project step, is exhausted |
| `area_paths_overlap` | `conflict` | refusal | None; the overlapping areas in `pointers` | None | Two areas of a policy have overlapping paths |
| `project_step_not_applicable` | `state` | refusal | None | None | A project step that does not apply to its subject |
| `no_active_sprint` | `state` | refusal | None | None | A `reconcile` step of a reconciliation that belongs to no milestone while no sprint is active; nothing is recorded |
| `approvers_empty` | `missing` | refusal | None | None | A configuration without an approver |
| `approver_duplicate` | `duplicate` | refusal | None; the repeated handle in `pointers` | None | A list of approvers that holds one handle twice |
| `budget_missing` | `missing` | refusal | The budget keys not given | None | A configuration without one of its token budgets |
| `limit_range` | `range` | refusal | None; the minimum in `message` | The value given, an integer | A limit or a budget below its minimum |
| `project_name_invalid` | `missing`, `syntax` | refusal | None; for `syntax`, the slug that the producer gives for the name in `fix`, left out when it is the fallback `work` | None | The project name is absent, or not a slug of one to five words |
| `policy_entry_duplicate` | `duplicate` | refusal | None; the first entry of the key in `pointers` | None | A list of the policy, a set, that holds one entry twice: two areas of one name, one path twice in an area, two skips of one tier, one step twice in a skip, two overrides of one kind, or one tier or category twice in an override, or one path, check, scope or type twice; reported at the later entry. `wayloop validate` reports it too, for the lists `types`, `scopes` and `areas` of the policy it reads, of the project or of its input ([validate](validate.md#the-policy-of-the-project)) |
| `policy_override_member_unexpected` | `conflict` | refusal | None; the `kind` of the entry in `pointers` | None | An entry of `waived_gates` or `kept_gates` that gives `tiers` for a kind other than `merge`, or `categories` for a kind other than `question`; reported at the member, and the entry gets no other error |
| `policy_skip_not_allowed` | `enum` | refusal | `counter_review` | None | A policy that skips a step other than `counter_review` |
| `policy_types_empty` | `missing` | refusal | None | None | A policy whose `types` hold no type of commits and branches; `wayloop validate` reports it too, for the policy it reads |
| `policy_waiver_not_allowed` | `enum` | refusal | While only the profile `supervised` is enabled (SPEC-0002 R65): `small` for a tier of `merge`, `merge` for another kind; for a profile, the profiles that are enabled | None | A policy that waives a gate class, or names a profile, that the enabled profiles do not allow |
| `policy_floor_not_waivable` | `enum`, `missing` | refusal | For an entry of `waived_gates` (`enum`): the waivable kinds, or categories of `question`, that are enabled, a list that may be empty; for `security_sensitive_paths` (`missing`): `wayloop.toml` | None | A policy that removes a protection of the floor |
| `policy_override_conflict` | `conflict` | refusal | None; the two entries in `pointers` | None | A gate class that `waived_gates` waives and `kept_gates` keeps |
| `policy_merge_gates_unordered` | `conflict` | refusal | None; the entries of `waived_gates` and `kept_gates` that name a tier of `merge`, in `pointers` | None | The merge of a tier is a person gate while the merge of a higher tier is waived |

The writer of the ledger (`wayloop-runtime`, SPEC-0003 section One writer and concurrency) uses
these codes. None is carried by an event and none carries `found`. The four codes with exit
code 3 are, with `input_unreadable`, the one table of the errors of the environment of the
envelope (`ENVIRONMENT` in `wayloop-schemas`): they have exit code 3 wherever they are
reported, the command stopped outside its decision, and nothing that was not flushed is
recorded.

| Code | Reason | Severity | Exit code | Meaning |
| --- | --- | --- | --- | --- |
| `ledger_missing` | `missing` | refusal | 3 | No ledger exists under `<git common dir>/wayloop/`; nothing is created (SPEC-0003 R63) |
| `ledger_locked` | `state` | refusal | 3 | Another writer held the lock of the ledger for longer than `lock_timeout_seconds` (R18) |
| `storage_failed` | `state` | refusal | 3 | The file system refused an operation of the storage of the ledger (lock, list, read, create, append, flush, truncate or rename), named in `message` with its file; a command sent again after the cause is removed is recorded once (R62; #50, decided by the maintainer on 2026-12-20); also an operation on a file of the structure that `wayloop init` writes, named in `message` with its path ([wayloop init](init.md)) |
| `clock_behind` | `range` | refusal | 3 | The time given to the writer is earlier than the last event by more than the lease of a session, 120 minutes before the first `limits_set` (R27) |
| `ledger_torn_tail` | `syntax` | warning | None | The last line of the ledger had no line feed: its bytes are kept in `quarantine/torn-<seq>-<sha256>.bin` and `torn_tail_discarded` records them (R20) |
| `projection_mismatch` | `conflict` | warning | None | The projection `state.yaml` differed from the projection of the state when an event was appended, as after an edit by hand or an interrupted write: it is written again from the ledger. A missing `state.yaml` is written again without the warning (R25) |
| `projection_not_current` | `state` | warning | None | The events of the write are recorded, but the storage refused to rewrite `state.yaml`, named in `message` with the operation: the command succeeds, since the ledger is the source of truth. The message says whether the file is the previous projection, or holds the new one not yet flushed when only the flush of its folder failed. The next append rebuilds the file, and reports `projection_mismatch` only when the stored file differs from the projection of the state (R25) |

When the loader of the ledger stops on a ledger that is broken or unsupported, every code it
reports has exit code 3: `ledger_line_malformed`, `ledger_hash_mismatch`,
`ledger_sequence_gap`, `ledger_chain_broken`, `ledger_genesis`, `ledger_time_order`,
`ledger_format_unknown`, `event_kind_unknown`, `event_version_unknown` and `event_schema`
(SPEC-0003 section Integrity, R22, R23). Each of these errors carries in `source` the line of
the ledger that stopped the loader, and a refusal whose errors all have a code with exit code 3
or a `source` of kind `ledger` exits with 3, so the exit code is read from the envelope alone,
on every channel. A code keeps one meaning: `event_schema` reported for an event given in the
input of a command has no such source and keeps exit code 1 (SPEC-0004 R23, R40 class 7). `wayloop init` on a ledger that exists and does not load is the
first command that reports them.

Two codes of the checklists are defined with these contracts but are not carried by an event:
`verify_checks_empty` refuses a policy whose `verify_checks` is absent or empty, with the reason
`missing`; `entry_checklist_incomplete` is reported, with the reason `missing`, for an issue that
is not ready because its entry checklist lacks `requirements`, `coverage_planned` or
`depends_on`, the missing members in `expected`. Neither carries `found`.

What each event records of an error:

- `result_rejected` lists the first 20 errors of a refused result, each with its `code`,
  `pointer` (into the output of the executor) and `reason`, and its `pointers`, `expected` and
  `found` when the error gives them. Each entry is built from one error of the error report, so
  every member keeps the meaning it has there: `pointers` the other values involved in the same
  output, at most 64, such as each objection without a ruling of `objection_unruled`, `expected`
  the values accepted at `pointer`, `found` the value the condition found, in the shape the row
  of its code gives. A member the error does not give is left out. `errors_omitted` counts the
  errors not listed.
- `input_ignored` records the `code`, the `pointer` into the observation when the reason is one
  of its members, and `expected` when the code gives the values accepted there, as the column
  `expected` above states. It records no `found`.

The result of the step `pull_request` requires its head, `head_sha`, in its contract
`schemas/results/pull_request/`: a result without it does not validate against the schema of its
step.

## Codes of the channel

Every command is checked in one order, each class of checks stopping the command so that no
later class runs (SPEC-0004 R40): the version of the command requested by the context, the
layers of the configuration, a command that only a person may run, read-only mode, the reading
of the input and its bounds, then the input schema and the rules of the command. A refused
version is the one exception: its report also lists the errors of reading the input text with
the code `command_input`, such as `syntax` for text that is not JSON. A command refused before
its input is read has the input hash of no bytes.

| Code | Reason | Severity | Pointer | Meaning |
| --- | --- | --- | --- | --- |
| `person_only` | `state` | error | `""` | A command that only a person at an interactive terminal may run was sent through another channel; the command line is a person's terminal when its standard input is a terminal; exit code 1 |
| `read_only` | `state` | error | `""` | Read-only mode is in force, set by the context of the channel, else by `channel.read_only` of the configuration, and the command changes files, the tracker or the ledger; a command that changes nothing runs as usual; exit code 1 |

## Codes of the configuration

`wayloop config show` resolves the configuration from its layers: the flags, the environment,
the user file, the project file `wayloop.toml` and the defaults (SPEC-0004 R33 to R36). The
errors of a layer point into the layers, as `/project/document/limit` or
`/environment/WAYLOOP_LIMITS_ATTEMPTS`; an error of the project file carries `source` `{file:
"wayloop.toml", line}`, and an error of the user file or of the environment carries no `source`.
No value of a variable or of a flag appears in any field of an error, `found` included: an error
at `/environment/<name>` or `/flags/<i>/value` keeps its pointer and `expected`, has a fixed
message and no `found` (#56, decided by the maintainer on 2026-12-20). The name of every
variable of the environment layer starts with `WAYLOOP_` (the named format `wayloop-variable`):
another name is refused as the input of `config show`, with `command_input` and the reason
`syntax`. A limit or a budget below its minimum is `limit_range`, as above. An absolute minimum
is checked on every layer that gives a value, even one a higher layer replaces, so that one
reviewed file gives the same result on every machine; the minimum of a budget of the ledger that
depends on another budget is checked on the value in force.

A command that refuses a value in force later points to the same place: `wayloop validate`
refuses a list of the project policy with `policy_entry_duplicate` or `policy_types_empty` at
`/project/document/policy/...`, with `source`, or at the variable or the flag that gives the
list, without `pointers` (SPEC-0001 R21). `wayloop init` writes the errors of the configuration
it records from the root of a document of the configuration, such as `/policy/types`: the key,
not a member of its input.

| Code | Reason | Severity | Pointer | Meaning |
| --- | --- | --- | --- | --- |
| `config_schema` | `syntax`, `duplicate`, `missing`, `unknown_field`, `type`, `enum`, `length`, `range` | error | The refused value | A layer breaks its schema: a file that did not parse (`syntax`, at the entry, with its line and what the parser found, quoted) or is beyond a bound of size (`length`, without a line); a key `<name>_env` whose variable starts with `WAYLOOP_` (`syntax`); an environment or flags layer beyond 8 MiB counted bytes (`length`, at `/environment` or `/flags`); an unknown section, key or flag key (`unknown_field`, the closest name in `fix`); a value of another type, a TOML date or time and a value without a JSON form included, or a text that does not read as the type of its key (`type`); an output budget below 256 size tokens (`range`); a key given twice in the flags (`duplicate`, at the key of the second) |
| `config_not_personal` | `conflict` | error | The key | The user file sets a key of the project, at the root or in a section; no `fix` |
| `config_variable_unknown` | `unknown_field` | warning | `/environment/<name>` | A variable that starts with `WAYLOOP_` names no key; `fix` is the closest name, and the value is never quoted |
| `user_config_absent` | `missing` | warning | `/user` | The channel found no place for the user file and passed the user layer as absent; the message names the missing variables |
| `user_config_ignored` | The reason of the first error of the user file | warning | `/user` | `version`, `steps` or `validate` ran without the user file, which was refused; `found` is the number of errors the file gives, those beyond the list of a report included; no value is quoted. `config show` returns those errors |
| `input_unreadable` | `state` | error | `/project`, `/user` or `/environment` | A configuration file was found and not opened: a symbolic link in place of `wayloop.toml`, something other than a regular file, or a file the platform refused, the path on standard error only; or a variable of the configuration is not Unicode text, named in the message, its value never shown; exit code 3 |
