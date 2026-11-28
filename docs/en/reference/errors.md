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
