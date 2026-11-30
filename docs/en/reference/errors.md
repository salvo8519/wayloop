# Error codes of the ledger events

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
| `checklist_item_invalid` | `enum`, `missing`, `requires`, `state` | `result_rejected` | For `enum`, the phases the step may declare (empty for a lens of `review`); none for the other reasons | None | An item of the checklist part of a result that the rules of the checklists do not admit, at the pointer of the item: `enum`, an item of a phase the step may not declare; `missing`, an item of `exploration` or `analysis_and_planning` declared without its check; `requires`, a target that the task or the policy does not admit; `state`, an answer to an item that is not due, or a refutation that is not accepted |
| `checks_incomplete` | `missing` | `result_rejected` | The checks of `verify_checks` and the items that `verify` confirms that the result does not report | None | A passing result of `verify` does not report every check that `verify` runs and every item it confirms |
| `question_below_threshold` | `range` | `result_rejected` | None | The `redo_turns` the question gives, an integer | A question of the categories `decision` and `methodology_choice` declares fewer `redo_turns` than `limits.question_min_redo_turns` |
| `question_limit` | `range` | `result_rejected` | None | The count of questions of the categories `decision` and `methodology_choice` recorded for the issue, an integer | A further question of those categories is raised once `limits.questions_per_issue` of them are recorded for the issue |
| `context_not_fresh` | `conflict` | `result_rejected` | None | None | The context a result names is not the dispatch it answers |
| `result_kind_mismatch` | `enum` | `result_rejected` | The result kinds and outcomes the step of the dispatch accepts | None | A result of a kind or an outcome that the step of its dispatch does not accept |
| `result_schema` | The reasons of the schema interpreter: `missing`, `unknown_field`, `type`, `enum`, `length`, `range`, `syntax`, `requires` | `result_rejected` | As the schema interpreter gives them | None | A result that does not validate against the schema of its step |
| `checkout_mismatch` | `conflict` | `result_rejected` | The branch and worktree names of the checkout | None | The result of `claim` names a branch or a worktree other than those the engine derived for the checkout |
| `checklist_incomplete` | `missing` | `result_rejected` | The requirements the checklist does not name | None | The result of `checklist` does not name every requirement the task cites |
| `objection_unruled` | `missing` | `result_rejected` | The objections without a ruling | None | The result of `counter_review` leaves an objection without a ruling |
| `vote_missing` | `missing` | `result_rejected` | The coverage units without a vote | None | The result of a lens of `review` does not give one vote per coverage unit |
| `question_invalid` | `missing` | `result_rejected` | The missing members of the question | None | A question without its context, its options with their cost or its recommendation |
| `verdict_commit_stale` | Defined by SPEC-0003 (R17) | `result_rejected` | As SPEC-0003 gives it | None | The evidence of a verdict was produced on a commit other than the head it judges |
| `verdict_tree_dirty` | Defined by SPEC-0003 (R17) | `result_rejected` | As SPEC-0003 gives it | None | The evidence of a verdict was produced on a working tree with changes that are not committed |
| `actor_not_authorised` | `requires` | `input_ignored` | None | None | An approval, an answer, a review or a request of a person who is not a recorded approver |
| `option_unknown` | `enum` | `input_ignored` | `retry`, `stop` for `repeated_failure`; `proceed`, `rebuild` and, while the issue has no pull request, `wait` for `lane_overlap` | None | An answer that is not one of the fixed options of its question |
| `subject_invalid` | `requires` | `input_ignored` | None | None | The approval of a gate whose subject is not valid; the first error of the subject in `message` |
| `question_unanswered` | `requires` | `input_ignored` | None | None | The approval of a council report with a question not answered |
| `checks_not_green` | `requires` | `input_ignored` | None | None | The approval of a merge gate while the required checks are not all `success` at the recorded head |
| `plan_changed` | `requires` | `input_ignored` | None | None | The approval of a roadmap change that no longer applies to the current plan |
| `proposal_hash_mismatch` | `conflict` | `input_ignored` | The SHA-256 of the proposal of the gate | None | The content an approval carries does not match the proposal of its gate |
| `configuration_unchanged` | `requires` | `input_ignored` | None | None | The approval of a configuration gate whose proposal no longer differs from the recorded configuration |
| `transition_refused` | Defined by SPEC-0001 (R13) | `input_ignored` | As SPEC-0001 gives it | None | A status change that a person asks for and that the artifact type does not allow |
| `head_stale` | `stale` | `input_ignored` | The recorded head | None | A check run or a review names a head that the pull request had before; the conclusions of a check run are kept at that head |
| `no_effect` | `state` | `input_ignored` | None | None | An observation that changes nothing |

Two codes of the checklists are defined with these contracts but are not carried by an event:
`verify_checks_empty` refuses a policy whose `verify_checks` is absent or empty, with the reason
`missing`; `entry_checklist_incomplete` is reported, with the reason `missing`, for an issue that
is not ready because its entry checklist lacks `requirements`, `coverage_planned` or
`depends_on`, the missing members in `expected`. Neither carries `found`.

What each event records of an error:

- `result_rejected` lists the first 20 errors of a refused result, each with its `code`,
  `pointer` (into the output of the executor) and `reason`, and its `expected` and `found` when
  the error gives them. Each entry is built from one error of the error report, so every member
  keeps the meaning it has there: `expected` the values accepted at `pointer`, `found` the value
  the condition found, in the shape the row of its code gives. A member the error does not give
  is left out. `errors_omitted` counts the errors not listed.
- `input_ignored` records the `code`, the `pointer` into the observation when the reason is one
  of its members, and `expected` when the code gives the values accepted there, as the column
  `expected` above states. It records no `found`.

The result of the step `pull_request` requires its head, `head_sha`, in its contract
`schemas/results/pull_request/`: a result without it does not validate against the schema of its
step.
