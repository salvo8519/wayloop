# SPEC-0023: Rollback of the work of an agent

| | |
| --- | --- |
| Status | Draft |
| Milestone | M1 · Engine core |
| Owner | @salvo8519 |
| Related | #370, #369, #347, #376, #389, #395; ADR 0002, 0003, 0006, 0008, 0009, 0012, 0029, 0030, 0032; SPEC-0001, SPEC-0002, SPEC-0003, SPEC-0004, SPEC-0005, SPEC-0006, SPEC-0007, SPEC-0021 |
| Commit scope | state |

## Problem
ADR 0032 lets a project waive person gates under an autonomy profile. Where no person reads a
change before it lands, the safety of the loop rests on verification and on rollback: a person,
and the engine on a deterministic trigger, must be able to undo the work of an agent (ADR 0032
D7). Today nothing in the engine can do that. A merged pull request can only be reverted by hand,
outside the ledger, and the work that depends on it continues as if the change were still on the
default branch. ADR 0032 enables the profiles `critical` and `delegated` only once rollback is
delivered, so this specification is on the critical path of the milestone that ships them.
Maintainers need one mechanism that undoes a merge, says exactly what it did not undo, stops the
work built on it, and leaves the ledger as the true record of both the change and its reversal.

## Scope
**In scope (version 1):**
- The rollback of the merge of a pull request into the default branch, and only that target
  (#370, decided by the maintainer on 2026-11-28).
- Who triggers a rollback: a recorded approver through the tracker, or the engine on a confirmed
  failure of a required check of the default branch that it attributes to one merge of a planned
  issue.
- How the pure core decides a rollback, and the rollback cycle: the step `revert`, the revert
  pull request, its checks, its merge gate and its merge.
- The events, inputs, state, holds, questions, actions and error codes of rollback, and the
  amendments it needs in SPEC-0002 and SPEC-0003.
- The effect of a rollback on dependent work: issues in progress, issues not yet claimed, issues
  already done, and the next replanning of the reverted task.
- The limits of rollback: what is kept and reported, never undone; the growth of its state.
- Idempotence and the bounds of the rollback cycle.

**Out of scope:**
- The rollback of an artifact status, of a plan change approved or waived through a gate of kind
  `roadmap` or `roadmap_change`, and of a configuration change. They are a later version of this
  specification, designed on the real case of stopping issues already started. In version 1 the
  safety for statuses is `superseded` (SPEC-0002 P11, I34) plus `stop_requested` (SPEC-0002 I33,
  P9) (S6; #370, decided by the maintainer on 2026-11-28).
- A configuration is rolled back by correcting the project file and starting a run (SPEC-0002
  R45), never by a rollback (#370, decided by the maintainer on 2026-11-28).
- Pushes to the default branch that are not the merge of a pull request (`default_branch_pushed`,
  SPEC-0002 P13). They are not a target, and the engine trigger never reverts them; R30 reports a
  failure of a required check at such a push (N1; #370, decided by the maintainer on 2026-11-28;
  wording, second counter-review, finding 14).
- Work that is not merged. An open pull request, a failed attempt or an issue in progress is
  stopped or discarded by the issue cycle (SPEC-0002 I33, I34; SPEC-0006 R8), not rolled back.
- Withdrawing a published release, deleting a tag, yanking a package, undoing a deployment,
  deleting tracker comments or notifications. These are external side effects; this
  specification only reports that they are kept.
- Editing or truncating the ledger. The ledger is append-only (ADR 0003, SPEC-0003 R1); the
  recovery of a broken ledger is SPEC-0003 R34 and is not a rollback.
- Resolving a revert that conflicts with later changes. An agent that resolves conflicts writes
  new code, which is new work through the issue cycle.
- The tracker form of a rollback request and the tracker calls (SPEC-0005, SPEC-0007), and the
  runtime mechanics of the step `revert`, of a re-run of checks and of closing a pull request
  (SPEC-0006), beyond the obligations stated here.
- Adaptive autonomy, or any change of the profile caused by a rollback (ADR 0032 option (d)).

## User stories
- As a maintainer, I want to undo a merged change with one request on the tracker, so that I can
  let the loop run without reading every pull request first.
- As a maintainer, I want the engine to revert on its own a merge that broke a required check of
  the default branch, confirmed by a second run, so that a regression does not stay on the default
  branch while I am away, and a flaky check does not revert good work.
- As a maintainer, I want every rollback to say what it did not undo, so that I know what is left
  to handle by hand.
- As an auditor, I want the change and its reversal both in the ledger, with who asked for the
  reversal and why, so that the history stays true.
- As an agent, I want work that depends on a reverted change to stop with a stated reason, so
  that I never build on code that is no longer on the default branch.

## Reading this specification
Requirements R1 to R8 cover targets, triggers and the rollback index; R9 to R23 the rollback
cycle; R24 to R26 dependent work; R27 to R30 the engine trigger; R31 to R36 limits, state, steps
and audit; R37 the enabling of the profiles; R38 the wait for the checks of the default branch
before a merge, and R39 its deadline; R40 the deadline of the wait for the checks of a revert pull
request. Rows K1 to K24 of section Rollback cycle are the
transitions; a requirement and a row that state the same rule cite each other. Every decision
taken on this specification is recorded at its place with its date and origin; the questions
answered are kept in section Decisions; the questions still open are in section Open questions.
A rollback held by a person is "stopped", never "paused": "paused" names only the pause of the
whole loop (SPEC-0002 R77) (#370, decided by the maintainer on 2026-11-29).
Markers S, N and B name the points of the first counter-review; "second counter-review, finding
<n>" names the points of the second; "second critic pass, <id>" names the points of the critic's
second pass on this draft (#374). D1 to D5 written alone name the decisions of section
Decisions; a decision of ADR 0032 is always written with its record, as ADR 0032 D3.

## Requirements (EARS)

### Targets and triggers
- **R1**: THE ENGINE SHALL accept as the target of a rollback only the kind `merge`, named by a
  pull request number and resolved to the `pull_request_merged` of that pull request into the
  default branch; `kind` is a string of the input that the core validates against the target
  kinds of this version, so that a later version adds a kind without a new version of the input
  contract (second counter-review, finding 13); IF a request names another kind, THEN THE ENGINE
  SHALL record `input_ignored`
  with the code `rollback_target_invalid` and `merge` in `expected`; IF it names a pull request
  that no `pull_request_merged` into the default branch records, including a pull request recorded
  as opened or closed and never merged, THEN THE ENGINE SHALL record `input_ignored` with the code
  `rollback_target_unknown`; in both cases it changes nothing else (S2; #370, decided by the
  maintainer on 2026-11-28).
- **R2**: THE ENGINE SHALL start a rollback only from a `rollback_requested` observation whose
  actor is a recorded approver (SPEC-0002 R44), or from the engine trigger of R29; IF the actor of
  a `rollback_requested` is not a recorded approver, THEN THE ENGINE SHALL record `input_ignored`
  with the code `actor_not_authorised`. No command, result or agent output starts a rollback.
- **R3**: WHEN a rollback is started, THE ENGINE SHALL decide it with `decide` of SPEC-0002 R1 as
  one input, record `rollback_decided` as the first event of the rollback in that input, with the
  target, the trigger, the actor or the attributed check, the dependents of R24 and the kept
  effects of R31, and record every other event of the rollback in that input after it, each with
  the cause of that input (SPEC-0002 R3) (#370, decided by the maintainer on 2026-11-28). An
  event of the same input that is not an event of the rollback, as the
  `default_branch_checks_completed` of K2, may precede it (S1).
- **R4**: THE ENGINE SHALL never rewrite, reorder or remove a recorded event to roll back a change:
  the target event, and every event that followed it, stay in the ledger unchanged, and the
  rollback is only appended.
- **R5**: THE ENGINE SHALL identify a rollback by the hash of its `rollback_decided` event, of the
  type `RollbackRef`, and every later event of that rollback SHALL cite it.
- **R6**: IF a rollback of the same target that is not `abandoned` exists, THEN THE ENGINE SHALL
  record `input_ignored` with the code `rollback_exists` and the existing `RollbackRef` in `found`
  for a person request; the engine trigger never starts a second rollback of a target (R29).
- **R7**: IF the target of a rollback is the merge of a pull request that a rollback recorded as
  its revert pull request (section State, `revert_pull_requests`), THEN THE ENGINE SHALL record
  `input_ignored` with the code `rollback_of_rollback` and that rollback in `found`; re-applying a
  reverted change is new work through the issue cycle. A revert pull request that a person opened
  by hand is not a revert pull request of a rollback: it follows SPEC-0002 P13 when merged, and its
  merge may be the target of a rollback (#370, decided by the maintainer on 2026-11-28).
- **R8**: THE ENGINE SHALL keep in the rollback index of section State every merge into the
  default branch recorded by a `pull_request_merged`, revert merges included, for the life of the
  project, so that a person may request the rollback of any recorded merge; no limit or
  configuration removes an entry. The index grows linearly with the merges, a known limit stated
  in section Limits (S10; D1, #370, decided by the maintainer on 2026-11-28).

### The rollback cycle
- **R9**: WHEN a rollback is decided, THE ENGINE SHALL put it in the state `reverting`, record in
  `rollback_decided` the pull request number, the merge commit, and the issue and task the merge
  closed when it closed a planned issue, and propose the action `revert` for it (K1, K2) (Q1,
  decided by the maintainer on 2026-11-28).
- **R10**: WHEN a `project_step_requested` for the step `revert` of a rollback is decided, THE
  ENGINE SHALL refuse it with `project_step_not_applicable` unless the rollback is in `reverting`,
  with `rollback_on_hold` while it is held and with `dispatch_open` while a dispatch of that
  rollback is open; otherwise it SHALL record `step_started` with the step `revert`, the rollback
  as subject and the branch `revert-<number>-wayloop-<n>`, where `<number>` is the pull request of
  the target and `<n>` is the ordinal of the dispatch for that target: one more than the last
  ordinal used by any dispatch of any rollback of that target, starting at 1, so that no ordinal
  and no branch is ever used twice for a target, a retry of the executor and a new rollback
  included; it SHALL count no turn and charge no budget, since the step runs no model (K3) (B4,
  decided by the maintainer on 2026-11-28).
- **R11**: THE RUNTIME SHALL run the step `revert` by creating the branch named in `step_started`
  from the head of the default branch; reverting the merge commit with `git revert -m 1` when it
  has two parents, and with `git revert` when it has one; committing the result as one new commit
  whose header is `revert: undo pull request <number>` and whose body holds
  `This reverts commit <merge commit>.` and, when the reverted pull request closed an issue,
  `Refs #<issue>`; pushing it without force; and opening a pull request with that header as its
  title and that body. It SHALL return the result `revert_result` with one outcome:
  `prepared` (pull request number, head, base and `target_paths`, the paths that the merge commit
  changed relative to its first parent); `conflict` (the conflicting paths; nothing pushed);
  `empty` (the revert changes nothing, because later changes already undid the target; nothing
  pushed); or `unsupported` (the tracker reports the pull request merged by rebase with more than
  one commit; nothing pushed). It never returns a resolved conflict (S7, S8, decided by the
  maintainer on 2026-11-28). Since the engine merges with squash, one commit per pull request
  (section Dependencies, SPEC-0006), `unsupported` arises only for a merge that a person made
  outside the loop (SPEC-0002 I24, P13) (D3, #370, decided by the maintainer on 2026-11-28).
- **R12**: WHEN a `revert_result` closes the dispatch of a rollback, THE ENGINE SHALL record
  `step_completed` with its outcome and: for `prepared`, record the revert pull request and its
  head, add it to `open_pull_requests` and `revert_pull_requests`, move the rollback to
  `awaiting_checks` and apply R14 at once (K4); for `conflict`, hold the rollback with
  `revert_conflict` and a question of R18 (K5); for `empty`, complete the rollback under R20
  without a merge (K6); for `unsupported`, abandon it under R21 with the reason
  `revert_unsupported` (K7).
- **R13**: WHEN the changed paths of the current revert branch at the recorded revert head are
  observed (`branch_changes_observed`), THE ENGINE SHALL record them, and IF a path is not among
  the `target_paths` of the `revert_result`, THEN THE ENGINE SHALL hold a rollback in
  `awaiting_checks` or `merge` with the reason `revert_not_pure` under R18 and withdraw a pending
  merge gate with `gate_withdrawn` (`revert_not_pure`), as K10 and K11 do for their reasons (K9)
  (third counter-review, finding 7).
- **R14**: WHILE a rollback is in `awaiting_checks` without a hold, THE ENGINE SHALL move it to
  `merge`, with the effects of R16, in the same input as soon as `revert_mergeable` holds (section
  Named conditions), whichever input made it hold: the `revert_result` of K4, the
  `branch_changes_observed` of K9 or the `pull_request_checks_completed` of K10 (B1, decided by the
  maintainer on 2026-11-28).
- **R15**: WHEN a required check of the recorded policy is `failure` or `timed_out` at the
  recorded revert head of a rollback in `awaiting_checks` or `merge` without a hold, THE ENGINE
  SHALL hold the rollback with `revert_checks_failed` under R18 and withdraw a pending merge gate
  with `checks_failed` (K10); WHEN the revert pull request gets a head that is new by `new_head`
  of SPEC-0002, THE ENGINE SHALL hold it with `revert_head_changed` under R18 and withdraw a
  pending merge gate with `head_changed` (K11).
- **R16**: WHEN a rollback reaches `merge`, THE ENGINE SHALL compute the tier of the revert from
  the recorded policy and the changed paths at the revert head (SPEC-0002 R25), and open the merge
  gate, or record `gate_waived`, exactly as for a merge of that tier under the recorded autonomy
  profile, its overrides and its floor (ADR 0032 D1, D3), with the rollback as subject (Q2,
  decided by the maintainer on 2026-11-28).
- **R17**: THE ENGINE SHALL propose the action `merge` for a rollback only while it is in `merge`
  without a hold, its merge gate is approved or waived, `revert_mergeable` holds and R38 allows
  it.
- **R18**: WHEN a rollback gets a hold of a reason other than `executor_failure`,
  `stopped_by_person` and `stopped_by_policy` (K4, K5, K9, K10, K11, R19), THE ENGINE SHALL open
  a gate of kind `question`, category `rollback_blocked`, with the fixed options `retry` and
  `abandon`, and enter that hold with the question as its gate; WHERE the recorded profile waives
  that category, THE ENGINE SHALL instead record `gate_waived` with the resolution `stop` and enter
  the hold `stopped_by_policy`, whose `rollback_blocked` names that reason as its `cause`, as
  SPEC-0002 R62 does for a waived `repeated_failure`; the waiver is a critical waiver (ADR 0032 D4)
  and the adapters notify the approvers (Q10, decided by the maintainer on 2026-11-28; the hold
  `stopped_by_policy`, Q18, #370, decided by the maintainer on 2026-11-29). WHEN an approver
  answers `retry` and the revert attempts are below `limits.attempts`, THE ENGINE SHALL remove the hold of that question, withdraw a pending or approved merge gate of
  the rollback with `gate_withdrawn` (`rollback_retried`), add one revert attempt, drop the
  recorded revert pull request, which stays in `open_pull_requests` so that R22 closes it, and
  return the rollback to `reverting` (K15) (the withdrawal, third counter-review, finding 8); at
  the limit it SHALL record `input_ignored` with `rollback_attempts_exhausted` and `abandon` in
  `expected`, and change nothing (second counter-review, finding 5); WHEN an approver answers
  `abandon`, THE ENGINE SHALL abandon the rollback under R21 (K15).
  WHEN an approver sends `stop_requested` naming a rollback that is not `completed` or `abandoned`
  and has no hold `stopped_by_person`, THE ENGINE SHALL add that hold and record `rollback_blocked`
  with it: the rollback is stopped, as an issue is by SPEC-0002 I33; it SHALL close its open
  `revert` dispatch as SPEC-0002 R75 does for an issue, keep it in `cancelled_dispatches` of the
  rollback and propose the action `cancel` naming it under R75, so that a later result of that
  dispatch is refused with `dispatch_stale` (SPEC-0002 R21); its gates stay as they are, and no
  action of it other than `cancel` is proposed while it is held (R17, R22, R33) (K17) (the closed
  dispatch and `cancel`, #370, decided by the maintainer on 2026-11-29, in line with SPEC-0002
  R75 as amended by #376). A rollback has no session, so the entry of `cancelled_dispatches` is
  removed only by the acknowledgement of the runtime that R75 names, the `executor_call_recorded`
  caused by that dispatch: THE RUNTIME SHALL record for every `revert` dispatch an executor call
  record with zero tokens, since the step runs no model and charges no budget (R10); R75 applies
  as it is and no event kind is added (SPEC-0006; Q21, #370, decided by the maintainer on
  2026-11-29). A pull request that the closed dispatch opened before
  it stopped is observed on its revert branch and closed under R22 and K19.
  WHEN an approver sends `unblock_requested` naming a rollback, THE ENGINE SHALL remove the hold of
  the reason it names, or, when it names none, every hold of the rollback that a person may remove
  (section Holds of a rollback), with the effects that table states: for `stopped_by_person` none;
  for `executor_failure` the retries reset; for `stopped_by_policy` the effect of the answer
  `retry`, and IF the revert attempts are at `limits.attempts`, THEN THE ENGINE SHALL record
  `input_ignored` with `rollback_attempts_exhausted` and remove no hold (K16). WHEN an approver
  sends `rollback_abandon_requested` naming a rollback that is not `completed` or `abandoned`,
  held or not, THE ENGINE SHALL abandon it under R21 (K22). A stopped rollback is not abandoned
  (D2, #370, decided by the maintainer on 2026-11-28: `stop_requested` stops and
  `unblock_requested` resumes, on a rollback as on an issue; abandoning is the answer `abandon` or
  `rollback_abandon_requested`; the word "stops", #370, decided by the maintainer on 2026-11-29).
  IF an approver sends `unblock_requested` naming a rollback that has no hold a person may remove,
  or naming a reason the rollback does not hold, or naming a hold whose question is pending;
  `stop_requested` naming a rollback that is `completed` or `abandoned` or already holds
  `stopped_by_person`; or `rollback_abandon_requested` naming a rollback that is `completed` or
  `abandoned`, THEN THE ENGINE SHALL record `input_ignored` with `no_effect` and change nothing
  (K23). SPEC-0002 has no narrower code for the same cases on an issue: an observation that
  changes nothing is recorded with `no_effect` (SPEC-0002 section Input classes) (second
  counter-review, finding 1). IF one of these three inputs names a `RollbackRef` that no rollback
  has, THEN THE ENGINE SHALL record `input_ignored` with the code `rollback_unknown`, checked after
  `actor_not_authorised` (K24) (third counter-review, finding 9).
- **R19**: WHILE a rollback is held, THE ENGINE SHALL only record a `branch_changes_observed`, a
  `pull_request_checks_completed` or a `pull_request_synchronized` of its current revert branch,
  in `seen` (section State), add no hold, open no gate and move it nowhere (K18) (S4, decided by
  the maintainer on 2026-11-28). A held rollback has no open dispatch: every row that enters a
  hold in `reverting` closes it (K5, K8, K17), and a later result of a closed dispatch is refused
  with `dispatch_stale` (SPEC-0002 R21), so that no result moves a held rollback (#370, decided by
  the maintainer on 2026-11-29, with SPEC-0002 R75; it replaces the reading of third
  counter-review, finding 6, under which a result of an open dispatch was decided while held).
  WHEN the last hold of a rollback in
  `awaiting_checks` or `merge` is removed by an input other than a removal that returns the
  rollback to `reverting` (the answer `retry`, or `unblock_requested` of a hold whose question was
  waived or of `executor_failure`), THE ENGINE SHALL decide its recorded revert pull request from
  `seen` in the same input, in this order: a head of it other than the recorded revert head, new
  by `new_head` of SPEC-0002, the effects of K11; changed paths at the recorded head not pure, the
  effects of K9; a required check failed there, the effects of K10; `revert_mergeable` in
  `awaiting_checks`, `merge` (R14); otherwise no change (D2, #370, decided by the maintainer on
  2026-11-28; wording, third counter-review, findings 3 and 13). Every input that removes a hold
  of a rollback SHALL record `rollback_unblocked` as its last event, after the events of this
  resumption, with `removed` (the reasons removed), `held` (the reasons held at the end of the
  input, a hold that this resumption entered included) and `resumed_at`, the final
  `rollback_state`. As SPEC-0002 R31 does for `issue_unblocked`, the event is last and carries the
  final state; unlike it, it is recorded also while holds remain, so that every removal is
  replayed from an event of its own (R32) (third counter-review, finding 4).
- **R20**: WHEN a pull request of a revert branch of a rollback that is not `completed` or
  `abandoned` is merged into the default branch, THE ENGINE SHALL record `pull_request_merged`;
  then, WHEN `merge_bypassed` holds (section Named conditions, shared with SPEC-0002 R34),
  `gate_bypassed`, `gate_withdrawn` (`bypassed`) for a pending merge gate and
  `reconciliation_required` with `merged_without_approval`; then `gate_withdrawn`
  (`rollback_ended`) for a pending question; then `rollback_completed` with the outcome `merged`
  and the merge commit; then `reconciliation_required` with the code `rolled_back` for the task of
  the target, or for its pull request when it closed no planned issue; then `coverage_stale` for
  each unit that SPEC-0002 R51 makes stale; and move the rollback to `completed`, clearing its
  holds and closing its open dispatch, kept in `cancelled_dispatches` (SPEC-0002 R75) (K13). WHEN a rollback completes with the outcome `empty`,
  THE ENGINE SHALL record `rollback_completed` with the outcome `empty` and no merge commit, then
  `reconciliation_required` with `rolled_back` as above (K6) (S5, decided by the maintainer on
  2026-11-28). Rows K13 and K6 are selected before SPEC-0002 P13.
- **R21**: WHEN the recorded revert pull request of a rollback is closed without merge (K14), an
  approver answers `abandon` (K15), an approver rejects its merge gate (K12), an approver sends
  `rollback_abandon_requested` for it (K22), or the step `revert` returns `unsupported` (K7), THE
  ENGINE SHALL
  withdraw its pending gates (`pull_request_closed` for the merge gate of K14, `rollback_ended`
  otherwise), close its open dispatch, kept in `cancelled_dispatches` (SPEC-0002 R75), record
  `rollback_abandoned` with the reason
  (`pull_request_closed`, `abandoned_by_person`, `merge_rejected` or `revert_unsupported`), move
  it to `abandoned`, clear its holds, and remove the holds and readiness codes that R24 placed for that rollback from
  every issue that depends on no other rolled-back task it has not acknowledged, recording
  `issue_unblocked` for every issue whose last hold it removes (Q12, decided by the
  maintainer on 2026-11-28). A new request may start a new rollback of the same target; the engine
  trigger never does (R29).
- **R22**: THE ENGINE SHALL propose the action `close_pull_request` for every pull request in
  `open_pull_requests` of a rollback, except the recorded revert pull request of a rollback that is
  not `completed` or `abandoned`, until a `pull_request_closed` or `pull_request_merged` of it is
  recorded; the runtime closes it and decides nothing (S3, decided by the maintainer on
  2026-11-28). WHILE the rollback is held, R18 prevails: no `close_pull_request` of it is
  proposed, since a stopped rollback proposes no action other than `cancel`; the pull requests stay in
  `open_pull_requests` and are closed after the rollback resumes or ends (third counter-review,
  finding 11).
- **R23**: THE ENGINE SHALL select the rows K of an observation that carries a branch, a
  `pull_request_checks_completed` included by its member `branch` (section Dependencies,
  SPEC-0003), by the revert branches recorded in `step_started` of the rollbacks, compared by
  exact spelling, and of one that carries only a pull request number by `revert_pull_requests`,
  never by the pattern of the name (B4; the member `branch`, second counter-review, finding 3), so
  that a check run of a revert branch is selected also before its pull request number is
  recorded; WHILE the rollback is not `completed` or `abandoned`, an observation of one of its
  revert branches that no other row K selects SHALL be recorded as its own event with no other
  effect than the bookkeeping of K19: `open_pull_requests`, `revert_pull_requests`, and `seen` in
  `reverting`; WHEN the rollback is `completed` or `abandoned`, a
  merge of a pull request of its revert branches SHALL follow SPEC-0002 P13 and also record
  `reconciliation_required` with `merged_after_end`, a `pull_request_closed` of a pull request in
  `open_pull_requests` SHALL be recorded and remove it, and any other observation SHALL be recorded
  as `input_ignored` with `no_effect` (K20, K21) (B5, decided by the maintainer on 2026-11-28).

### Dependent work
- **R24**: WHEN a rollback of a merge that closed a planned task is decided, THE ENGINE SHALL keep
  the issue `done` and the task `done` (SPEC-0001: terminal statuses), add the task to
  `rolled_back_tasks`, and, for every issue whose task lists that task in `depends_on`: from
  `claim` to `merge`, hold it with `dependency_rolled_back`; at `merge`, first withdraw its pending
  or approved merge gate with `gate_withdrawn` (`dependency_rolled_back`), end a waiver of that
  gate, and move it to `pull_request`, so that no merge is proposed for it while it is held; in
  `open`, report the readiness code `dependency_rolled_back`; and list in `rollback_decided` the
  dependent tasks already `done`, which it does not roll back. Only direct entries of `depends_on`
  are read (Q4 and B6, decided by the maintainer on 2026-11-28). A dependent that the input
  leaves checked out with no open dispatch and no pull request releases its checkout and its lane
  under SPEC-0002 R88, as for any held issue: the events of R88 for each such dependent, in issue
  number order, follow every `issue_blocked` of the input and are the last events of the input
  (K1, K2); a dependent with an open dispatch is released by R88 in the input that closes it, and
  one with a pull request keeps its lane (#370, decided by the maintainer on 2026-11-29; second
  critic pass, B1).
- **R25**: THE ENGINE SHALL remove a hold `dependency_rolled_back` of an issue, and stop reporting
  the readiness code for it, only when an approver sends `unblock_requested` naming that reason
  for the issue, which also acknowledges every rolled-back task the issue depends on at that
  moment; when a `plan_observed` shows that its task no longer lists a rolled-back task that is
  not acknowledged in `depends_on`; or when the rollback is abandoned (R21). WHEN the hold is
  removed from an issue at `pull_request` while `required_checks_green` and `at_verified_head`
  hold, THE ENGINE SHALL apply the row I16 or I17 of SPEC-0002 that the recorded checks select,
  with its checklist events, or I54 when an item of the checklist other than the `command` items
  of the phase `review` is neither confirmed nor dropped, so that the issue reaches `merge` only
  under the checklist constraint of SPEC-0002 R70; otherwise the removal has no target (section
  Holds) (the rows I16 and I17 in place of "as R38 does", #370, decided by the maintainer on
  2026-11-29, in line with #376).
- **R26**: WHEN a rollback started by the engine completes, THE ENGINE SHALL pin the rolled-back
  task, and open as a person gate, with `person_gate` true in `gate_opened`, the next gate of kind
  `roadmap_change` whose proposal names that task (as an item, in `depends_on` of an item, or as the
  task an item replaces), in every profile, until a recorded approver resolves such a gate; the
  pin survives a withdrawal of the gate (S9, decided by the maintainer on 2026-11-28).

### The engine trigger
- **R27**: THE ENGINE SHALL keep in the state, for each required check of the recorded policy,
  the last two runs on the default branch, each `{commit, parent, conclusion}`, except that a run
  at a commit other than `default_branch_head` never replaces a kept run at `default_branch_head`:
  it replaces the other kept run (third counter-review, finding 1); and at most one suspected
  commit `{commit, run_attempt}`; a run with the conclusion `cancelled` changes no kept run
  (SPEC-0002 R38) and has only the effects of R29 and R38; the entries of a check that the policy
  no longer requires are dropped when the policy is recorded (S11, decided by the maintainer on
  2026-11-28). Each check is attributed on
  its own, in code point order of the check names.
- **R28**: WHEN a `default_branch_checks_completed` at a commit `c` reports a required check as
  `failure` or `timed_out`, and that check has no suspected commit `c`, THE ENGINE SHALL take the
  entry of that check at the first parent of `c`, the later of its two kept runs whose commit is
  the `parent` carried by the run; IF that entry is `success` and `c` is eligible (section Named
  conditions, `rollback_eligible`), THEN THE ENGINE SHALL record the suspected commit, replacing an earlier one of
  that check, and `reconciliation_required` with the code `regression_suspected` naming the pull request of `c`,
  the check and the run attempt, and THE RUNTIME SHALL request one re-run of that check at `c`
  for each such event (SPEC-0006, SPEC-0005) (B3, decided by the maintainer on 2026-11-28).
- **R29**: WHEN a `default_branch_checks_completed` at `c` reports `failure` or `timed_out` for a
  required check whose suspected commit is `c`, with a run attempt other than the suspected one,
  THE ENGINE SHALL clear the suspected commit and, WHEN `rollback_eligible` still holds for `c`,
  decide a rollback of the merge whose merge commit is `c`, in every profile, with the trigger
  `post_merge_check`, the check, the commit and both run attempts (K2), and otherwise record
  `reconciliation_required` with `regression_not_reverted` naming `c`, the check and, in `detail`,
  the condition of `rollback_eligible` that fails (R30) (second counter-review, finding 11); a
  `success` of that check at `c` clears the suspected commit and decides nothing. A confirmed
  failure is therefore two distinct runs at `c`, both `failure` or `timed_out`, with no `success`
  between (Q3 and B3, decided by the maintainer on 2026-11-28). WHEN a run of that check at `c`
  with a run attempt other than the suspected one concludes `cancelled`, THE ENGINE SHALL clear
  the suspected commit, decide no rollback and record `reconciliation_required` with
  `regression_unconfirmed` naming `c` and the check, so that a suspicion that blocks merges under
  R38 always ends (Q19, #370, decided by the maintainer on 2026-11-29); the approvers are notified
  (SPEC-0007) and may request the rollback. The engine never repeats an
  abandoned rollback, since `rollback_eligible` fails for a merge with any rollback ever decided;
  a stopped rollback (R18) is not abandoned and stays the one rollback of its target (D2, #370,
  decided by the maintainer on 2026-11-28).
- **R30**: IF a required check is `failure` or `timed_out` at `c`, R28 records no suspected
  commit and R29 does not apply, THEN THE ENGINE SHALL decide no rollback and record, by the entry
  of that check at the first parent of `c`: when it is `success`, `reconciliation_required` with
  `regression_not_reverted` naming `c`, the check and, in `detail`, the first condition of
  `rollback_eligible` that fails, a value of the closed enum `rollback_ineligibility` (section
  Named conditions: `not_a_merge`, `not_planned_issue`, `revert_pull_request`,
  `rollback_decided`) (second counter-review, finding 11); when it is `failure` or `timed_out`,
  nothing more; when there is none,
  `reconciliation_required` with `regression_unattributed` naming `c` and the check if the latest
  kept run of the check is `success` or no run is kept, and nothing more otherwise.

### Limits, state, steps and audit
- **R31**: THE ENGINE SHALL record in `rollback_decided` the kept effects of section Limits, and
  SHALL never propose, dispatch or record a step that deletes or rewrites branch history,
  force-pushes, deletes or edits a tag, a release, a package or a tracker comment, or edits the
  ledger.
- **R32**: THE ENGINE SHALL keep in the state the rollback index of section State, so that every
  rule of this specification decides from the state, and no scan of the ledger is needed.
- **R33**: THE ENGINE SHALL report in `next_steps` the actions of rollbacks right after the
  actions `merge` of issues (SPEC-0002 section Ready work and lanes, item 2) and before the
  actions of item 3, by `RollbackRef` in code point order, for each rollback its
  `close_pull_request` actions by pull request number, then its `revert` or `merge`; these actions
  need no free worker and occupy no lane (Q11 and N4, decided by the maintainer on 2026-11-28).
  The action `cancel` of a rollback (R18, R20, R21), proposed also after it ends, is listed in
  item 0 of that section, after the `cancel`
  actions of issues, by `RollbackRef` in code point order and then by the `seq` of its
  `step_started`. WHILE the loop is paused (SPEC-0002 R77), THE ENGINE SHALL propose no action of
  a rollback other than `cancel`, as R77 and R42 say, and report the stops that R42 reports; a
  rollback decided while the loop is paused, by a person or by R29, is recorded and waits, and
  results and observations of rollbacks are decided as usual (#370, decided by the maintainer on
  2026-11-29, in line with SPEC-0002 R77). For
  a held rollback it SHALL report the stop reason `rollback_blocked` while a question of it is
  pending, and otherwise its hold reasons in code point order; for a rollback in `awaiting_checks` without a hold,
  `awaiting_checks`; for one in `merge` with a pending gate, `approval_required`; each naming the
  rollback.
- **R34**: THE ENGINE SHALL record a rollback started by a person with that person as the actor of
  its events, and a rollback started by the engine with the engine as actor and the attributed
  check and commit in `rollback_decided`; it SHALL never record an engine-triggered rollback, or a
  waived gate of a rollback, as the act of a person.
- **R35**: THE ENGINE SHALL open no gate and record no `gate_waived` for the decision of a rollback
  itself; only the merge of the revert (R16) and the questions of R18 pass a gate, under the rules
  that apply to them.
- **R36**: WHILE a rollback is not `completed` or `abandoned`, THE ENGINE SHALL bound it: at most
  `limits.attempts` revert attempts, each with at most `limits.executor_retries` retries of the
  executor (SPEC-0002 I28, I29, applied to the step `revert`).
- **R37**: THE ENGINE SHALL refuse the profiles `critical` and `delegated`, and every entry of
  `waived_gates` other than the merge of tier `small`, with the code `policy_waiver_not_allowed`,
  through the constant `ENABLED_AUTONOMY_PROFILES` of `wayloop-core` (SPEC-0002 R52, R65), which
  lists only `supervised` until a reviewed change widens it, under the preconditions of SPEC-0002
  R65, in the release that satisfies this requirement; THE PROJECT SHALL release an engine whose
  constant lists `critical` or `delegated` only when every roadmap task that cites SPEC-0023 is
  `done`, and release readiness SHALL check it (Q15, decided by the maintainer on 2026-11-28; the
  constant and its code, second counter-review, finding 2; the roadmap condition, finding 16).
- **R38**: THE ENGINE SHALL propose the action `merge`, of an issue or of a rollback, only while
  `default_branch_settled` holds (section Named conditions), and WHILE it does not hold SHALL
  report, for each issue and rollback whose merge it withholds, the stop reason
  `default_branch_checks_pending` naming `default_branch_head`, or the suspected commit while a
  required check has one (Q17, #370, decided by the maintainer on 2026-11-29; the suspected
  commit, Q19, #370, decided by the maintainer on 2026-11-29). So
  that the condition always has an exit, THE ENGINE SHALL record `default_branch_checks_requested`
  naming `default_branch_head` and the required checks without a kept run at it, with its cause, in
  the input in which: the head changes, by a `pull_request_merged` into the default branch or a
  `default_branch_pushed` (`head_changed`); a `policy_set` makes required a check without a kept
  run at the head (`check_added`); or a run at the head concludes `cancelled` for such a check
  while no request with the cause `run_cancelled` is recorded for that check at that head
  (`run_cancelled`). THE RUNTIME SHALL, for each such event, have the tracker start a run of each
  named check at that commit unless a run of it at that commit is queued or in progress (SPEC-0006,
  SPEC-0005), as for the re-run of R28. The requests are bounded: for a check at a head, at most
  one with each of the causes `head_changed` and `run_cancelled`, and one with `check_added` for
  each `policy_set` that adds the check, and the one request with `timed_out` of each wait of R39. A requested
  run that is cancelled again gets no further request with the cause `run_cancelled`: the stop
  reason stays, the approvers are notified (SPEC-0007), and the deadline of R39 bounds the wait
  (third counter-review, finding 2; the deadline, #370, decided by the maintainer on 2026-11-29).
  WHILE `default_branch_head` is absent, that is before the first merge into the default branch or
  push to it is recorded, `default_branch_settled` holds: a project adopted or started without an
  observed head is never blocked by R38, and from the first observed head on the head is always
  known, so the condition is checked from the second merge of the loop onward (third
  counter-review, finding 2, the stable reading: requiring a run at an unknown head would block
  the first merge of every project with no exit). A merge that a person makes outside the loop is
  not prevented.
- **R39**: WHILE `default_branch_settled` does not hold, THE ENGINE SHALL keep the wait of the
  default branch, `default_branch_wait` (section State): its start `since`, the `recorded_at` of
  the event after which the condition stopped holding, and the deadlines passed, 0 at the start;
  each event that changes `default_branch_head`, and each `run_started` (SPEC-0002 R46), starts
  the wait anew: `since` becomes its `recorded_at` and the deadlines passed return to 0, so that
  each run, also one started after `default_branch_checks_overdue` ended the previous one, gets
  one request and one closure (#370, decided by the maintainer on 2026-11-29; second critic pass,
  B3); it SHALL clear the wait when the condition holds again. The deadlines of this wait are the
  deadline rule of the wait for the checks of a pull request, SPEC-0002 R38 as amended by #389,
  applied to the default branch with the same limit, `limits.checks_wait_minutes`, and the same
  form of wait, `{since, deadlines}`: one rule and one limit for every wait for checks (#370,
  decided by the maintainer on 2026-11-29; second critic pass, B2). WHEN `due_events(state, now)`
  (SPEC-0002 section Time) finds `now` at least `since` plus `limits.checks_wait_minutes` minutes
  and no deadline passed,
  THE ENGINE SHALL return `default_branch_checks_requested` with the cause `timed_out`: one naming
  `default_branch_head` and the required checks without a kept run at it, when there is one, then
  one for each suspected commit other than the head, by commit in code point order, naming it and
  the checks suspected at it; THE RUNTIME SHALL start a run of each named check at that commit,
  also when a run of it there is queued or in progress, since that run did not complete in time
  (SPEC-0006, SPEC-0005). WHEN `now` is at least `since` plus twice that limit and one deadline
  passed, THE ENGINE SHALL return `reconciliation_required` with the code
  `default_branch_checks_overdue`, naming the commits and the checks still awaited; the approvers
  are notified (SPEC-0007), and the runtime ends the run with its report (SPEC-0006, #395). Each
  deadline is returned once per wait, so that a wait records at most one request with
  `timed_out` and one `default_branch_checks_overdue`, and the requests of R38 stay bounded. A
  deadline is never a completed run: after the second, the stop reason
  `default_branch_checks_pending` stays, `default_branch_settled` changes only as section Named
  conditions says, and no merge is unblocked by default; a person re-runs the check on the
  tracker or merges by hand, which moves the head and starts a new wait, and a new run starts the
  wait anew (#370, decided by the maintainer on 2026-11-29: the loop runs to its end and no wait
  is unbounded; the default and the minimum of the limit, Q20).
- **R40**: WHILE a rollback is in `awaiting_checks` without a hold, THE ENGINE SHALL keep the wait
  for the checks of its recorded revert pull request at the recorded revert head, `checks_wait` of
  the rollback (section State), and SHALL apply to it the deadline rule of the wait for the checks
  of a pull request, SPEC-0002 R38 as amended by #389, with the rollback as subject, the recorded
  revert pull request and head in place of those of an issue, and the limit
  `limits.checks_wait_minutes`; this specification restates no part of that rule and only names
  the events that SPEC-0002 defines for it: at the first deadline, `pull_request_checks_requested`
  with the rollback as `subject`, the recorded revert pull request as `pull_request`, the recorded
  revert head as `head_sha`, the required checks still awaited as `checks` and the cause
  `timed_out`; at the second, `reconciliation_required` with the code
  `pull_request_checks_overdue`, which adds no hold: the stop reason `awaiting_checks` stays and
  the run ends with its report (SPEC-0002 R38 as amended by #389; SPEC-0006, #395). `since` is the
  `recorded_at` of the event after which the rollback entered that condition (K4, or the
  resumption of R19), and a `run_started` starts the wait anew, as for the wait of R39; the wait
  is cleared when the rollback leaves the condition: by R14, by a hold, or at its end (R20, R21).
  A deadline is never a completed check: the rollback moves only by K9, K10 or K11 (#370, decided
  by the maintainer on 2026-11-29: the wait for the checks of a pull request gets the deadline
  rule of R39, one rule and one limit; second critic pass, B2).

## Acceptance criteria
- **AC1** (R1): Given an approver request of kind `not_a_kind`, of kind `merge` naming a pull request that no `pull_request_merged` records, and of kind `merge` naming a pull request recorded as opened and then closed, when each is decided, then they record only `input_ignored` with `rollback_target_invalid` and `merge` in `expected`, `rollback_target_unknown` and `rollback_target_unknown`, and the state is otherwise unchanged (S2). Verification: TDD.
- **AC2** (R2, R34): Given a `rollback_requested` of a recorded merge from a handle that is not a recorded approver, and one from the account of the runtime recorded by `run_started`, when decided, then each records `input_ignored` with `actor_not_authorised` and no rollback exists; given the same request from an approver, then `rollback_decided` is recorded with the trigger `person` and that handle. Verification: TDD.
- **AC3** (R3, R4, R5): Given a ledger of N events with a recorded merge of issue 12, when an approver requests its rollback, then the first N events are byte-identical before and after, the new events follow with `seq` N onward, the first is `rollback_decided`, every new event carries the `external_id` of the request, and every later event of the rollback cites the hash of `rollback_decided`. Verification: TDD.
- **AC4** (R3, R4): Given random sequences of inputs that include rollback requests, check runs of the default branch, revert results and observations of revert branches, when the recorded events are replayed from the initial state, then the state is byte-identical to the state of the writer after each event, and no call of `decide` happens during the replay. Verification: property test.
- **AC5** (R6): Given a rollback of the merge of pull request 57 in `awaiting_checks`, when an approver requests the rollback of pull request 57 again, then `input_ignored` with `rollback_exists` and the first `RollbackRef` in `found` is recorded; given that rollback `completed`, then the same; given it `abandoned`, then a new rollback is decided; given the request delivered twice with the same `external_id`, then the second delivery records nothing (SPEC-0002 R33). Verification: TDD.
- **AC6** (R7): Given a completed rollback whose revert pull request 58 merged, when an approver requests the rollback of pull request 58, then `input_ignored` with `rollback_of_rollback` is recorded; given a pull request 60 opened by a person on the branch `revert-57-feat/12-record-entry` and merged, then its merge is recorded under SPEC-0002 P13 and a request to roll back pull request 60 is decided. Verification: TDD.
- **AC7** (R8): Given 200 merges recorded after the merge of pull request 57 and a `limits_set` recorded between them, when an approver requests the rollback of pull request 57, then `rollback_decided` is recorded with its merge commit; given a request naming pull request 99 never merged, then `rollback_target_unknown`. Verification: TDD.
- **AC8** (R9, R10): Given an approver request to roll back pull request 57, when decided, then `rollback_decided` records the merge commit, issue 12 and task T1, and `next_steps` proposes `revert`; given a `project_step_requested` for `revert`, then `step_started` with the step `revert` and the branch `revert-57-wayloop-1` is recorded, no turn is counted and no budget scope is charged; given a second request while the dispatch is open, then it is refused with `dispatch_open`; given a request for a rollback in `awaiting_checks`, then it is refused with `project_step_not_applicable`. Verification: TDD.
- **AC9** (R10, R36): Given a rollback of pull request 57 whose first dispatch failed in the executor and was retried, whose retried dispatch prepared a pull request that an answer `retry` discarded, and which an approver then abandoned with `rollback_abandon_requested` while its next dispatch was open, when a new rollback of pull request 57 is decided and dispatched, then the branches recorded in `step_started` are `revert-57-wayloop-1`, `revert-57-wayloop-2`, `revert-57-wayloop-3` and `revert-57-wayloop-4`, and no branch appears twice. Verification: TDD.
- **AC10** (R11): Given a fixture repository with a squash-merged commit, and one with a merge commit of two parents, and the default branch moved one commit ahead, when the runtime runs the step `revert`, then the branch starts at the head of the default branch, holds one new commit with the header `revert: undo pull request 57`, which passes SPEC-0001 R11, the merge commit is reverted against its first parent, the push is not forced, the body holds `Refs #12`, and the result validates against the schema of `revert_result`; given a later commit that changed the same lines, then the outcome is `conflict` with the conflicting paths and nothing is pushed; given a later commit that already undid the change, then the outcome is `empty` and nothing is pushed; given a pull request merged by rebase with two commits, then the outcome is `unsupported`. Verification: end-to-end.
- **AC11** (R12, R13, R14, B1): Given a rollback in `reverting` with an open dispatch, when a `revert_result` `prepared` names pull request 58 at head H1, then `step_completed` is recorded with H1 and the rollback is in `awaiting_checks`; given then `branch_changes_observed` at H1 with paths within `target_paths` and a run at H1 with every required check `success`, in either order, then the rollback is in `merge` after the second of the two, with the gate events of R16; given the checks green and the paths observed before the `revert_result`, then the rollback moves to `merge` in the input of the `revert_result`; given paths at H1 outside `target_paths`, then it is held with `revert_not_pure` and its question is opened; given a rollback in `merge` with a pending merge gate at H1, when `branch_changes_observed` at H1 reports a path outside `target_paths`, then the gate is withdrawn with `revert_not_pure`, the rollback is held with `revert_not_pure` and its question is opened (third counter-review, finding 7). Verification: TDD.
- **AC12** (R12, R18): Given a rollback in `reverting` with an open dispatch, when a `revert_result` `conflict` arrives, then `step_completed` with the outcome `conflict`, `gate_opened` of a question `rollback_blocked` with the options `retry` and `abandon`, and `rollback_blocked` with `revert_conflict` are recorded. Verification: TDD.
- **AC13** (R15): Given a rollback in `awaiting_checks` at H1, when a run at H1 has one required check `timed_out`, then it is held with `revert_checks_failed`; given a run with one check `cancelled` and no failure, then only the conclusions are recorded; given a rollback in `merge` with a pending gate, when the revert pull request is synchronized at H2, then the gate is withdrawn with `head_changed` and the rollback is held with `revert_head_changed`; given a synchronization at H1, then `input_ignored` with `head_unchanged`. Verification: TDD.
- **AC14** (R16, R17, R35): Given the profile `supervised` and a revert of tier `substantial`, when the rollback reaches `merge`, then `gate_opened` of kind `merge` names the rollback as subject and no `merge` action is proposed until an approver approves it; given the profile `delegated`, then `gate_waived` is recorded with the profile, the policy revision and its approver; given `delegated` and a revert path marked security-sensitive by the policy, then the merge gate is opened; in every case `rollback_decided` is followed by no `gate_opened` and no `gate_waived` of its own. Verification: TDD.
- **AC15** (R18, R22): Given a rollback of pull request 57 in `merge` with an approved merge gate, held with `revert_checks_failed`, revert pull request 58, `limits.attempts` 3 and one revert attempt made, when an approver answers `retry`, then the merge gate is withdrawn with `rollback_retried`, the hold is removed, the attempts are 2, `rollback_unblocked` is the last event with `held` empty and `resumed_at` `reverting`, pull request 58 is no longer the recorded revert pull request, `next_steps` proposes `close_pull_request` for 58 and then `revert`, and a later `pull_request_closed` of 58 is recorded and ends the action; given three attempts made, then the answer `retry` records `input_ignored` with `rollback_attempts_exhausted`, `abandon` in `expected` and 3 in `found`, and the question stays pending. Verification: TDD.
- **AC16** (R18, R19): Given the profile `delegated` and a `revert_result` `conflict`, when it is decided, then the question is recorded as `gate_waived` with the resolution `stop` and the critical mark, no `gate_opened` is recorded, and the rollback is held with `stopped_by_policy`, whose `rollback_blocked` has the cause `revert_conflict`, with that stop reason; when an approver sends `unblock_requested` naming the rollback, then it returns to `reverting` with one more attempt; at the attempt limit, then `input_ignored` with `rollback_attempts_exhausted` and the hold remains. Given a rollback in `awaiting_checks` at H1 without a hold, when an approver sends `stop_requested`, then the hold `stopped_by_person` and `rollback_blocked` are recorded and the rollback stays in `awaiting_checks`; when a run at H1 with every required check `success` and pure paths are then observed, then `seen` is updated and the rollback does not move; when an approver sends `unblock_requested`, then the rollback moves to `merge` in that input with the events of R16, and `rollback_unblocked` is the last event, with `held` empty and `resumed_at` `merge`; given instead a run at H1 with `rust` `failure` observed while stopped, when an approver sends `unblock_requested`, then the hold `revert_checks_failed` and its question are entered and `rollback_unblocked` is the last event, with `removed` `stopped_by_person`, `held` `revert_checks_failed` and `resumed_at` `awaiting_checks`; given instead `rollback_abandon_requested` from an approver while stopped, then it is `abandoned` with `abandoned_by_person`. Each of these records `input_ignored` with `no_effect` and changes nothing: `unblock_requested` naming a rollback without a hold; `unblock_requested` naming `executor_failure` for a rollback held with `stopped_by_person`; `unblock_requested` naming `revert_conflict` while its question is pending; `stop_requested` naming a rollback already held with `stopped_by_person`, or one `completed` or `abandoned`; `rollback_abandon_requested` naming a rollback `completed` or `abandoned`. Each of `stop_requested`, `unblock_requested` and `rollback_abandon_requested` from an approver naming a `RollbackRef` that no rollback has records `input_ignored` with `rollback_unknown`, and from a handle that is not an approver `actor_not_authorised`. Verification: TDD.
- **AC17** (R19): Given a rollback held with `revert_conflict` and its revert pull request open, when `pull_request_checks_completed`, `branch_changes_observed` and `pull_request_synchronized` of its current revert branch are observed, then each is recorded, `seen` is updated, and no hold, gate or state change follows; given a rollback in `reverting` with its dispatch D1 open, when an approver sends `stop_requested`, then the hold `stopped_by_person` is added, D1 is closed, and a later `revert_result` `prepared` of D1 is refused with `dispatch_stale`, leaving the rollback in `reverting`, held, with no dispatch; given states reached by random sequences of decided inputs, then no held rollback has an open dispatch (#370, decided by the maintainer on 2026-11-29). Verification: TDD, property test.
- **AC18** (R20): Given a rollback in `merge` with an approved gate at H1, when `pull_request_merged` of its revert pull request at H1 is observed, then `pull_request_merged`, `rollback_completed` with the outcome `merged` and the merge commit, `reconciliation_required` with `rolled_back` for task T1 and `coverage_stale` for each covered unit citing a changed path are recorded in that order and the rollback is `completed`; given the merge observed while the rollback is in `awaiting_checks`, or of a pull request of an earlier revert branch of the rollback, then `gate_bypassed` and `reconciliation_required` with `merged_without_approval` are recorded as well; given a rollback completed with `empty`, then `rollback_completed` with `empty` and `reconciliation_required` with `rolled_back` are recorded; in every case no row of SPEC-0002 P13 is applied. Verification: TDD.
- **AC19** (R21, R25): Given a rollback in `merge` that held issue 14 with `dependency_rolled_back`, when its revert pull request is closed without merge, then the merge gate is withdrawn with `pull_request_closed`, `rollback_abandoned` is recorded with `pull_request_closed`, the hold of issue 14 is removed and `issue_unblocked` is recorded for it; given an answer `abandon` while the revert pull request is open, then the rollback is `abandoned` and `close_pull_request` is proposed for that pull request; given a rejection of the merge gate, then `rollback_abandoned` with `merge_rejected`; given the outcome `unsupported`, then `rollback_abandoned` with `revert_unsupported`; given `rollback_abandon_requested` from an approver for a rollback held with `stopped_by_person`, then `rollback_abandoned` with `abandoned_by_person` and its holds cleared. Verification: TDD.
- **AC20** (R23): Given a rollback in `awaiting_checks` on the branch `revert-57-wayloop-2`, when a `pull_request_review_submitted` of its pull request is observed, then that event is recorded and nothing else changes; given a `pull_request_opened` on `revert-57-wayloop-1`, then the pull request is added to `open_pull_requests` and `close_pull_request` is proposed for it; given a `pull_request_checks_completed` with the branch `revert-57-wayloop-2` and a pull request number not yet in `revert_pull_requests`, then K10 selects it by its branch; given an observation on the branch `revert-57-wayloop-9`, recorded by no `step_started`, then no row K is selected; given the rollback `abandoned`, when a pull request of `revert-57-wayloop-2` merges, then SPEC-0002 P13 is applied and `reconciliation_required` with `merged_after_end` is recorded, and a `pull_request_review_submitted` records `input_ignored` with `no_effect`. Verification: TDD.
- **AC21** (R24): Given task T1 of issue 12 `done`, task T2 of issue 14 at `build`, task T5 of issue 16 at `merge` with an approved merge gate, task T6 of issue 17 at `merge` with a waived merge gate, task T3 of issue 15 `open`, all depending on T1, and task T4 `done` depending on T1, when the rollback of the merge of issue 12 is decided, then issue 12 and T1 stay `done`; issue 14 is held with `dependency_rolled_back`; the gate of issue 16 is withdrawn with `dependency_rolled_back` and issues 16 and 17 are at `pull_request`, held, with no `merge` action; issue 15 is not ready with `dependency_rolled_back`; and `rollback_decided` lists T4 among the dependents already done. Given also issue 19 at `build` and issue 18 at `claim`, both depending on T1 and checked out with no open dispatch and no pull request, and issue 14 checked out with its dispatch open, then `checkout_released` with the reason `held` and the task transition `implementing` to `approved` (SPEC-0002 R88) is recorded for issue 18 and then for issue 19, after every `issue_blocked` of the input and as its last events, their lanes are free and their holds remain; issue 14 keeps its checkout until the input that closes its dispatch, and issues 16 and 17 keep their lanes; given the same dependents and the rollback decided by K2 at a run that also reports the check `docs` failed after `rust`, then the events of R88 follow the events of `docs` and are the last of the input (#370, decided by the maintainer on 2026-11-29; second critic pass, B1). Verification: TDD.
- **AC22** (R25): Given issue 16 at `pull_request`, held with `dependency_rolled_back`, with green checks at its verified head and every item of its checklist confirmed, when an approver sends `unblock_requested` naming that reason, then the hold is removed and the row I16 or I17 of SPEC-0002 is applied: the `command` items of the phase `review` are confirmed, the issue moves to `merge` and its gate is opened or waived; given instead a `development` item not confirmed, then I54 applies, the issue is held with `reconciliation_required` and the code `checklist_unconfirmed`, and no merge gate is opened or waived; given issue 14 held, when a `plan_observed` shows its task without T1 in `depends_on`, then the hold is removed; given an `unblock_requested` from a handle that is not an approver, then `input_ignored` with `actor_not_authorised` and the hold remains; given issue 15 `open` and acknowledged, then the readiness code is no longer reported. Verification: TDD.
- **AC23** (R26): Given a rollback started by the engine and completed for task T1 under the profile `delegated`, when a `roadmap_change` gate is opened for a proposal that adds task T7 depending on T1, then `gate_opened` carries `person_gate` true and no `gate_waived` is recorded; when the gate is withdrawn and a new proposal naming T1 is returned, then the new gate is a person gate too; when an approver resolves it, then the next gate naming T1 follows the profile; given a rollback started by a person, then no pin is set. Verification: TDD.
- **AC24** (R27, R28, R29): Given the required check `rust` with a kept run `success` at C0, and C1, with first parent C0, the merge commit of the closing pull request of issue 12, when a run at C1 with the run attempt A1 = `9001.1` reports `rust` `failure`, then `default_branch_checks_completed` and `reconciliation_required` with `regression_suspected` are recorded and no rollback; when a run at C1 with the run attempt A2 = `9001.2` reports `failure`, then `default_branch_checks_completed` and `rollback_decided` with the trigger `post_merge_check`, the check `rust`, C1 and A1, A2 are recorded with the engine as actor, in each of the profiles `supervised`, `critical` and `delegated`; given instead a run at C1 with A2 `success`, then the suspicion is cleared and nothing else is recorded; given the run of A2 delivered again, then nothing is recorded; given instead a run at C1 with A2 `cancelled`, then the suspicion is cleared, `reconciliation_required` with `regression_unconfirmed` is recorded and no rollback (Q19). Verification: TDD.
- **AC25** (R29, R30): Given C1 as in AC24 and an abandoned rollback of its merge, or C1 the merge of a revert pull request, or of a pull request without issue, or a push to the default branch, when `rust` fails at C1 after `success` at C0, then `reconciliation_required` with `regression_not_reverted` and `detail` `rollback_decided`, `revert_pull_request`, `not_planned_issue` or `not_a_merge` is recorded and no rollback; given C1 suspected as in AC24 and a rollback of its merge requested by an approver before the second run, when the second run fails, then the suspicion is cleared and `regression_not_reverted` with `detail` `rollback_decided` is recorded; given no kept run at C0 and the latest kept run `success`, then `regression_unattributed`; given the latest kept run `failure`, then no `reconciliation_required`. Verification: TDD.
- **AC26** (R27): Given runs of `rust` at C0, C1 and C2 in that order, when the state is inspected, then it holds the runs at C2 and C1 only, each with commit, parent and conclusion; given a run at C2 with `rust` `cancelled` after a `success`, then the kept runs do not change; given a `policy_set` that removes `rust` from the required checks, then its entries are dropped. Verification: TDD.
- **AC27** (R31): Given a rollback, when decided, then `rollback_decided` lists exactly the kept effects of the table Limits, `done_dependents` only when there is one; and given every reachable state of the explorer of AC33, then no action, dispatch or event deletes or rewrites history, force-pushes, or touches a tag, a release, a package, a tracker comment or the ledger. Verification: TDD and property test.
- **AC28** (R32): Given a ledger replayed to a state, when every rule of this specification is evaluated on that state, then no rule reads an event outside the state; given a snapshot taken after a merge and its rollback requested after the snapshot, then the decision equals the decision taken without the snapshot. Verification: property test.
- **AC29** (R33): Given a checked-out issue with no dispatch and no hold, an issue at `merge` with an approved gate, a ready issue, a rollback in `reverting` with one pull request to close, a rollback in `merge` with a waived gate, and zero free workers, when `next_steps` is computed, then the actions are the `run_step`, the `merge` of the issue, then for the rollbacks by `RollbackRef` the `close_pull_request` and the `revert`, and the `merge`, and no claim; given a rollback held with `revert_conflict` and a pending question, then `stops` holds `rollback_blocked` naming the rollback; given a rollback held with `stopped_by_person` and a pull request in `open_pull_requests`, then no `close_pull_request` is proposed for it until it resumes (R22). Verification: TDD.
- **AC30** (R34): Given any sequence of random inputs in which no recorded approver acts, when decided and applied, then no `rollback_decided` has a person as actor, no rollback question is resolved by `question_answered`, and every rollback started is started by the engine trigger of R29. Verification: property test.
- **AC31** (R36): Given a rollback, when executor failures and `retry` answers are generated without bound, then the revert attempts never exceed `limits.attempts` and the retries of one attempt never exceed `limits.executor_retries`. Verification: property test.
- **AC32** (R37): Given `ENABLED_AUTONOMY_PROFILES` listing only `supervised`, when a policy with the profile `delegated` is given, then it is refused with `policy_waiver_not_allowed`; given the release readiness check and a roadmap in which a task that cites SPEC-0023 is open, when an engine whose constant lists `delegated` is checked for release, then readiness fails naming the open task; given every task that cites SPEC-0023 `done`, then it passes. Verification: TDD and inspection in release readiness.
- **AC33** (R6, R7, R18, R20, R21, R26, R29, R38, R40): Given the explorer of the issue cycle of SPEC-0002 AC86 extended with rollbacks, the default branch and its checks, when every reachable state is explored, then: no rollback targets the merge of a revert pull request of a rollback; at most one rollback of a target is not `abandoned`; the engine starts at most one rollback of a target over the whole run; progress: from every reached state with a rollback that is not `completed` or `abandoned`, some sequence of inputs of the modelled actors, using neither K14, K22 nor the answer `abandon`, changes its `rollback_state` or removes one of its holds; R38 is modelled, with the head of the default branch, its check runs (completed, cancelled and never completed), the requests of R38, the deadlines of R39 and R40 as due events and `run_started`, so that a merge withheld by R38 is not a stuck state only when such a sequence exists, every wait records at most one request with `timed_out` and one `default_branch_checks_overdue`, and every run started while a wait lasts gets its own request and closure (third counter-review, finding 5; the deadlines, #370, decided by the maintainer on 2026-11-29; the wait of a revert pull request and `run_started`, second critic pass, B2 and B3); no merge of an issue is proposed while it holds `dependency_rolled_back`; and no chain of more than one rollback by the engine exists without a person: a task planned by a `roadmap_change` that names a task rolled back by the engine is the target of an engine rollback only when a recorded approver resolved that gate. Verification: property test (model exploration).
- **AC34** (R38, R27): Given the required checks `docs` and `rust`, an issue at `merge` with an approved gate and a rollback in `merge` with a waived gate, and a merge of commit C2 into the default branch after runs of both checks at C1, when the merge is decided, then `default_branch_checks_requested` names C2, `docs` and `rust` with the cause `head_changed`, no `merge` action is proposed and `stops` holds `default_branch_checks_pending` naming C2 for the issue and the rollback; given then a run at C2 with `docs` `success` and `rust` `cancelled`, then the same, and `default_branch_checks_requested` names C2 and `rust` with the cause `run_cancelled`; given a second run at C2 with `rust` `cancelled`, then no request is recorded and the stop remains; given a run at C2 with `rust` `failure`, then both `merge` actions are proposed; given then late re-runs of `rust` at C1 and at C0, then the run at C2 stays kept and both `merge` actions are still proposed; given a `policy_set` that adds the required check `lint`, then `default_branch_checks_requested` names C2 and `lint` with the cause `check_added` and the merges are withheld until a run of `lint` at C2; given a policy with no required check, then they are proposed at once; given a ledger with no merge or push recorded, then `default_branch_settled` holds and the first merge is proposed; given a `default_branch_pushed` of C3, then they are withheld again until both checks complete at C3; given `rust` suspected at C3 (R28), then they are withheld with the stop reason naming C3 until the confirming run concludes. Verification: TDD.
- **AC35** (R39, R38): Given `limits.checks_wait_minutes` 60, the required checks `docs` and `rust`, an issue at `merge` with an approved gate, and a merge of C2 into the default branch recorded at T, after which a run at C2 reports `docs` `success` and no run of `rust` completes, when `due_events` is called at T plus 59 minutes, then it returns nothing; at T plus 60 minutes, then it returns `default_branch_checks_requested` naming C2 and `rust` with the cause `timed_out`, and once recorded, a call at T plus 61 minutes returns nothing; at T plus 120 minutes, then it returns `reconciliation_required` with `default_branch_checks_overdue` naming C2 and `rust`, `next_steps` proposes no `merge` and `stops` holds `default_branch_checks_pending` naming C2; a call at T plus 500 minutes returns nothing; given then a `run_started` recorded at T plus 300 minutes with `rust` still awaited at C2, then the wait starts again at that event: `due_events` returns nothing at T plus 359 minutes, the request with `timed_out` naming C2 and `rust` at T plus 360 minutes and `default_branch_checks_overdue` at T plus 420 minutes (second critic pass, B3); when a run at C2 then reports `rust` `success`, then the `merge` is proposed and the wait is cleared; given instead a `default_branch_pushed` of C3 recorded at T plus 90 minutes, then the wait starts again at that event and the next deadline falls at T plus 150 minutes; given `rust` suspected at C1 other than the head C2, with its confirming run in progress at the first deadline, then `due_events` returns two requests with `timed_out`, the first naming C2 and `rust`, the second naming C1 and `rust`; given a configuration with `limits.checks_wait_minutes` 0, then `wayloop init` refuses it with `limit_range`; given none, then the default is recorded in the first `limits_set` and listed in `meta.defaults_applied` (#370, decided by the maintainer on 2026-11-29). Verification: TDD.
- **AC36** (R18, R33, K17): Given a rollback R1 in `reverting` with its `revert` dispatch D1 open, when an approver sends `stop_requested` naming R1, then `rollback_blocked` with `stopped_by_person` is recorded, D1 is closed and kept in `cancelled_dispatches` of R1, `next_steps` proposes `cancel` naming D1 and no other action of R1, and after the `executor_call_recorded` caused by D1, a call record with zero tokens that charges no budget, `cancel` is no longer proposed (Q21); when an approver sends `unblock_requested`, then `revert` is proposed and its dispatch records the branch with the next ordinal; given a pull request opened on the branch of D1 before the stop, then it is added to `open_pull_requests` and `close_pull_request` is proposed for it after the rollback resumes; given the loop paused (SPEC-0002 R77) with a rollback in `reverting` without a hold and a rollback in `merge` with a waived gate, when `next_steps` is computed, then no `revert`, `merge` or `close_pull_request` of a rollback is proposed and `stops` holds `loop_paused`, while a `cancel` of a rollback is still proposed; given a confirmed failure of R29 while the loop is paused, then `rollback_decided` is recorded and no action of it is proposed until `loop_resumed` (#370, decided by the maintainer on 2026-11-29). Verification: TDD.
- **AC37** (R40): Given `limits.checks_wait_minutes` 60, the required check `rust` and a rollback that enters `awaiting_checks` at T with its revert pull request 58 at H1, when no run of `rust` at H1 completes, then `due_events` returns nothing at T plus 59 minutes and returns at T plus 60 minutes `pull_request_checks_requested` with the rollback as `subject`, `pull_request` 58, `head_sha` H1, `checks` `rust` and the cause `timed_out`, and at T plus 120 minutes `reconciliation_required` with `pull_request_checks_overdue` naming the rollback, pull request 58 and H1, the events of SPEC-0002 R38 as amended by #389; no hold is added, the rollback stays in `awaiting_checks` and `stops` holds `awaiting_checks` naming it; given instead a `stop_requested` at T plus 30 minutes and an `unblock_requested` at T plus 200 minutes, then no deadline is returned while it is held and the wait starts again at the `unblock_requested`; given a `run_started` while the wait lasts, then the wait starts again at it; given a run at H1 with `rust` `success` and pure paths, then the rollback moves to `merge` and the wait is cleared (#370, decided by the maintainer on 2026-11-29; second critic pass, B2). Verification: TDD.
## Model

### Targets

| Target kind | Named in `rollback_requested` by | Resolved to the event | Trigger |
| --- | --- | --- | --- |
| `merge` | Pull request number | The `pull_request_merged` of that pull request into the default branch, kept in the rollback index (R8): the closing pull request of a planned issue (SPEC-0002 I18, I24) or any other merge of a pull request (P13) | Person, for every merge of a pull request (Q5, decided by the maintainer on 2026-11-28); engine under R29, for merges of planned issues only |

A person sees the pull request numbers of merges in `wayloop status` and in the history of the
ledger (SPEC-0004). Pushes are not a target (N1).

### Named conditions

These conditions join section Named conditions of SPEC-0002, which is amended to hold them; each
is one predicate of the core.

| Name | Holds when | Cited by |
| --- | --- | --- |
| `merge_bypassed(subject, h)` | The merge of the head `h` of a pull request of the subject was not authorised: the merge gate of the subject is neither approved by a recorded approver nor waived, or `h` differs from the recorded head of the subject (for a rollback, the recorded revert head; a pull request of an earlier revert branch has no recorded head and is always bypassed) (N2, decided by the maintainer on 2026-11-28) | SPEC-0002 R34, I18, I24; R20, K13 |
| `revert_mergeable` | A revert pull request and head are recorded, the changed paths at that head are recorded and within `target_paths`, and every required check of the recorded policy is `success` at that head in `seen`, read after the input is applied; it holds when the policy lists no required check and the paths are recorded and pure | R14, R17, K4, K9, K10 |
| `default_branch_settled` | `default_branch_head` is absent; or, for each required check of the recorded policy, one of its kept runs (R27) has `commit` equal to `default_branch_head`, and no required check has a suspected commit. It holds when the policy lists no required check and none is suspected. Kept runs are completed runs only, since a run `cancelled` changes no kept run (R27); a deadline of R39 never changes it (Q17, #370, decided by the maintainer on 2026-11-29; the one definition, third counter-review, finding 1; the suspected commit, Q19, #370, decided by the maintainer on 2026-11-29; the deadline, #370, decided by the maintainer on 2026-11-29) | R38, R39; SPEC-0002 R39 |
| `rollback_eligible(c)` | All four conditions hold, each named by the value of the closed enum `rollback_ineligibility` that R29 and R30 report when it is the first to fail, in this order: `c` is the merge commit of a recorded `pull_request_merged` (`not_a_merge`); that merge is of the closing pull request of a planned issue (SPEC-0002 I18, I24) (`not_planned_issue`); its pull request is not in `revert_pull_requests` (`revert_pull_request`); no rollback of that merge has ever been decided, abandoned ones included (`rollback_decided`) (second counter-review, finding 11) | R28, R29, R30, K2 |

### Rollback cycle

States of a rollback (`rollback_state`): `reverting`, `awaiting_checks`, `merge`, `completed`,
`abandoned`. `completed` and `abandoned` are terminal. A rollback holds a set of holds, at most
one of each reason, each `{reason, gate}`, as an issue does (SPEC-0002 table Holds); it is held
while the set is not empty. The reasons are `revert_conflict`, `revert_not_pure`,
`revert_checks_failed`, `revert_head_changed` and `executor_failure`, values of `hold_reason` of
SPEC-0002 used only by rollbacks, and `stopped_by_person` and `stopped_by_policy`, the values of
SPEC-0002 with the same meanings (D2, #370, decided by the maintainer on 2026-11-28;
`stopped_by_policy`, Q18, #370, decided by the maintainer on 2026-11-29). A row that enters one of the first four reasons enters it under R18: with its question
as `gate`, or, where the profile waives `rollback_blocked`, the hold `stopped_by_policy` in its
place, whose `gate` is the `gate_waived`; `gate` is absent for `executor_failure` and
`stopped_by_person`. A rollback holds at most one hold with a question gate, and never one with a
question gate together with `stopped_by_policy` (invariant, Q18). A held rollback has no open
dispatch (R19). The current revert branch is the branch of the latest
`step_started` of the rollback; its revert branches are all those branches.

| # | From | Input (class) | Guard | Actor | To | Recorded |
| --- | --- | --- | --- | --- | --- | --- |
| K1 | (none) | `rollback_requested` (observation) | In this order: actor is an approver (`actor_not_authorised`); kind `merge` (`rollback_target_invalid`); the pull request merged into the default branch (`rollback_target_unknown`); not in `revert_pull_requests` (`rollback_of_rollback`); no rollback of the target that is not `abandoned` (`rollback_exists`) | Person | `reverting` | `rollback_decided`; for each dependent at `merge`, by issue number, `gate_withdrawn` (`dependency_rolled_back`) for a pending or approved merge gate; `issue_blocked` (`dependency_rolled_back`) for each dependent from `claim` to `merge`, by issue number; then, as the last events of the input, the release of SPEC-0002 R88 for each dependent it applies to, by issue number (R24; second critic pass, B1) |
| K2 | (none) | `default_branch_checks_completed` (observation) | Selector: R29 decides a rollback | Engine | `reverting` | `default_branch_checks_completed`, the events of R28 and R30 for checks before it in code point order, then the events of K1 with the trigger `post_merge_check` other than the release of SPEC-0002 R88, then the events of the remaining checks, then, as the last events of the input, the release of SPEC-0002 R88 for each dependent it applies to, by issue number (S1; the release, second critic pass, B1) |
| K3 | Any rollback | `project_step_requested` (command), step `revert` | Rollback in `reverting` (`project_step_not_applicable`); no hold (`rollback_on_hold`); no open dispatch (`dispatch_open`) | Engine | Same, dispatch open, ordinal plus one | `step_started` (step `revert`, subject the rollback, `branch`) |
| K4 | `reverting`, dispatch open | `revert_result` (result), outcome `prepared` | Result valid against its schema (`result_schema`) | Engine | `awaiting_checks` (a held rollback has no open dispatch, R19); then, from what `seen` holds at that head, in this order: changed paths not pure, hold `revert_not_pure` (R13); a required check failed, hold `revert_checks_failed` (R15); `revert_mergeable`, `merge` (R14) | `step_completed` (`prepared`, `head_sha`); then the events of the hold or of R16 |
| K5 | `reverting`, dispatch open | `revert_result`, outcome `conflict` | As K4 | Engine | Same, dispatch closed, hold `revert_conflict` | `step_completed` (`conflict`), `gate_opened` (question `rollback_blocked`) or `gate_waived` (R18), `rollback_blocked` |
| K6 | `reverting`, dispatch open | `revert_result`, outcome `empty` | As K4 | Engine | `completed` | `step_completed` (`empty`), `rollback_completed` (`empty`), `reconciliation_required` (`rolled_back`) (R20) |
| K7 | `reverting`, dispatch open | `revert_result`, outcome `unsupported` | As K4 | Engine | `abandoned` | `step_completed` (`unsupported`), `rollback_abandoned` (`revert_unsupported`), the effects of R21 |
| K8 | `reverting`, dispatch open | `executor_failure` (result) or an invalid `revert_result` | Selector: retries below or at least `limits.executor_retries`, as SPEC-0002 I28 and I29 | Engine | Same, dispatch closed; at the limit, hold `executor_failure` | `step_retried` or `result_rejected`; at the limit `step_failed`, `rollback_blocked` |
| K9 | `awaiting_checks` or `merge`, not held | `branch_changes_observed` at the current revert branch | Selector: at the recorded revert head or not; pure or not (R13) | Any (fact) | At another head: same, `seen` updated. At the recorded head: not pure, hold `revert_not_pure` (R13); pure in `awaiting_checks`, R14; pure in `merge`, same | `branch_changes_observed`; not pure: `gate_withdrawn` (`revert_not_pure`) for a pending merge gate, `gate_opened` (question) or `gate_waived`, `rollback_blocked`; R14: the events of R16 |
| K10 | `awaiting_checks` or `merge`, not held | `pull_request_checks_completed` of the current revert branch | Selector: at the recorded revert head or not; a required check failed; `revert_mergeable` | Any (fact) | At another head: same, `seen` updated. Failed: hold `revert_checks_failed` (R15). Mergeable in `awaiting_checks`: `merge` (R14). Otherwise: same | `pull_request_checks_completed`; failed: `gate_withdrawn` (`checks_failed`) for a pending merge gate, `gate_opened` (question) or `gate_waived`, `rollback_blocked`; R14: the events of R16 |
| K11 | `awaiting_checks` or `merge`, not held | `pull_request_synchronized` of the recorded revert pull request | `new_head` of SPEC-0002; an observation at the recorded head records `input_ignored` (`head_unchanged`) | Any (fact) | Same, hold `revert_head_changed` | `pull_request_synchronized`, `gate_withdrawn` (`head_changed`) for a pending merge gate, `gate_opened` (question) or `gate_waived`, `rollback_blocked` |
| K12 | `merge` | `approval` of its merge gate | G2 or G3 of SPEC-0002 | Person | Approved: same, gate approved; rejected: `abandoned` (R21) | As G2 or G3; when rejected, `rollback_abandoned` (`merge_rejected`) and the effects of R21 |
| K13 | `reverting`, `awaiting_checks`, `merge`, held or not | `pull_request_merged` of a pull request of a revert branch of the rollback | Selector: before SPEC-0002 P13 | Any (fact) | `completed` | R20 |
| K14 | `reverting`, `awaiting_checks`, `merge`, held or not | `pull_request_closed` of the recorded revert pull request | None | Any (fact) | `abandoned` | `pull_request_closed`, the events of R21 with the reason `pull_request_closed` |
| K15 | A hold with its question pending | `answer` on its question | Actor is an approver (`actor_not_authorised`); option `retry` or `abandon` (`option_unknown`); `retry` only below `limits.attempts` (`rollback_attempts_exhausted`, `abandon` in `expected`) | Person | `retry`: that hold removed, `reverting`, attempt plus one, revert pull request and merge gate dropped; `abandon`: `abandoned` | `question_answered`, `gate_resolved`; for `retry`, `gate_withdrawn` (`rollback_retried`) for a pending or approved merge gate, then `rollback_unblocked` (R19); for `abandon`, `rollback_abandoned` (`abandoned_by_person`) and the effects of R21 |
| K16 | A hold that a person may remove (section Holds of a rollback) | `unblock_requested` naming the rollback, with that reason or none | Actor is an approver (`actor_not_authorised`); for `stopped_by_policy`, attempts below `limits.attempts` (`rollback_attempts_exhausted`) | Person | The holds named removed, with the effects of section Holds of a rollback; when no hold remains, R19 | For `stopped_by_policy`, `gate_withdrawn` (`rollback_retried`) for a pending or approved merge gate; the events of R19; `rollback_unblocked`, last |
| K17 | `reverting`, `awaiting_checks`, `merge`, without the hold `stopped_by_person` | `stop_requested` naming the rollback | Actor is an approver (`actor_not_authorised`) | Person | Same, hold `stopped_by_person` added; an open dispatch closed and kept in `cancelled_dispatches`, with the action `cancel` naming it (SPEC-0002 R75; R18) | `rollback_blocked` (`stopped_by_person`) |
| K18 | Held | `branch_changes_observed`, `pull_request_checks_completed` or `pull_request_synchronized` of its current revert branch | None | Any (fact) | Same, `seen` updated | The observation as its event (R19) |
| K19 | `reverting`, `awaiting_checks`, `merge` | Any other observation of a revert branch of the rollback, or one of a branch other than the current revert branch | None | Any (fact) | Same; `pull_request_opened` or `pull_request_reopened` adds the pull request to `open_pull_requests` and `revert_pull_requests`; `pull_request_closed` removes it from `open_pull_requests`; in `reverting`, a `branch_changes_observed` or `pull_request_checks_completed` of the current revert branch updates `seen` | The observation as its event (R23) |
| K20 | `completed`, `abandoned` | `pull_request_merged` of a pull request of a revert branch of the rollback | None | Any (fact) | Same | As SPEC-0002 P13, and `reconciliation_required` (`merged_after_end`) (R23) |
| K21 | `completed`, `abandoned` | Any other observation of a revert branch of the rollback | None | Any (fact) | Same; a `pull_request_closed` of a pull request in `open_pull_requests` removes it | `pull_request_closed` for such a close; otherwise `input_ignored` (`no_effect`) |
| K22 | `reverting`, `awaiting_checks`, `merge`, held or not | `rollback_abandon_requested` naming the rollback | Actor is an approver (`actor_not_authorised`) | Person | `abandoned` | `rollback_abandoned` (`abandoned_by_person`), the effects of R21 |
| K23 | Any | `unblock_requested`, `stop_requested` or `rollback_abandon_requested` naming the rollback, in a case of R18 that has no effect: no hold a person may remove, a reason not held, a hold whose question is pending; a stop of a terminal rollback or of one held with `stopped_by_person`; an abandonment of a terminal rollback | Actor is an approver (`actor_not_authorised`) | Person | Same | `input_ignored` (`no_effect`) (R18) |
| K24 | (none) | `unblock_requested`, `stop_requested` or `rollback_abandon_requested` naming a `RollbackRef` that no rollback has | Actor is an approver (`actor_not_authorised`) | Person | None | `input_ignored` (`rollback_unknown`) (R18) |

These rows K1 to K24 join the constant transition table of SPEC-0002 R54, so that AC1 and AC54 of SPEC-0002
enumerate them. An observation of a pull request or a branch selects a row of this table when its
branch is a revert branch recorded in `step_started` of a rollback, compared by exact spelling
(R23), and never a row of SPEC-0002 that matches the branch of an issue or P13, except where K20
applies P13. A branch whose name only has the form `revert-<number>-<anything>` (SPEC-0001
section Naming grammar) selects no row of this table.

Limits of the cycle, stated: the engine merges with squash, one commit per pull request
(SPEC-0006, section Dependencies; D3, #370, decided by the maintainer on 2026-11-28), so only a
pull request that a person merged outside the loop (SPEC-0002 I24, P13) can be merged by rebase
with more than one commit. Such a merge cannot be reverted by one commit, so the step returns
`unsupported` and the rollback is abandoned; the person reverts it by hand, and that revert pull
request follows P13 (N3, decided by the maintainer on 2026-11-28). The engine does not attribute a
failure to such a merge either: the first parent of its last commit is a commit of the same pull
request, which has no kept run.

### Holds

A row joins the table Holds of SPEC-0002 (S5, decided by the maintainer on 2026-11-28):

| Reason | Entered by | Removed by | A person may remove it with `unblock_requested` | Target at removal (from the state at that moment), and effects |
| --- | --- | --- | --- | --- |
| `dependency_rolled_back` | R24 (K1, K2) | `unblock_requested` naming that reason by an approver, which acknowledges every rolled-back task the issue depends on; a `plan_observed` after which the task lists no rolled-back task that it has not acknowledged; the abandonment of the rollback (R21) when no other unacknowledged rolled-back dependency remains | Yes | At `pull_request` while `required_checks_green` and `at_verified_head` hold: the row I16 or I17 of SPEC-0002 that the recorded checks select, or I54 when an item of the checklist is not confirmed (R25); otherwise none |

`unblock_requested` naming `dependency_rolled_back` for an issue in `open` acknowledges the
rolled-back tasks it depends on and records `issue_unblocked`, so that the readiness code is no
longer reported. A condition joins the table Ready work and lanes of SPEC-0002: every task in
`depends_on` that is in `rolled_back_tasks` is acknowledged by the issue (`dependency_rolled_back`).

#### Holds of a rollback

The holds of a rollback (section Rollback cycle), entered and removed as follows (D2, #370,
decided by the maintainer on 2026-11-28; second counter-review, finding 1). Every input that
removes a hold records `rollback_unblocked` as its last event, with `removed`, `held` and
`resumed_at` (R19).

| Reason | Entered by | Removed by | A person may remove it with `unblock_requested` | Effect of the removal |
| --- | --- | --- | --- | --- |
| `revert_conflict`, `revert_not_pure`, `revert_checks_failed`, `revert_head_changed`, with the question pending | K4, K5, K9, K10, K11, R19, under R18 | The answer `retry` or `abandon` on its question (K15) | No | `retry`: one more attempt, revert pull request dropped, merge gate withdrawn (`rollback_retried`), `reverting` |
| `stopped_by_policy`, its `cause` one of those reasons | The same rows, under a profile that waives `rollback_blocked` (R18, Q18) | `unblock_requested` by an approver (K16) | Yes | As the answer `retry`; refused with `rollback_attempts_exhausted` at the limit |
| `executor_failure` | K8 | `unblock_requested` by an approver (K16) | Yes | Retries reset; `reverting` |
| `stopped_by_person` | `stop_requested` by an approver (K17) | `unblock_requested` by an approver (K16) | Yes | None; R19 applies when it was the last hold |

Every hold is cleared when the rollback ends (R20, R21).

### Limits

What a rollback keeps, and lists in `kept_effects` of `rollback_decided`, in this order:

| Kept effect | Listed |
| --- | --- |
| `history_kept`: the reverted commit stays in the history of the default branch; the revert is a new commit | Always |
| `external_side_effects`: releases, tags, packages, deployments and messages that the change caused, which the engine does not observe | Always |
| `tracker_writes`: comments, labels, statuses and notifications already written on the tracker | Always |
| `cost_spent`: provider tokens and cost recorded for the work | Always |
| `published_summaries`: summaries and hand-overs already published (SPEC-0003 R38) | Always |
| `done_dependents`: dependent tasks already `done` (R24) | When there is one |

A merge that is part of a published release is reverted on the default branch only; the release
stays published (Q13, decided by the maintainer on 2026-11-28). Withdrawing it is a
security-sensitive, irreversible action of a person (ADR 0032 D3), outside this specification.

`limits.attempts` and `limits.executor_retries` also bound the revert attempts and the executor
retries of a rollback (R36), which the rows of those keys in SPEC-0002 state. One limit bounds
every wait for checks: the wait of SPEC-0002 R38, as amended by #389, for the checks of a pull
request; the wait of R39 for the checks of the default branch; and the wait of R40 for the checks
of a revert pull request (#370, decided by the maintainer on 2026-11-29: one rule, one limit;
second critic pass, B2). That limit is `limits.checks_wait_minutes`, one row of the table Limits
and budgets of SPEC-0002, added by #389 and held there once, with its default, its minimum and
the rules of every limit of SPEC-0002 (Q20, #370, decided by the maintainer on 2026-11-29). This
specification reads it for the waits of R39 (`default_branch_wait`) and R40 (`checks_wait` of a
rollback), restates none of its values and adds no configuration key (#370, decided by the
maintainer on 2026-11-29).

Known limits, stated:

- **The state of rollbacks grows linearly with the merges.** The rollback index keeps every merge
  into the default branch for the life of the project (R8), and the maps of section State grow
  with the merges and the rollbacks, like the set of `external_id` values of SPEC-0002. No window
  bounds it (S10; D1, #370, decided by the maintainer on 2026-11-28).
- **The engine trigger needs a completed run at the first parent.** R28 attributes a failure at
  `c` only when the kept runs of the check hold a run at the first parent of `c` that completed
  with `success`. A run cancelled, for example because a later merge started a new run, keeps
  nothing (R27). With frequent merges and cancelled runs the first parent of a failing merge often
  has no kept run, and R30 then records `regression_unattributed` instead of a rollback: the
  regression reaches the approvers through SPEC-0007, and no merge is reverted by the engine
  (second counter-review, finding 9). R38 reduces this case for the merges of the loop: each of them
  lands on a head whose required checks completed, so its first parent has a kept run, and no
  merge of the loop starts a run that cancels a pending one (Q17, #370, decided by the maintainer
  on 2026-11-29).
- **A wait for the checks of the default branch ends the run, not the wait.** After the second
  deadline of R39 the merges of the loop stay withheld until a run completes at the head or a
  person moves the head; the engine never unblocks a merge by default (#370, decided by the
  maintainer on 2026-11-29). The next run starts the wait anew, with its own request and closure
  (R39; second critic pass, B3). The same holds for a revert pull request in `awaiting_checks`
  (R40).

### State

The state of SPEC-0002 gains:

| Field | Meaning |
| --- | --- |
| `rollbacks` | For each `RollbackRef`: `target` (pull request number), `trigger`, `rollback_state`, `dispatch`, `branches` (every revert branch recorded in its `step_started`, in order; the last is the current one), `pull_request` (`{number, head_sha}` of the recorded revert pull request, absent before `prepared` and after `retry`), `merge_gate` (the merge gate or waiver of R16 for the recorded revert pull request, cleared with it), `target_paths`, `seen` (for the heads of the current revert branch: changed paths and check conclusions, and the latest head of the recorded revert pull request observed by a `pull_request_synchronized`, cleared at each new dispatch), `open_pull_requests` (pull requests of its revert branches observed or reported open and not yet observed closed or merged), `holds` (the set of section Holds of a rollback, each `{reason, gate}`), `revert_attempts` (from 1), `retries`, `checks_wait` (absent unless the rollback is in `awaiting_checks` without a hold; otherwise `{since, deadlines}`, the one form of a wait for checks, R40), `cancelled_dispatches` (the dispatches of the rollback that an input other than their own result closed, K17 and the ends of R20 and R21, while SPEC-0002 R75 proposes `cancel` for them; an entry is removed by `apply` at the `executor_call_recorded` caused by that dispatch) |
| `merges` | The rollback index (R8): for each merge into the default branch, by pull request number and by merge commit: the hash of its `pull_request_merged`, `number`, `branch`, `merge_commit`, `issue` and `task` when it closed a planned issue, `last_ordinal` (the last ordinal of R10 used for it, 0 when none) and `rollbacks` (every rollback of it, in order) |
| `revert_pull_requests` | For each pull request reported by a `prepared` `revert_result` or opened on a revert branch: its rollback |
| `revert_branches` | For each revert branch recorded in a `step_started`: its rollback |
| `rolled_back_tasks` | Tasks whose merge has a rollback that is not `abandoned`, each with that rollback, the issues that acknowledged it (R25) and `pinned` (R26) |
| `default_branch_head` | Absent until the first `pull_request_merged` into the default branch or `default_branch_pushed` (SPEC-0002 P13) is recorded; then the commit of the latest of them (R38) |
| `default_branch_checks` | For each required check: `runs` (the last two `{commit, parent, conclusion}`, the run at `default_branch_head` never replaced by a run at another commit) and `suspect` (absent or `{commit, run_attempt}`) (R27) |
| `default_branch_requests` | The causes `head_changed`, `check_added`, `run_cancelled` and `timed_out` of the `default_branch_checks_requested` recorded for each required check at `default_branch_head`; cleared when the head changes (R38, R39) |
| `default_branch_wait` | Absent while `default_branch_settled` holds; otherwise `{since, deadlines}`, the one form of a wait for checks: `since` the `recorded_at` of the event after which the condition stopped holding, or of the latest event since then that changed `default_branch_head` or was a `run_started`; `deadlines` the deadlines of R39 recorded since `since`, 0, 1 or 2, returned to 0 by each event that sets `since` (R39; `run_started`, second critic pass, B3) |

`last_ordinal` is advanced by each `step_started` of a rollback in the entry of its merge. The
maps `merges`, `rollbacks`, `revert_pull_requests` and `revert_branches` grow with the merges and
rollbacks of the project, like the set of `external_id` values (SPEC-0002 section Machines and
state), a known limit (section Limits). Invariants added to SPEC-0002 section Invariants: a
rollback has a dispatch only in `reverting`, and never while it is held (R19); a rollback in
`completed` or `abandoned` has no hold, no dispatch and no pending gate; at most one rollback of a target is not `abandoned`; the ordinals of
the branches of a target are distinct and increasing; an issue at `merge` has no hold
`dependency_rolled_back`; a rollback holds at most one hold with a question gate, and never one
with a question gate together with `stopped_by_policy` (Q18).

### Events

Inputs:

| Input | Class | Sent by | Used by |
| --- | --- | --- | --- |
| `rollback_requested` | Observation | Tracker: person, target `{kind, pull_request}`, reason (free text, optional) | K1 |
| `default_branch_checks_completed` | Observation | Tracker: one run of the checks on the default branch: `commit`, `parent` (first parent), `suite`, `run_attempt` (the identity of the run attempt, `<run_id>.<attempt>`: the identifier of the run on the tracker and the number of its attempt, so that a re-run of the same run has another identity) (second counter-review, finding 15), `checks` (as `pull_request_checks_completed`); `external_id` `check_run_attempt:<run_id>.<attempt>` | K2, R27 to R30 |
| `revert_result` | Result | Runtime, for a dispatch of `revert`: outcome `prepared` (`number`, `head_sha`, `base_sha`, `target_paths`), `conflict` (`paths`), `empty` or `unsupported` | K4 to K8 |
| `rollback_abandon_requested` | Observation | Tracker: person, the `RollbackRef` of the rollback | K22, K23, K24 |

`project_step_requested` gains the step `revert` with a rollback as subject; `answer`,
`unblock_requested` and `stop_requested` may name a rollback question or a rollback, with the
meanings they have for an issue: `stop_requested` stops, `unblock_requested` resumes (D2, #370,
decided by the maintainer on 2026-11-28; the word "stops", #370, decided by the maintainer on
2026-11-29).

New event kinds, owned by this specification, version 1:

| Kind | Fields |
| --- | --- |
| `rollback_decided` | `target` (`{kind, event, pull_request, merge_commit, issue, task}`; `issue` and `task` when the merge closed a planned issue), `trigger` (`person` or `post_merge_check`), `by` (handle, for `person`), `check` (`{name, commit, run_attempts}`, for `post_merge_check`), `reason` (optional, the text of the request), `dependents` (`{held, not_ready, done}`: issue numbers and task identifiers, sorted), `kept_effects` (values of section Limits, in the order of its table) |
| `rollback_blocked` | `rollback`, `reason`, `cause` (for `stopped_by_policy`: the reason whose question was waived), `gate` (absent for `executor_failure` and `stopped_by_person`) |
| `rollback_unblocked` | `rollback`, `removed` (the reasons removed by the input, in code point order), `held` (the reasons held at the end of the input, in code point order), `resumed_at` (`rollback_state`); the last event of every input that removes a hold (R19) |
| `rollback_completed` | `rollback`, `outcome` (`merged` or `empty`), `merge_commit` (for `merged`) |
| `rollback_abandoned` | `rollback`, `reason` (`pull_request_closed`, `abandoned_by_person`, `merge_rejected`, `revert_unsupported`) |
| `default_branch_checks_completed` | `commit`, `parent`, `suite`, `run_attempt`, `checks` |
| `default_branch_checks_requested` | `commit` (`default_branch_head`, or for `timed_out` also a suspected commit), `checks` (names, in code point order), `cause` (`head_changed`, `check_added`, `run_cancelled` or `timed_out`) (R38, R39) |

Each kind is registered in the catalogue of SPEC-0003, whose 58 kinds become 65. Under SPEC-0003
R61 this is a new version of the released contract of the area `events`, although the change only
adds kinds; in a ledger the first of these kinds is preceded by `min_engine_version_raised`
(SPEC-0003 R53) (S12, decided by the maintainer on 2026-11-28).

### Errors

| Requirement or row | Code | Reason | Severity | `expected` |
| --- | --- | --- | --- | --- |
| R1 | `rollback_target_invalid` | `enum` | recorded (`input_ignored`) | `merge` |
| R1 | `rollback_target_unknown` | `missing` | recorded (`input_ignored`) | None |
| R6 | `rollback_exists` | `conflict` | recorded (`input_ignored`) | None; `found`: the existing `RollbackRef` |
| R7 | `rollback_of_rollback` | `conflict` | recorded (`input_ignored`) | None; `found`: the rollback the pull request belongs to |
| R10, K3 | `rollback_on_hold` | `state` | refusal | None |
| R18, K24 | `rollback_unknown` | `missing` | recorded (`input_ignored`) | None; `found`: the `RollbackRef` named. Checked after `actor_not_authorised` (third counter-review, finding 9) |
| R18, K15, K16 | `rollback_attempts_exhausted` | `range` | recorded (`input_ignored`) | For the answer `retry` (K15): `abandon`, the one option accepted; for `unblock_requested` (K16): none. `found`: the revert attempts made, an integer. One meaning: a person asks for one more revert attempt at the limit of `limits.attempts` (second counter-review, finding 5) |
| R24 | `dependency_rolled_back` | `state` | readiness | None; `found`: the rolled-back task |
| R2, K1, K12, K15 to K17, K22 to K24 | `actor_not_authorised` | Defined by SPEC-0002 | recorded | |
| R10, K3 | `dispatch_open`, `project_step_not_applicable` | Defined by SPEC-0002 | refusal | |
| K11 | `head_unchanged` | Defined by SPEC-0002 | recorded | |
| K15 | `option_unknown` | Defined by SPEC-0002 | recorded | `retry`, `abandon` |
| K21, K23 | `no_effect` | Defined by SPEC-0002 | recorded | |

Reconciliation codes added to the table Reconciliation codes of SPEC-0002:

| `reconciliation_code` | Recorded by | Inconsistency |
| --- | --- | --- |
| `rolled_back` | R20, K6 | A merged task, or a merge without a planned issue, was rolled back; the follow-up is a reconciliation proposal (SPEC-0007) |
| `regression_suspected` | R28 | A required check failed at the merge commit of a planned issue after passing at its first parent; one re-run confirms or clears it |
| `regression_not_reverted` | R29, R30 | A required check failed at a merge commit after passing at its first parent, and the engine may not roll that merge back; `detail` holds the first condition of `rollback_eligible` that fails, a value of the closed enum `rollback_ineligibility`: `not_a_merge`, `not_planned_issue`, `revert_pull_request` or `rollback_decided` (R29, R30) |
| `regression_unconfirmed` | R29 | A failure suspected at a merge commit was neither confirmed nor cleared, because the confirming run was cancelled; no rollback is decided (Q19) |
| `regression_unattributed` | R30 | A required check failed at a commit of the default branch, and no run at its first parent is kept |
| `default_branch_checks_overdue` | R39 | The required checks of the default branch did not complete within twice `limits.checks_wait_minutes`, after one request with `timed_out`; the merges of the loop stay withheld and the run ends with its report |

`merged_after_end` (SPEC-0002 P13, I36) is also recorded by K20 for a pull request of a revert
branch of a terminal rollback. `reconciliation_required.subject` accepts a pull request number or
a commit for these codes.

### Questions

| Category | Raised by | Answer | Waived resolution |
| --- | --- | --- | --- |
| `rollback_blocked` | Engine (K4, K5, K9, K10, K11, R19); the holds `executor_failure` of K8 and `stopped_by_person` of K17 have no question and are removed by K16, as SPEC-0002 does for an issue | `retry` or `abandon` | `stop`: the hold `stopped_by_policy` in place of the reason, as SPEC-0002 R62 for `repeated_failure`; a person acts with `unblock_requested` or `rollback_abandon_requested` (K16, K22); a critical waiver, notified to the approvers (Q10, Q18; ADR 0032 D1, D4) |

## Interfaces
- Inputs: `rollback_requested`, `rollback_abandon_requested` and
  `default_branch_checks_completed` (observations), `revert_result` (result), and the step
  `revert` of `project_step_requested`. New. No command starts a rollback. `rollback_requested`
  carries `target.kind` as a string validated by the core (R1). `stop_requested`,
  `unblock_requested` and `rollback_abandon_requested` accept a `RollbackRef` as subject and name
  the rollback, never its question; `answer` accepts the gate of a rollback question, whose subject
  is a `RollbackRef` (third counter-review, finding 10).
- Events: the seven kinds of section Events, new, in a new version of the catalogue (SPEC-0003 R61).
- Changed contracts of SPEC-0002 and SPEC-0003, each a new version where the contract is released
  (SPEC-0003 R61, ADR 0030): `gate_opened.subject`, `gate_waived.subject` and
  `step_started.subject` accept a `RollbackRef`; `step_started` gains `branch` (for `revert`) and
  `step` gains `revert`; `step_completed` gains the outcomes of `revert_result`; `gate_opened`
  gains `person_gate` (R26); `gate_withdrawn.reason` gains `dependency_rolled_back`,
  `rollback_ended`, `revert_not_pure` (R13) and `rollback_retried` (R18); `rollback_blocked`
  carries `cause` for `stopped_by_policy`; `reconciliation_required.subject` accepts a pull request number or a commit,
  and its `detail` holds a value of `rollback_ineligibility` for `regression_not_reverted`;
  `pull_request_checks_completed` gains the member `branch`, the head branch of the pull request
  (SPEC-0003, a contract change: an additive member, in a new version of its released contract
  under SPEC-0003 R61; second counter-review, finding 3);
  the enums `reconciliation_code`, `hold_reason`, `question_category` (`rollback_blocked`),
  `action_kind` (`revert`, `close_pull_request`), `stop_reason` (by reference) and the readiness
  codes gain values; the action `cancel` and `cancelled_dispatches` accept a dispatch of a
  rollback (R18).
- New enums `rollback_state` and `rollback_ineligibility` and value type `RollbackRef` in
  `wayloop-schemas`; the core functions `decide`, `apply`, `next_steps` of SPEC-0002 gain the rows
  K1 to K24, and `due_events` the deadlines of R39 and R40; no new function.
- `wayloop status` and `wayloop next` (SPEC-0004) report rollbacks, their state, holds and actions,
  and the merges of the rollback index with their pull request numbers; additive output members.
- Error codes of section Errors, as constants of `Code`. New.
- Configuration: no new key. R39 and R40 read the limit `limits.checks_wait_minutes` of
  SPEC-0002, added by #389 with its member of the limits recorded by `limits_set` (section
  Limits). D1 removed the rollback window and its key (#370, decided by the
  maintainer on 2026-11-29).

## Dependencies
- ADR 0032 D7, as amended on 2026-11-28 (#370): rollback is a required capability; version 1 is
  the rollback of a merge; the profiles `critical` and `delegated` are enabled only under R37.
- SPEC-0002, amendments made in the pull request that approves this specification:
  - R39 of SPEC-0002: as amended by #376, it already requires the approved or waived merge gate,
    `required_checks_green` and no hold on the issue (B6 of this specification, decided by the
    maintainer on 2026-11-28); the one condition added is `default_branch_settled`, and otherwise
    the stop reason `default_branch_checks_pending` is reported (R38; Q17, #370, decided by the
    maintainer on 2026-11-29; Q19) (third counter-review, findings 14 and 15; second critic pass,
    nit 5).
  - R38 of SPEC-0002, as amended by #389: the deadline rule of the wait for the checks of a pull
    request (the stop reason `awaiting_checks`), with the limit `limits.checks_wait_minutes`, which
    R40 applies to a revert pull request and R39 to the default branch; that rule also starts the
    wait anew at each `run_started`, as R39 does (#370, decided by the maintainer on 2026-11-29;
    second critic pass, B2 and B3).
  - R88, as amended by #376: it releases the checkout of a dependent held by R24 in the input of K1
    or K2, as the last events of that input (second critic pass, B1); this specification adds no
    rule to it.
  - G5: a merge gate is withdrawn from `pending`, or from `resolved` with `approved`, with the
    reason `dependency_rolled_back` (R24).
  - Section Named conditions: `merge_bypassed`, cited by R34, I18 and I24 in place of their own
    wording; `revert_mergeable`, `default_branch_settled` and `rollback_eligible`.
  - Section Stop reasons: `default_branch_checks_pending`; the value `stopped_by_policy` of
    `hold_reason` is used also by rollbacks, with the meaning of R62 (Q18).
  - Tables Holds, Ready work and lanes (condition and item of the order), Reconciliation codes,
    Stop reasons, Events and Errors: the rows of this specification; the table Inputs: the
    observation `rollback_abandon_requested`, and `unblock_requested` and `stop_requested` naming a
    rollback.
  - R54: the rows K1 to K24 join the constant transition table; P13 is selected after K13 and
    applied by K20; the explorer of AC86 is extended for AC33.
  - Section Limits and budgets: no row added; the row `limits.checks_wait_minutes` of #389, with
    its default and minimum (Q20), bounds also the waits of R39 and R40; section Ready work and
    lanes, Order: `due_events` returns the
    events of R39, then those of R40 by `RollbackRef` in code point order, after those of the
    sessions and those of SPEC-0002 R38 for issues; item 0: the `cancel` of a rollback after those of issues (R33).
  - R75, R77 and R42, as amended by #376: R75 applies to the dispatches of a rollback (R18,
    `cancelled_dispatches` of a rollback), and the pause of the loop stops the actions of
    rollbacks other than `cancel` (R33); this specification adds no rule to R77 and R42
    (#370, decided by the maintainer on 2026-11-29).
  - R52, R53 and R65, as written in #372: the constant `ENABLED_AUTONOMY_PROFILES` refuses the
    profiles `critical` and `delegated` with `policy_waiver_not_allowed` until R37 holds, and
    meanwhile the default profile of `wayloop init` is `supervised` (SPEC-0002 R53; ADR 0032 D2 as
    amended, D7). This specification adds no rule to them.
- SPEC-0003: event catalogue (new version, R61, with the seven kinds of section Events), contracts of the ledger,
  `min_engine_version_raised`, append-only rule (R1); and the member `branch` of
  `pull_request_checks_completed`, the head branch of the pull request, an additive member in a
  new version of that released contract (R61), so that R23 selects a check run of a revert branch
  by its branch (second counter-review, finding 3). SPEC-0002 may keep selecting the check runs of
  an issue by pull request number.
- SPEC-0001: the exemption of `revert-<n>-<anything>` branches and the header type `revert`
  (R11, AC16, AC19); no amendment.
- SPEC-0021 and the amendments of ADR 0032: profile, overrides, floor and security-sensitive
  paths; the question category `rollback_blocked` takes the class of `repeated_failure` in the
  table of ADR 0032 D1 (Q10).
- SPEC-0005: the tracker form of `rollback_requested` and of `default_branch_checks_completed`
  with `run_attempt` in the form `<run_id>.<attempt>`; the tracker form of
  `rollback_abandon_requested`; the member `branch` of `pull_request_checks_completed`; the re-run
  of a check at a commit (R28); starting a run of named checks at a commit unless one is queued or
  in progress (R38); closing a pull request (R22).
- SPEC-0006: the runtime of the step `revert` (R11), the re-run of R28, the run requested by each
  `default_branch_checks_requested` (R38), with the cause `timed_out` also over a run queued or in
  progress (R39), the end of the run with its report at `default_branch_checks_overdue` (R39,
  #395), the acknowledgement of a cancelled `revert` dispatch by its `executor_call_recorded`
  (R18, Q21), which the runtime records for every `revert` dispatch with zero tokens, the
  action `close_pull_request` (R22); and an obligation on the action `merge`: the runtime merges every
  pull request with squash, one commit per pull request, for issues and rollbacks alike, so that
  every merge made by the loop is revertible by one commit and its merge commit has the default
  branch as its first parent (D3, #370, decided by the maintainer on 2026-11-28).
- SPEC-0007: the reconciliation of `rolled_back`, whose proposal names the rolled-back task (R26);
  the notification of held rollbacks, of critical waivers of `rollback_blocked`, and of the codes
  `regression_suspected`, `regression_not_reverted`, `regression_unconfirmed` and
  `regression_unattributed`, of a merge withheld by R38 after a requested run was cancelled, and
  of `default_branch_checks_overdue` (R39).
- Release readiness (`.agents/skills/release/SKILL.md`): the check of R37, added by a task of the
  plan of this specification.

## Decisions
Questions answered by the maintainer on 2026-11-28 and 2026-11-29 (#370), each with the option
taken, two questions of the third counter-review first decided by the orchestrator by the
maintainer's criterion and confirmed by the maintainer on 2026-11-29 (Q18, Q19), the decisions
of 2026-11-29 on the deadline of the wait and the alignment with #376 (D4, D5), the values of its
limit (Q20), and Q21 of the second critic pass, decided by the maintainer on 2026-11-29 as the
critic recommended; the
questions on the rollback of statuses, plan changes and configurations (Q6 to Q9 of the first
draft) left with the targets they concerned, and Q16 of the second draft (the values of a rollback
window) left with the window (D1).

- [x] **D1. Is there a rollback window?** No. `limits.rollback_window` and its code are removed;
  every merge stays in the rollback index, and the state grows linearly with the merges, a known
  limit (S10; R8, section Limits) (#370, decided by the maintainer on 2026-11-28).
- [x] **D2. What do `stop_requested` and `unblock_requested` mean on a rollback?** What they mean
  on an issue: `stop_requested` stops with the hold `stopped_by_person`, `unblock_requested`
  resumes; abandoning is the answer `abandon` or the input `rollback_abandon_requested`; an
  abandoned rollback is never repeated by the engine, a stopped one is not abandoned (R18, R19,
  R29, K16, K17, K22, K23) (#370, decided by the maintainer on 2026-11-28; "stops" in place of
  "pauses", D5).
- [x] **D3. How does the engine merge?** With squash, one commit per pull request, an obligation
  on the action `merge` of SPEC-0006; the outcome `unsupported` remains only for merges that a
  person made outside the loop (R11, section Dependencies) (#370, decided by the maintainer on
  2026-11-28).
- [x] **D4. Is the wait for the checks of the default branch bounded?** Yes: the loop runs to its
  end and no wait is unbounded. A limit `limits.checks_wait_minutes`, with a default and
  a declared minimum (Q20), read by `due_events`; at the first deadline one more request of the runs
  with the cause `timed_out`; at the second the stop stays, the merge is never unblocked by
  default, `default_branch_checks_overdue` is recorded and the run ends with its report
  (SPEC-0006, #395) (R38, R39, section Limits, AC35) (#370, decided by the maintainer on
  2026-11-29; the values, Q20). The wait for the checks of a pull request, of an issue at
  `pull_request` and of a rollback in `awaiting_checks`, gets the same deadline rule and the same
  limit, held once by SPEC-0002 R38 as amended by #389 and applied to a revert pull request by
  R40: one rule, one limit, so that no wait for checks of the loop is without a deadline; and each
  `run_started` starts a wait anew, so that a run started after an overdue wait gets its own
  request and closure (R39, R40, AC35, AC37) (#370, decided by the maintainer on 2026-11-29;
  second critic pass, B2 and B3).
- [x] **D5. How does a rollback follow the checklists and stops of #376?** A stop of a rollback
  closes its open `revert` dispatch under SPEC-0002 R75 and proposes `cancel` (R18, K17); R25
  applies the row I16 or I17 of SPEC-0002, or I54, so that the checklist constraint of R70
  holds; the pause of the loop (SPEC-0002 R77) also stops rollbacks (R33); a rollback held by a
  person is "stopped", and "paused" names only the pause of the loop (#370, decided by the
  maintainer on 2026-11-29).

- [x] **Q1. How does the revert of a merge run?** (a) A rollback cycle of its own: an engine step `revert` without a model, the required checks of the revert pull request and the purity check of R13, no local `verify` and no agent review, because a mechanical revert adds no new code (#370, decided by the maintainer on 2026-11-28).
- [x] **Q2. Which merge gate does a revert pull request pass?** (a) The merge gate of its tier under the profile, overrides and floor, as any merge (R16) (#370, decided by the maintainer on 2026-11-28).
- [x] **Q3. When does the engine roll back on its own?** (a) In every profile, only on a required check of the default branch, confirmed by a second run (R28, R29), for a merge of a planned issue, never for a revert; no other regression signal (#370, decided by the maintainer on 2026-11-28).
- [x] **Q4. What happens to work that depends on a reverted task?** (a) Claimed dependents are held, a dependent at `merge` goes back to `pull_request`, unclaimed ones are not ready, done ones are listed and not reverted, and reconciliation proposes the follow-up (R24, R25). Dependence is read from direct entries of `depends_on` only; work that shares files without a declared dependency is caught by the revert checks or a conflict, which is a stated limit (#370, decided by the maintainer on 2026-11-28).
- [x] **Q5. May a person roll back a merge that the loop did not make?** (a) Yes, for every merge of a pull request into the default branch recorded in the ledger (P13 included); pushes are not a target; the engine trigger covers only merges of planned issues (#370, decided by the maintainer on 2026-11-28).
- [x] **Q10. What is the class of the question `rollback_blocked` in the profiles, and its waived resolution?** (a) A person gate under `supervised` and `critical`, waived under `delegated` with the resolution `stop`, as `repeated_failure`; the waiver is critical and is notified (R18) (#370, decided by the maintainer on 2026-11-28).
- [x] **Q11. Do rollbacks take workers and lanes, and in which order are their actions?** (a) No worker and no lane; their actions follow the `merge` actions of issues and precede the project actions and claims (R33) (#370, decided by the maintainer on 2026-11-28).
- [x] **Q12. What ends a rollback without a merge?** (a) The close of its revert pull request, an answer `abandon`, an abandonment request (a `stop_requested` in the first draft; `rollback_abandon_requested` since D2), the rejection of its merge gate, or a revert that cannot be made, each final; a person may start a new rollback of the same target, with new branches (R10, R21), and the engine never does (R29) (#370, decided by the maintainer on 2026-11-28).
- [x] **Q13. May the merge of a released commit be rolled back?** (a) Yes, on the default branch only; `kept_effects` lists `external_side_effects` (#370, decided by the maintainer on 2026-11-28).
- [x] **Q14. Which commit scope does this specification use?** (a) `state` (#370, decided by the maintainer on 2026-11-28).
- [x] **Q15. What does "rollback delivered" mean for enabling the profiles?** (a) The core rules, contracts and fixture tests of this specification in M1; the profiles `critical` and `delegated` stay refused until the runtime and tracker parts are delivered, and release readiness checks it (R37) (#370, decided by the maintainer on 2026-11-28).
- [x] **Q17. Should the engine propose no merge while the head of the default branch has no completed run of the required checks?** (a) No restriction, as written: the engine merges as soon as an issue or a rollback allows it. (b) The engine proposes no action `merge`, of an issue or a rollback, while a required check of the recorded policy has no completed run (`success`, `failure` or `timed_out`; `cancelled` does not count) at the head of the default branch, and reports the stop reason `default_branch_checks_pending`; a merge done by a person outside the loop is not prevented. (c) As (b), as an option of the policy that the project switches on. Trade-off: (b) makes every merge of the loop land on a head whose checks completed, so that R28 finds a kept run at its first parent and the engine trigger attributes the failure instead of recording `regression_unattributed`; and since no newer merge starts a run while one is pending, runs are no longer cancelled by the next merge. The cost is speed: merges of the loop are serialised on the duration of the checks of the default branch, and a run that never completes stops every merge until a person acts. (a) keeps the loop fast and leaves attribution to chance under frequent merges (section Limits). (c) adds a configuration key and a direction to decide. Decided: (b), as recommended: R38, `default_branch_settled`, the stop reason `default_branch_checks_pending` and the amendment of SPEC-0002 R39 (#370, decided by the maintainer on 2026-11-29).
- [x] **Q18. What hold does a waived question `rollback_blocked` leave?** The hold `stopped_by_policy`, as SPEC-0002 R62 and Q25 for a waived `repeated_failure`: one name and one form for a waived stop across the system; the reason whose question was waived is the `cause` in `rollback_blocked`; an approver removes the hold with `unblock_requested`, with the effect of the answer `retry`; and a rollback holds at most one hold with a question gate, never together with `stopped_by_policy` (R18, section Rollback cycle, invariants) (the critic's Q16 of the third counter-review; #370, decided by the maintainer on 2026-11-29).
- [x] **Q19. May the loop merge while a confirming re-run is pending?** No: while a required check has a suspected commit, `default_branch_settled` does not hold and R38 withholds every merge of the loop, so that a regression is never left unconfirmed under later merges; a confirming run that is cancelled ends the suspicion with `regression_unconfirmed`, so that the wait always ends (R29, R38) (the critic's Q17 of the third counter-review; #370, decided by the maintainer on 2026-11-29). Since D4, the wait is also bounded by the deadlines of R39.
- [x] **Q20. What are the default and the minimum of `limits.checks_wait_minutes`?** Default 60 minutes, the order of a full run of the required checks with a margin; minimum 1, as `limits.lease_minutes`. The values are held once, in the row of the limit in the table Limits and budgets of SPEC-0002 (#389), and bound every wait for checks: of a pull request (SPEC-0002 R38 as amended by #389), of the default branch (R39) and of a revert pull request (R40); this specification refers to that row and does not restate them (section Limits, AC35, AC37) (#370, decided by the maintainer on 2026-11-29).
- [x] **Q21. How does the runtime acknowledge a cancelled `revert` dispatch?** SPEC-0002 R75 removes an entry of `cancelled_dispatches` at the `executor_call_recorded` caused by the dispatch or at the `session_ended` of its session; a rollback has no session, and the step `revert` runs no model (R10). Decided: the runtime records for every `revert` dispatch an executor call record with zero tokens, which charges no budget and, for a cancelled dispatch, is the acknowledgement that R75 names; R75 is reused as it is and no event kind is added (R18, AC36, section Dependencies, SPEC-0006) (the critic's recommendation, second critic pass; #370, decided by the maintainer on 2026-11-29).

## Open questions
None. Every question of this specification is answered and recorded in section Decisions; the
status stays Draft until the maintainer approves it.
