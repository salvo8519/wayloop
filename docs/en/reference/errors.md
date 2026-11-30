# Error codes of the ledger events

Some codes of the error report of
[ADR 0009](../project/adr/0009-contract-guidelines.md) (C3) are carried by an event of the
ledger rather than by the envelope of a command: a result or an observation that the engine does
not refuse is recorded, with its code, by `result_rejected` or `input_ignored`. The codes below
are defined with the contracts of the events (`wayloop-schemas`), each with one meaning and, when
it has one, the one shape of its member `found`. The codes of `wayloop validate` are on its own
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
