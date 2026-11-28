# SPEC-0002: State machine of the project and of the issue cycle

| | |
| --- | --- |
| Status | Approved |
| Milestone | M1 · Engine core |
| Owner | @salvo8519 |
| Related | #11, #48, #49, #58, #161, #162, #228, #309, #347, #356, #369, #370, #372; ADR 0002, 0003, 0006, 0007, 0008, 0009, 0010, 0011, 0012, 0013, 0026, 0028, 0029 (superseded), 0030, 0032; SPEC-0001, SPEC-0003, SPEC-0004, SPEC-0005, SPEC-0006, SPEC-0007, SPEC-0008, SPEC-0009, SPEC-0013, SPEC-0021 |
| Commit scope | state |
| History | Reopened on 2026-11-25 for the counter-review; approved by the maintainer on 2026-11-28 after six counter-review checks (#351), by the merge of this change (Q14). Amended on 2026-11-28 for ADR 0032, configurable autonomy profiles (#372); the counter-review of the amendment was applied and its questions Q24 to Q33 answered by the maintainer on 2026-11-28, with Q34 found and answered the same day; the review of #375 applied on 2026-11-29 with Q35 to Q38 decided |

## Problem
The engine decides every step of the loop. Without an explicit state machine the decision moves into prompts, where it cannot be tested, replayed or audited. Maintainers need the loop to stop exactly at the gates they own; agents need the engine to tell them the next allowed step; parallel workers need a single, deterministic answer to the question "what is ready".

## Scope
**In scope:** The state of a project (its phase), of a gate, of a session and of the issue cycle of a planned task. The pure functions of the core: `decide`, `apply`, `due_events`, `next_steps` and `genesis`. Every transition with its input, guard, actor and recorded events, as one table kept as data in the core. The approval states, the autonomy profiles that decide which of them are person gates, their floor and the record of a waiver (ADR 0032, which supersedes ADR 0029). Holds (the `blocked` state): how one is entered and left. The configuration that the state depends on (approvers, limits, budgets, policy, plan) and how it enters the state. Limits on turns, attempts, executor retries, leases and token budgets, and the rule for repeated failure. Ready work for parallel lanes (ADR 0006, ADR 0013). Stale revisions (ADR 0009 C6, as amended) and stale dispatches. The inputs the machine decides and the payloads of the event kinds it owns; the catalogue of every kind is in SPEC-0003. The engine-taken transitions of artifact statuses listed in SPEC-0001. The trace format of the scenarios of `examples/` and their runner.

**Out of scope:** The event envelope, the hash chain, persistence, replay mechanics and the payloads of the kinds owned by SPEC-0003. Execution of steps, worktrees and the worker pool (SPEC-0006). Executors, briefs and result schemas of each step (SPEC-0008). The tracker mapping of labels, approvals, answers and person requests, and the normalisation of handles (SPEC-0005, SPEC-0007). The content of gates and questions (SPEC-0007, SPEC-0012). Generation of plan items (SPEC-0013). Artifact fields and the allowed status transitions themselves (SPEC-0001). Transitions of change deltas (SPEC-0009). Policy rules as data and their evaluation on a pull request (SPEC-0021).

## User stories
- As a maintainer, I want the loop to stop exactly at the gates that the autonomy profile of my project keeps, and at the floor that no profile waives, so that I choose how much the loop does alone and nothing irreversible happens without me.
- As a maintainer, I want every step taken under a waiver recorded as a waiver, with the policy revision and its approver, so that the ledger never shows an approval I did not give.
- As a maintainer, I want every stop to carry its reason, so that I know in one read what the loop needs from me.
- As a maintainer, I want only the people I listed to approve, and every widening of limits or policy to pass through them, so that an agent cannot give itself more room.
- As an agent, I want the engine to tell me the next allowed step, so that I never decide the process myself.
- As a runtime, I want the list of ready work in a fixed order, so that parallel workers never take the same issue or the same lane.

## Requirements (EARS)
Requirement numbers are identities, not an order (SPEC-0001 R20). R8 to R11 and AC4 to AC7 were
merged on `main` by #309 and are cited by SPEC-0006 R11, so they keep their numbers; their
risk levels high, medium and low are written with the names of the tiers (Q10). The
requirements and criteria of this draft that held the same numbers took the next free ones:

| Earlier draft of this pull request | Now |
| --- | --- |
| R8, R9, R10, R11 (configuration gate, account of the runtime, project phase, council and plan) | R45, R46, R47, R48 |
| AC4, AC5, AC6, AC7 (one-pass refusal, input class, recorded limits, replay and causes) | AC44, AC45, AC46, AC47 |

The amendments of 2026-11-25 answer the counter-review of SPEC-0002 and SPEC-0003; each one
names its item. R54 to R59 and AC54 to AC81 are new. The amendments of the second
counter-review, of the same day, name their item as "second counter-review Bn", "Sn" or "Nn";
they add the rows I51 and S6 and the function `genesis`, and no requirement number.

The amendments of 2026-11-28 apply ADR 0032 (#372): they change R12 to R14, R17, R25, R44 to
R46, R52 and R53, AC8, AC13, AC17, AC52, AC53 and AC86, and add R60 to R67 and AC87 to AC97. A
rule decided by the ADR cites "(#372, ADR 0032, decided by the maintainer on 2026-11-28)". The
rules that the ADR left open (Q24 to Q33) and the findings of the counter-review of #372 (Bn for
a blocking finding, "point n" for the others) were decided by the maintainer on 2026-11-28 and
cite "(#372, decided by the maintainer on 2026-11-28)" with the question or the finding. The
review of the pull request of the amendment (#375) on 2026-11-29 is cited as "review of #375,
item n" or "review of #375, Q-A" to "Q-D", with "(#372, decided by the maintainer on
2026-11-29)"; its questions are recorded as Q35 to Q38.

- **R1**: THE ENGINE SHALL decide every input with a function `decide(state, input, at)` that returns either the events to record, each finished with its `seq`, `prev_hash`, `recorded_at` and `hash` (SPEC-0003 R58) from the last event `(seq, hash)` that the state holds, or a refusal, and SHALL change the state only with a function `apply(state, event)` of one recorded event; neither function SHALL read a clock, a file, the network, the environment or a random source (decided by the maintainer on 2026-11-25, counter-review item 1).
- **R2**: THE ENGINE SHALL rebuild the state only by applying the recorded events in ledger order to the initial state, and SHALL never call `decide` during a replay.
- **R3**: THE ENGINE SHALL record in every event it emits for an input the cause of that input: `input_hash` for a command, `dispatch` for a result, `external_id` for an observation.
- **R4**: THE ENGINE SHALL accept each input only in the input class given by the table Inputs, refuse a result without `dispatch` or an observation without `external_id` with the code `input_class` and the reason `missing`, and refuse an input that carries a field its class forbids with the code `input_class` and the reason `unknown_field` (decided by the maintainer on 2026-11-25, counter-review item 64); a command without `expected_revision` is refused by the input schema of its command at the entry point (SPEC-0004 R14, code `command_input`), except the commands that section Revisions lists without one.
- **R5**: THE ENGINE SHALL return the events due by time only from a function `due_events(state, now)`, and the next steps (actions, ready work and stop reasons) only from a function `next_steps(state, integrity, free_workers)`, where `integrity` is the value the loader gives (section The functions of the core), both pure, with the outputs in the total order of section Ready work and lanes; `next_steps` SHALL take no time (decided by the maintainer on 2026-11-25, counter-review items 2 and 3).
- **R6**: IF a command fails one or more guards of its transition, THEN THE ENGINE SHALL refuse it with the codes of section Errors and record nothing, evaluating the guards in two levels: the input class and the state checks of the transition (`input_class`, `transition_not_allowed`, `step_mismatch`) stop the evaluation at the first failure; after them, every other guard is evaluated and every unmet one is reported in one pass, in the order of the Guard column. Only the `issue_state` named in the column From is a state check of level 1; a condition on the checkout, such as "checked out", is a guard of level 2 with its own code (`checkout_held`, `checkout_not_held`), so that it is reported in the same pass as the other guards (decided by the maintainer on 2026-11-25, second counter-review B2). A result or an observation that fails a guard follows the column "When it does not fit the state" of section Input classes (decided by the maintainer on 2026-11-25, counter-review items 4 and 6).
- **R7**: THE ENGINE SHALL apply the approvers, limits, budgets and policy recorded by the latest `limits_set` and `policy_set` events, never the configuration file read at the time of a decision.
- **R8**: WHERE the risk tier of an issue is `contract`, THE ENGINE SHALL run the review step as a panel of three verifiers, one per lens (SPEC-0003, Coverage and verification), none of which wrote or counter-reviewed the change, each instructed that a coverage unit is `uncovered` unless it can cite the code and the test that cover it, and SHALL allow one repetition of the panel per review step: one more dispatch of one lens when its verifier fails or its result is rejected, so that the panel costs at most four invocations (one repetition per review step: decided by the maintainer on 2026-11-25, counter-review item 43).
- **R9**: THE ENGINE SHALL compute the outcome of a panel from the votes alone: `covered` only when every lens votes `covered`; `needs_validation` when no lens votes `uncovered` and at least one votes `needs_validation`; `uncovered` otherwise. No model computes or reports the outcome.
- **R10**: IF a verifier returns a vote without a citation for each claim, THEN THE ENGINE SHALL count it as `uncovered` and record `downgrade` `uncited` in its `coverage_verdict` (SPEC-0003, Payloads).
- **R11**: WHERE the risk tier of an issue is `substantial`, THE ENGINE SHALL run the review step with one verifier on the `proof` lens under R9 and R10; WHERE it is `small`, THE ENGINE SHALL rely on the deterministic checks of the verify step alone, whatever the policy says.
- **R12**: WHEN a gate of kind `council_report` or `roadmap` is rejected, THE ENGINE SHALL move its subject to `superseded`, propose no new `run_council` or `generate_plan` for that brief, and report the stop reason `rejected_awaiting_input` until an approver requests a new run or the brief is superseded. A rejection is always the act of a recorded approver, since a waived gate is never rejected, and the stop `rejected_awaiting_input` waits for a person under every autonomy profile and every override (#372, ADR 0032, decided by the maintainer on 2026-11-28).
- **R13**: WHEN a subject reaches one of the approval states of section Gates and approval states and its gate class is in the effective set of person gates (R60), THE ENGINE SHALL open a gate, record `gate_opened`, and propose no action that passes the gate while it is pending; WHEN its gate class is not in that set, R17 applies instead (#372, ADR 0032, decided by the maintainer on 2026-11-28).
- **R14**: THE ENGINE SHALL resolve a gate only with an `approval_recorded` or `question_answered` whose actor is a recorded approver, and SHALL never resolve a gate itself: a gate class that the recorded policy waives is not opened and is recorded as `gate_waived` under R17 (#372, ADR 0032, decided by the maintainer on 2026-11-28); IF the actor is not a recorded approver, THEN THE ENGINE SHALL record `input_ignored` with the code `actor_not_authorised` and keep the gate pending.
- **R15**: IF an approval of a gate arrives while a subject guard of the gate does not hold, THEN THE ENGINE SHALL record `input_ignored` with the code of the unmet guard and keep the gate pending.
- **R16**: WHEN the subject of a pending gate is superseded, or the pull request of a merge gate gets a new head, fails a required check or is closed, THE ENGINE SHALL withdraw the gate and record `gate_withdrawn` with the reason (failed check: decided by the maintainer on 2026-11-25, counter-review item 30).
- **R17**: WHEN a subject reaches an approval state whose gate class is not in the effective set of person gates of the recorded policy (R60), and the subject guards of its kind hold (R15, table Approval states), THE ENGINE SHALL record `gate_waived` instead of opening the gate, with the gate class (the kind, the tier for `merge`, the category for `question`), the subject as `gate_opened` names it, the question as `gate_opened` carries it (for a question), the proposal (for `roadmap` and `roadmap_change`), the profile, the policy revision, the approver of that revision, the mark `critical` of R63 and, for a question, the resolution of R62; SHALL then apply the effect of `approved` of its kind, or for a question the effect of its resolution, as row G7 says; and SHALL never record the waiver as `approval_recorded`, `question_answered` or `gate_resolved` (#372, ADR 0032, decided by the maintainer on 2026-11-28; the `question` of `gate_waived`, #372 point 3, decided by the maintainer on 2026-11-28). WHEN a subject guard of the kind does not hold, or the origin or the limit of R67 is not met, THE ENGINE SHALL open the gate as a person gate (G1) (#372, Q32 and B1, decided by the maintainer on 2026-11-28). While the constant of R65 enables only `supervised`, the only gate class a policy waives is `merge` of the tier `small` (ADR 0029, as kept by ADR 0032 D7). The shapes of `waived_gates` and of `gate_waived` are those of #356, extended in section Autonomy profiles.
- **R18**: THE ENGINE SHALL change the issue-cycle state of a planned task only through a transition of the table Issue transitions; IF a command names a transition that the table does not allow from the current state, THEN THE ENGINE SHALL refuse it with the code `transition_not_allowed`, or `step_mismatch` when the requested step is not the current state; IF a result is of a kind or carries an outcome that the step of its dispatch does not accept, THEN THE ENGINE SHALL record `result_rejected` with the code `result_kind_mismatch` under R23, after the `executor_call_recorded` the result carries (decided by the maintainer on 2026-11-25, counter-review item 5).
- **R19**: THE ENGINE SHALL consider an issue ready only when every condition of the table Readiness holds, and SHALL report, for an issue that is not ready, every unmet condition with its code.
- **R20**: WHEN a claim of a ready issue is accepted, THE ENGINE SHALL record `checkout_acquired` with the holder, session, executor and the branch and worktree names it derives under section Names of a checkout, move an issue in state `open` to `claim`, keep the state of an issue that was claimed before, and record the artifact transitions of section Artifact transitions taken by the engine; the result of the step `claim` only confirms the names (decided by the maintainer on 2026-11-25, counter-review item 28).
- **R21**: WHEN a step of a checked-out issue is requested, THE ENGINE SHALL record `step_started` as the dispatch of the step and count one turn if an executor runs the step; IF a result cites a dispatch that is not the open dispatch of its subject, THEN THE ENGINE SHALL refuse it with the code `dispatch_stale` and record only the `executor_call_recorded` the result carries and, when that call makes the provider tokens of a scope reach its budget, the `budget_exhausted` of R29 (decided by the maintainer on 2026-11-25, counter-review item 58).
- **R22**: WHEN `due_events` finds a session whose lease has ended under the rule of SPEC-0003 R46, THE ENGINE SHALL return the events of SPEC-0003 R11 and R43 for that session, keep the issue-cycle state and holds of each of its issues, close their open dispatches, and move each of their tasks in `implementing` back to `approved` only while `pull_request_step_completed` is false for the issue, that is while no `step_completed` of the step `pull_request` is recorded for it (decided by the maintainer on 2026-11-25, counter-review item 27; the condition decided by the maintainer on 2026-11-25, second counter-review B1, held in that field by second counter-review check N-S2, so that R22 never undoes R35 after a closed pull request clears the recorded one); a session that holds no checkout ends the same way, with `session_ended` `abandoned` only, `limits.lease_minutes` minutes after its latest event that extends a lease (decided by the maintainer on 2026-11-25, second counter-review B12).
- **R23**: IF a result does not validate against the schema of its step or fails a guard of its transition, or an executor fails or times out, THEN THE ENGINE SHALL record `result_rejected` or `step_retried`, close the dispatch and count one retry; WHEN a failure finds the retries of the step at their limit, THE ENGINE SHALL record `step_failed` and hold the issue with the reason `executor_failure`; THE ENGINE SHALL reset the retries and the repetition of the panel at every `step_completed` and when a hold `executor_failure` is removed (decided by the maintainer on 2026-11-25, counter-review item 43).
- **R24**: THE ENGINE SHALL complete the step `counter_review` only when every objection has a ruling or a question, the step `checklist` only when the checklist names every requirement cited by the task, and a dispatch of the step `review` only when it carries one vote of its lens for every coverage unit of the task (R49).
- **R25**: THE ENGINE SHALL compute the risk tier of an issue from the recorded policy, its area and the paths of `changed_paths` at the head that the decision names: `verified_head` for the skip of `review` and the verifiers of `review`, the recorded head (`pull_request.head_sha`) for the merge waiver; only for a decision that names no head, the skip of `counter_review`, the tier is the tier of the area (decided by the maintainer on 2026-11-25, second counter-review S1, limited by second counter-review check N-B1); WHERE that tier skips `counter_review` under the policy, or the tier is `small` (R11), SHALL skip `counter_review` or `review` and record the skip in `step_completed`; THE ENGINE SHALL decide the skip of `review` only while the changed paths at `verified_head` are recorded (decided by the maintainer on 2026-11-25, counter-review item 33), and the merge waiver only while the changed paths at the recorded head are recorded; without them, `review` runs and the merge gate is opened (decided by the maintainer on 2026-11-25, second counter-review check N-B1). The merge waiver of any tier, under any profile, reads the same changed paths at the recorded head, both for the tier and for the security-sensitive paths of R66 (#372, ADR 0032, decided by the maintainer on 2026-11-28).
- **R26**: WHEN a verification fails, a required check of the pull request fails, the tally of a review gives a unit `uncovered`, or the merge gate is rejected, and neither limit of R27 is reached, THE ENGINE SHALL record `attempt_failed` with its source, the failure note and the failing checks, increase the attempt number by one, and move the issue to `build` (review and merge rejection: decided by the maintainer on 2026-11-25, counter-review item 44).
- **R27**: WHEN a failure leaves one check failed on at least `limits.same_failure` consecutive attempts, or the failed attempt number is at least `limits.attempts`, THE ENGINE SHALL record `attempt_failed`, open a question of category `repeated_failure` with the options `retry` and `stop`, and hold the issue instead of starting another attempt; a check is counted by its name, whether it ran in `verify` or as a required check, a success of the check resets its count to 0, and a run that does not report the check leaves its count unchanged (decided by the maintainer on 2026-11-25, counter-review items 13 and 45).
- **R28**: WHEN an executor step of an issue is requested and the turns of the issue are at least `limits.turns_per_issue`, THE ENGINE SHALL hold the issue with the reason `turn_limit` instead of starting the step, except a dispatch of `review` covered by the verification reserve (decided by the maintainer on 2026-11-25, counter-review item 55), and except a request of `review` for a task with no coverage unit, which I46 holds with its question instead (final check, decided by the maintainer on 2026-11-25); WHEN a `limits_set` sets the limit above the turns, THE ENGINE SHALL remove that hold.
- **R29**: WHEN an `executor_call_recorded` makes the provider tokens recorded in a budget scope reach its budget, or WHEN a `limits_set` sets a budget at or below the provider tokens recorded in a scope, THE ENGINE SHALL record `budget_exhausted` once, at that event (for a `limits_set`, right after it, with the same cause; decided by the maintainer on 2026-11-25, second counter-review S8), propose no new step in that scope except a dispatch of `review` covered by the verification reserve (section Limits and budgets, Units), and still accept the results of steps already started; WHEN a `limits_set` raises the budget above the recorded provider tokens, THE ENGINE SHALL record `budget_restored`. Each sprint identifier and each milestone identifier has its own budget, and the provider tokens of a call are charged to the scopes of its issue when the call is recorded (decided by the maintainer on 2026-11-25, counter-review items 58 and 59).
- **R30**: WHEN an issue enters a hold, THE ENGINE SHALL set the issue-cycle state given by the row of the table Issue transitions, add to its holds the entry `{reason, gate}`, with no target stored (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability), record `issue_blocked` with the reason, and propose no new dispatch for the issue while a hold remains; a hold blocks only new dispatches, and the result of a dispatch already open is decided as usual (decided by the maintainer on 2026-11-25, counter-review items 37 and 38).
- **R31**: THE ENGINE SHALL remove a hold only with the input that the table Holds lists for its reason, from a recorded approver where the table says so, and apply the effects on counters of that removal only when the hold is removed; an `unblock_requested` that names a reason removes the hold of that reason, and one that names none removes every hold that the table lets a person remove; WHEN a hold is removed, THE ENGINE SHALL compute its target from the input that removes it and the state the issue is in at that moment, under the table Holds, and move the issue to that target at once, also while other holds remain, with one exception: the move of R49 to `pull_request` for a task with no coverage unit applies only at the removal of the last hold (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability); a removal without a target, and a removal by a withdrawal with `review_left`, leaves the state that the row of the input sets (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability); WHEN the last hold of an issue is removed, and only then, THE ENGINE SHALL record `issue_unblocked` with `resumed_at` the state the issue is then in (decided by the maintainer on 2026-11-25, counter-review item 36; the target computed at removal, final check 2), as the last event of the input, after the rows it chains and the shared move of I39, so that `resumed_at` is the final state (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability), after moving it to `pull_request` while `no_unit_acknowledged` is set (R49; decided by the maintainer on 2026-11-25, second counter-review check N-S2).
- **R32**: THE ENGINE SHALL never refuse an observation for its state: IF an observation is not consistent with the state of a non-terminal issue, THEN THE ENGINE SHALL apply the fact transition of the table Issue transitions when one exists, and otherwise hold the issue with the reason `reconciliation_required`, recording the `reconciliation_code` of the table Reconciliation codes; IF the issue is `done` or `superseded`, THEN THE ENGINE SHALL record `reconciliation_required` and leave the issue unchanged (codes: decided by the maintainer on 2026-11-25, counter-review item 64).
- **R33**: WHEN an observation arrives whose `external_id` is already recorded, THE ENGINE SHALL leave the state unchanged and record nothing, before any other rule is evaluated.
- **R34**: THE ENGINE SHALL move an issue to `done` only on the observation `pull_request_merged` of its closing pull request; WHEN the merge gate was neither approved by a recorded approver nor waived under R17, or the merged head differs from the recorded head (I18, I24), THE ENGINE SHALL also record `gate_bypassed` and `reconciliation_required` (decided by the maintainer on 2026-11-25, final check 4; criterion: stability and maintainability).
- **R35**: WHEN the result of the step `pull_request` closes its dispatch, whether the step opened or updated the pull request, THE ENGINE SHALL release the checkout of the issue with the reason `awaiting_checks`, keep its task in `implementing` from then on, whatever later releases happen, and count the issue as occupying its lane from its first claim until it is `done` or `superseded` (decided by the maintainer on 2026-11-25, counter-review items 27 and 35; trigger and reason decided by the maintainer on 2026-11-25, Q15).
- **R36**: WHEN the pull request of an issue is closed without merge, THE ENGINE SHALL hold the issue with the reason `pull_request_closed`, clear its recorded pull request, withdraw its merge gate and release its checkout; WHEN the same pull request is reopened while that hold remains, THE ENGINE SHALL restore the pull request as it was recorded at the close, with its head, `heads`, `checks`, `seen_checks` and `head_pending`, then decide a reopen head other than the restored one as a `pull_request_synchronized` at that head (I26) (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability), remove the hold and move the issue to `pull_request` when it is at `pull_request` or `merge` at that moment, and otherwise leave it in the state it is in (R31; final check, decided by the maintainer on 2026-11-25; the state at removal, final check 2), and at `pull_request` with no open dispatch SHALL then apply the row that the recorded checks select, as I15, I22 and I44 do (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability); the merge gate opens or is waived only at `verified_head` (R38); WHEN a new pull request is recorded while that hold remains, THE ENGINE SHALL remove the hold with the closed pull request (I15, I39; the state `merge` (decided by the maintainer on 2026-11-25, final check 4; criterion: stability and maintainability)); WHEN an approver removes that hold with `unblock_requested`, THE ENGINE SHALL move the issue to `build` and close its open dispatch (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability).
- **R37**: WHEN an open pull request of an issue gets a head `h` for which `new_head(h)` holds (section Named conditions), a head already in `heads` included (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability), THE ENGINE SHALL record the head; at `merge`, withdraw the merge gate and return the issue to `pull_request`; at `build`, `verify` or `review`, change nothing else, except at `review` under I43; IF a check result names a head of the pull request that is not yet observed, THEN THE ENGINE SHALL record it and apply its conclusions when that head is observed; IF a check result or a review names a head `h` for which `stale_head(h)` holds, THEN THE ENGINE SHALL record `input_ignored` with the code `head_stale` and leave the issue unchanged (decided by the maintainer on 2026-11-25, counter-review items 29, 31 and 32), except that the conclusions of a check run are kept for that head in `seen_checks` (I23) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); IF a `pull_request_synchronized` names a head `h` for which `new_head(h)` does not hold, the recorded head, THEN THE ENGINE SHALL record `input_ignored` with the code `head_unchanged` and change nothing else (I21, I22, I39, I41, I43) (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning); IF a passing verification result names a head `h` for which `stale_head(h)` holds, or names the recorded head while `head_pending` is true (Q23) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability), or the result of the step `pull_request` names a head other than `verified_head` while `moved_after_verify` does not hold (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability), THEN THE ENGINE SHALL reject the result with the code `result_head_mismatch` under I28 or I29, so that its retries are bounded by `limits.executor_retries` and end in the hold `executor_failure` (I10, I44; decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability).
- **R38**: THE ENGINE SHALL record the conclusion of every required check at the head it ran on, treat `timed_out` as failed, ignore `cancelled`, and open or waive the merge gate only when `required_checks_green` and `at_verified_head` hold (section Named conditions), sending the issue back to `verify` when `required_checks_green` and `moved_after_verify` hold (I16, I17, I39; final check, decided by the maintainer on 2026-11-25; moved here from R36 as its one source, final check 2; the second condition named (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability)); WHILE an issue is at `pull_request` and `verified_head_unpublished` holds, THE ENGINE SHALL only record the conclusions of a check run at the recorded head, count no attempt and move the issue nowhere, until the `pull_request` step publishes `verified_head` (I20, I39, I51; decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability); WHERE the recorded policy lists no required check, THE ENGINE SHALL move the issue to `merge` once `at_verified_head` holds; WHILE an issue waits for required checks, THE ENGINE SHALL report the stop reason `awaiting_checks`, with no timeout in the core (decided by the maintainer on 2026-11-25, counter-review item 46).
- **R39**: THE ENGINE SHALL propose the action `merge` for an issue only while its merge gate is approved or waived and `required_checks_green` holds (section Named conditions) (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability).
- **R40**: WHEN the task of an issue is superseded, THE ENGINE SHALL move the issue to `superseded`, close its open dispatch, release its checkout, clear its holds and delete `closed_pull_request` (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability), withdraw its gates, and record `issue_superseded`; a later result of the closed dispatch is refused with `dispatch_stale` under R21 (decided by the maintainer on 2026-11-25, counter-review item 38).
- **R41**: IF a command carries an expected revision that is stale under the rule of section Revisions for the subject of the table Subjects of commands, THEN THE ENGINE SHALL refuse it with the code `revision_stale` and the current revision in `expected`; THE ENGINE SHALL evaluate the staleness and every guard under the lock of the writer, on the latest state.
- **R42**: THE ENGINE SHALL report, for the project and for every issue that cannot progress without a person, a check run or a new budget, its stop reasons from the enum `stop_reason`, with the gate, question, issue, scope or subject each one names (final check, decided by the maintainer on 2026-11-25), and WHILE the `integrity` given to `next_steps` is broken or regressed (SPEC-0003 R4, R49) SHALL propose no action and report only `ledger_broken` (decided by the maintainer on 2026-11-25, counter-review item 3).
- **R43**: THE ENGINE SHALL take the engine transitions of artifact statuses of SPEC-0001 only on the triggers listed in section Artifact transitions taken by the engine, and record each as `artifact_status_changed`, in the order that section gives.
- **R44**: THE ENGINE SHALL take the approvers only from the explicit list recorded by `wayloop init` and by later `limits_set` events, SHALL compare a handle with that list by exact spelling, the adapters giving every handle in lower case (SPEC-0005), SHALL refuse a list that holds one handle twice with the code `approver_duplicate`, and SHALL never treat as an approver a handle that is not listed or the account of the runtime recorded by `run_started` (decided by the maintainer on 2026-11-25, counter-review item 14 and section 3 of the counter-review); no autonomy profile and no override changes this rule, which is part of the floor of R61 (#372, ADR 0032, decided by the maintainer on 2026-11-28).
- **R45**: WHEN `run_start_requested` carries an effective configuration that differs from the recorded one, THE ENGINE SHALL record at once the changes that the table Direction of a configuration change lists as tightening, SHALL open one gate of kind `configuration` that holds only the keys and values that loosen, and SHALL withdraw every configuration gate still pending from an earlier run; WHEN a configuration gate is approved, THE ENGINE SHALL apply its keys on top of the configuration recorded at that time (decided by the maintainer on 2026-11-25, counter-review items 10, 11 and 12). A `limits_set` or `policy_set` that records a tightening at once keeps as `approved_by` the `approved_by` of the revision it narrows, never the account of the runtime, so that every waiver under it names the person who approved the wider revision (#372, B5, decided by the maintainer on 2026-11-28); that handle may name an approver removed by the same run, since it records who is accountable for the wider revision, not who may approve now (#372, decided by the maintainer on 2026-11-29, review of #375, item 14). A key whose change both tightens and loosens, such as a list that gains one entry and loses another, counts as loosening as a whole and goes to the gate whole (#372, decided by the maintainer on 2026-11-29, review of #375, item 9). WHEN the tightening changes, applied alone on the recorded configuration, give a policy that R52 refuses, THE ENGINE SHALL move the keys that cause the refusal into the gate of kind `configuration` together with the loosening keys, and record at once only the rest, so that no recorded revision is a policy that R52 refuses (#372, decided by the maintainer on 2026-11-29, review of #375, item 1). A member of the autonomy (`autonomy_profile`, `waived_gates`, `kept_gates`, `security_sensitive_paths`) or `limits.waived_roadmap_changes` that is absent from the effective configuration of a run is unchanged, never reset to a default: defaults apply only at `genesis` (R53) (#372, Q27 and B10, decided by the maintainer on 2026-11-28). A move to a wider autonomy profile, an entry added to `waived_gates`, an entry removed from `kept_gates` and a security-sensitive path removed loosen; the opposite changes tighten (table Direction of a configuration change). The gate of kind `configuration` is part of the floor (R61): no profile or override waives it, and while it is pending the recorded configuration stays in force and no other subject is stopped (R64) (#372, ADR 0032, decided by the maintainer on 2026-11-28).
- **R46**: THE ENGINE SHALL record `run_started` with the account of the runtime and, WHILE that account is a recorded approver, propose no action and report the stop reason `engine_account_is_approver`; WHILE no `run_started` is recorded, THE ENGINE SHALL propose no action and report the stop reason `run_not_started` (decided by the maintainer on 2026-11-25, counter-review item 15). These two stops are not gates or holds: they stop the whole loop under every autonomy profile, and R64 does not apply to them, since the engine account is never an approver (constitution IV, ADR 0032 D3) and no account is known before `run_started` (#372; a consequence of this requirement as decided on 2026-11-25 and of the definition of dependent work of R64, B7, decided by the maintainer on 2026-11-28).
- **R47**: THE ENGINE SHALL derive the phase of the project from the statuses of its artifacts with the function of section Project phase, and record `phase_changed` whenever an event changes the derived phase.
- **R48**: WHILE an open brief has no council report in `draft` or `approved`, or an approved council report has no pending plan proposal, THE ENGINE SHALL propose the action `run_council` or `generate_plan` for that subject within the budget of its step kind counted for that brief (section Limits and budgets), and dispatch it through `project_step_requested` (decided by the maintainer on 2026-11-25, counter-review items 20 and 22).
- **R49**: WHEN the review step of an issue starts, THE ENGINE SHALL dispatch it once per lens that R8 or R11 requires for the tier of the issue, one lens at a time in the order `presence`, `behaviour`, `proof`, refusing a request for another lens with `lens_not_expected`, each to a verifier, identified by its executor and holder, that ran neither `build` nor `counter_review` of the issue and differs from the verifiers of the earlier lenses of the same review step, and only while the changed paths of the branch are recorded at the head that `verify` verified (I3, I10), whatever the order in which they were observed, over the coverage units of the requirements cited by its task; IF the task has no coverage unit, THEN THE ENGINE SHALL hold the issue with a question of category `needs_validation` instead of dispatching, and WHEN an approver answers that question, SHALL move the issue to `pull_request`, the `question_answered` being the recorded acknowledgement that the task has no coverage unit (decided by the maintainer on 2026-11-25, second counter-review S9); WHEN the issue leaves `review` while that question is pending, THE ENGINE SHALL withdraw it with the reason `review_left` and remove its hold (final check, decided by the maintainer on 2026-11-25); THE ENGINE SHALL keep that acknowledgement in the state (`no_unit_acknowledged`) and, WHEN the last hold of the issue is removed while it is kept, SHALL record `step_completed` of `review` and move the issue to `pull_request`, clearing `pull_request_pass_completed` (decided by the maintainer on 2026-11-25), whatever the target of that removal, without asking the question again (decided by the maintainer on 2026-11-25, second counter-review check N-S2); WHEN the last lens has voted, THE ENGINE SHALL tally each unit under R9 and R10 and move the issue to `pull_request` when every unit is `covered`, to `build` when a unit is `uncovered`, and otherwise hold it with a question of category `needs_validation` (SPEC-0009 R10) (verifier identity, lens order and zero units: decided by the maintainer on 2026-11-25, counter-review items 52, 53 and 54).
- **R50**: THE ENGINE SHALL list in `ready` of `next_steps`, after the ready issues, every coverage unit in state `stale` (SPEC-0003 R16), by unit identifier in code point order.
- **R51**: WHEN `pull_request_merged` is observed for any pull request merged into the default branch, whether it closes a planned issue (I18, I24) or not (P13), or WHEN the git adapter observes a push to the default branch (`default_branch_pushed`, P13), THE ENGINE SHALL record `coverage_stale` for every `covered` unit that SPEC-0003 R16 makes stale: a unit with a cited file in the `changed_paths` the observation carries, the paths of the merge or the push relative to its base, unless every verdict of the unit was produced on the merged or pushed head.
- **R52**: IF a policy, given to `wayloop init` or carried by `run_start_requested`, lists in `skips` a step other than `counter_review`, THEN THE ENGINE SHALL refuse it with the code `policy_skip_not_allowed`; THE ENGINE SHALL check each entry of `waived_gates` in this order and report for it only the first check that fails: IF the entry names a gate class of the floor (R61), THEN `policy_floor_not_waivable`; IF it names a gate class other than `merge` of the tier `small` while the constant of R65 does not enable `critical` and `delegated`, THEN `policy_waiver_not_allowed`; IF `kept_gates` names the same gate class, THEN `policy_override_conflict` (#372, ADR 0032 D1 and D7, decided by the maintainer on 2026-11-28; the codes, Q24, and the order with one error per entry, B6, decided by the maintainer on 2026-11-28); IF the policy names a profile that the constant of R65 does not enable, THEN `policy_waiver_not_allowed`; IF `security_sensitive_paths` does not hold the project file `wayloop.toml` (ADR 0010), THEN `policy_floor_not_waivable` (#372, B3, decided by the maintainer on 2026-11-28); IF the effective set of person gates (R60), computed from the entries that passed the checks above, is not closed upward in the order of tiers `small`, `substantial`, `contract`, that is, the merge of a tier is a person gate while the merge of a higher tier is waived, THEN `policy_merge_gates_unordered` (#372, B4, decided by the maintainer on 2026-11-28; only over the entries that passed, so that an entry gives one error, #372, decided by the maintainer on 2026-11-29, review of #375, item 7); in every case THE ENGINE SHALL report every such error in one pass and record nothing. An entry of `kept_gates` that names a gate class of the floor is accepted and has no effect, since the floor is a person gate already; an entry `{kind: question, categories: [needs_validation]}` names only the class raised by a tally (I38), and the question of a task with no coverage unit (I46) stays in the floor (#372, B6, decided by the maintainer on 2026-11-28).
- **R53**: WHEN `wayloop init` writes the configuration, THE ENGINE SHALL decide it with the pure function `genesis` of section The functions of the core (decided by the maintainer on 2026-11-25, second counter-review S2), write the default of section Limits and budgets for every limit the person does not give, list each default in `meta.defaults_applied`, record the values in the first `limits_set`, refuse a configuration in which a token budget of section Limits and budgets is not given with the code `budget_missing`, and refuse a limit or a budget below its minimum of section Limits and budgets with the code `limit_range` (decided by the maintainer on 2026-11-25, counter-review item 13). WHEN the person does not give a member of the autonomy, THE ENGINE SHALL record its default in the first `policy_set` and list its pointer in `meta.defaults_applied`, with the person who runs `wayloop init` as the approver of that revision: while the constant of R65 enables only `supervised`, `autonomy_profile` `supervised` and `waived_gates` holding `{kind: merge, tiers: [small]}`, the behaviour of version 1; once it enables the three profiles, `autonomy_profile` `delegated` and `waived_gates` empty; in both, `kept_gates` empty and `security_sensitive_paths` holding the default paths of section Autonomy profiles (#372, decided by the maintainer on 2026-11-29, review of #375, Q-B) (#372, ADR 0032 D2, Q27, B3 and B10, decided by the maintainer on 2026-11-28). These defaults apply only at `genesis`: an absent member in a later run is unchanged (R45), and a new version of the engine never changes a recorded profile or a recorded override (#372, B10, decided by the maintainer on 2026-11-28).
- **R54**: THE ENGINE SHALL hold the transitions of the tables Issue transitions, Session transitions, Gate transitions and Project transitions as one constant table of data in `wayloop-core`, one row per transition with its identifier, source states, input, guards, target and recorded events, from which `decide` takes the row, evaluates its guards and applies its effects; a test SHALL keep that table equal to the tables of this specification (decided by the maintainer on 2026-11-25, counter-review section 4, code pattern 1).
- **R55**: THE ENGINE SHALL evaluate every guard as one named predicate of the core with exactly one code of section Errors, and every code of section Errors with the severity `refusal` or `recorded` SHALL be produced by a predicate or a rule named in its row (decided by the maintainer on 2026-11-25, counter-review section 4, code pattern 4). A condition that chooses between rows of the same source state and input, and never refuses, is a selector: a named predicate without a code, written "Selector:" in the column Guard; the selectors of one source state and input are exclusive and complete (decided by the maintainer on 2026-11-25, second counter-review B6).
- **R56**: THE ENGINE SHALL represent the state so that the data attached to an issue depends on its state (no checkout at `merge`, `done` or `superseded`; a dispatch only in states from `claim` to `pull_request`; at most one dispatch per issue), and SHALL check the invariants of section Invariants after every `apply` in its tests (decided by the maintainer on 2026-11-25, counter-review section 4, code pattern 3).
- **R57**: THE ENGINE SHALL apply every recorded event as a fact: `apply` SHALL never panic and never refuse, on any sequence of events, and only the loader of SPEC-0003 guarantees that each event is applied once, by checking that `seq` follows on (decided by the maintainer on 2026-11-25, counter-review item 8).
- **R58**: THE PROJECT SHALL write each scenario of `examples/` in the trace format of section Examples, validated by its schema, and run it with a runner that binds every symbol (dispatches, revisions, gates, heads) to the value the engine produced and compares every expected field (decided by the maintainer on 2026-11-25, counter-review section 3 on AC43 and section 4, code pattern 9).
- **R59**: THE ENGINE SHALL take every time as a `Timestamp` in whole seconds of UTC, and THE RUNTIME SHALL append the events of `due_events` under the lock before it decides any input that changes state, command, result or observation, recording them at the later of `now` and the `recorded_at` of the last event (decided by the maintainer on 2026-11-25, counter-review item 9).
- **R60**: THE ENGINE SHALL compute the effective set of person gates of the recorded policy with one pure function of the core: the gate classes that its autonomy profile keeps (table Profiles), then its overrides (an entry of `kept_gates` adds a gate class, an entry of `waived_gates` removes one), then the floor of R61 added last; a gate class added to the specification later receives its default from each profile in the same table (#372, ADR 0032 D1, decided by the maintainer on 2026-11-28; the two lists of overrides, Q24, decided by the maintainer on 2026-11-28).
- **R61**: THE ENGINE SHALL keep as person gates, under every profile and every override, the floor: the gate of kind `configuration`; the questions of the categories `security_sensitive_action` and `irreversible_action`; the merge gate of an issue whose changed paths at the recorded head match a security-sensitive path of the recorded policy, the project file `wayloop.toml` always among them, or whose pull request uses a waiver of a rule that no recorded approver gave (R66); and the question of category `needs_validation` raised because a task has no coverage unit (I46); and SHALL never treat the account of the runtime as an approver (R44, R46) (#372, ADR 0032 D3 and D4, decided by the maintainer on 2026-11-28; the project file and the rule waiver, B2 and B3, decided by the maintainer on 2026-11-28).
- **R62**: WHEN a question is waived under R17, THE ENGINE SHALL take the fixed resolution of its category, record it in `gate_waived`, and never pass work that neither a deterministic check nor an agent review has accepted: for `decision`, `methodology_choice`, `broken_plan` and `outside_worktree`, the recommendation of the question is taken and reaches the next brief, and the issue is not held; for `repeated_failure`, the resolution is `stop` and the issue stays held with the hold `stopped_by_policy`, whose removal by an approver has the effect of the answer `retry`; for `needs_validation` raised by a tally (I38), the resolution is `uncovered`: the issue returns to `build` and the attempt is counted under R26 and R27; for `invalid_tracker_block`, the resolution is `no_answer` and the issue is held with the hold `awaiting_valid_block`, which a valid `plan_observed` of the item or an approver with `unblock_requested` removes, and a block that names no issue records no hold, the approvers being informed by the notification of R63 only (#372, ADR 0032 D4, decided by the maintainer on 2026-11-28; the holds, Q25 and Q26 with #372 points 5 and 6, decided by the maintainer on 2026-11-28). A recommendation taken never widens the confinement of the executor to its worktree and its tools (SPEC-0006): for `outside_worktree`, the next brief carries the recommendation, and an action outside the worktree is still refused by the runtime (#372 point 4, decided by the maintainer on 2026-11-28).
- **R63**: WHEN THE ENGINE records `gate_waived` for a gate class that the profile `critical` keeps (table Profiles), it SHALL set the mark `critical` to true, whatever the profile in force, and to false otherwise; the adapters notify the recorded approvers of every critical waiver (SPEC-0007 R10), and a notification never stops the loop or any subject (#372, ADR 0032 D4, decided by the maintainer on 2026-11-28).
- **R64**: WHILE a gate is pending or an issue is held, THE ENGINE SHALL withhold from `next_steps` only the dependent work of that gate or hold, and SHALL propose every other action as if the gate or the hold did not exist. Dependent work is an action whose condition of readiness (R19, section Ready work and lanes) or whose condition of R48 fails because of that gate or hold: the held issue or the issue at the gate, an issue whose `depends_on` names it (`dependency_not_done`), the next issue of its lane (`lane_busy`, R35), an issue that cites a specification whose gate is pending (`specification_not_approved`), and the project steps of the brief of a pending project gate. A gate whose subject is the project, such as a gate of kind `configuration`, holds no action (#372, ADR 0032 D5, decided by the maintainer on 2026-11-28; the definition of dependent work, B7, decided by the maintainer on 2026-11-28).
- **R65**: THE ENGINE SHALL accept the profiles `critical` and `delegated`, and an entry of `waived_gates` other than `merge` of the tier `small`, only when the constant `ENABLED_AUTONOMY_PROFILES` of `wayloop-core` lists them, and SHALL refuse them otherwise under R52; the constant lists only `supervised` until the pull request that completes version 1 of SPEC-0023 (its R37: the core rules and the obligations on the runtime and the tracker, #370) widens it to `supervised`, `critical` and `delegated`, together with the notifications of SPEC-0007 R10, and no configuration, flag or recorded event changes it; the widening has a precondition: SPEC-0021 R7 records each waiver of a rule with the person who gave it, so that R66 sees a rule waiver that no recorded approver gave (#372, ADR 0032 D7, decided by the maintainer on 2026-11-28; the constant, Q30 and B9, decided by the maintainer on 2026-11-28; the precondition, Q34, #372, decided by the maintainer on 2026-11-28; the reference to SPEC-0023 R37, #372, decided by the maintainer on 2026-11-29, review of #375, item 12).
- **R66**: WHERE a path of the changed paths at the recorded head of an issue matches a security-sensitive path of the recorded policy (SPEC-0021), or the pull request of the issue at the recorded head uses a waiver of a rule of SPEC-0021 that no recorded approver gave (SPEC-0021 R7; a waiver given by a commit trailer never counts as given by a recorded approver, since the author of a commit is free text, and only a label whose application the tracker reports with a recorded approver as actor does; #372, decided by the maintainer on 2026-11-29, review of #375, item 2), THE ENGINE SHALL open the merge gate of that issue under every profile and every override, and record no `gate_waived` for it; WHERE the changed paths at the recorded head are not recorded, THE ENGINE SHALL open the merge gate, as R25 says. The changed paths of a head are every path added, modified or deleted relative to the base of the branch, and both the old and the new path of a renamed file (section Configuration in the state) (#372, ADR 0032 D3, decided by the maintainer on 2026-11-28; applied also to the waiver of `merge` of the tier `small` while only `supervised` is enabled, Q28; the rule waiver, B2; the deleted and renamed paths, B3 and #372 point 7; each decided by the maintainer on 2026-11-28).
- **R67**: WHERE the recorded policy waives the gate class `brief` or `roadmap_change`, THE ENGINE SHALL waive a gate of that kind under R17 only when its subject was originated by a recorded approver or by the engine: a brief whose `brief_submitted` names a recorded approver as actor; a roadmap change whose reconciliation was opened by the engine on a merge, a close, a reconciliation code or work discovered in a validated result, or by a request of a recorded approver; THE ENGINE SHALL waive a gate of kind `roadmap_change` only while a sprint is active and fewer than `limits.waived_roadmap_changes` `gate_waived` of kind `roadmap_change` are counted for that sprint, the count starting at 0 when the sprint becomes active, except that a sprint opened or activated by a change applied under a waiver (its proposal names the sprint) continues the count of the sprint that was active when that change was waived (#372, decided by the maintainer on 2026-11-29, review of #375, Q-C); otherwise THE ENGINE SHALL open the gate under G1 (#372, B1 and M3, decided by the maintainer on 2026-11-28).

## Acceptance criteria
- **AC1** (R1, R18, R32, R54, R55): Given the transition table of the core (R54), when every pair of source state and input kind of the tables Issue transitions, Session transitions and Gate transitions is enumerated, then each row has at least one positive case whose next state, holds and recorded events, in the order of the column Recorded, match the row; each guard of each row has at least one negative case that gives its code; for each pair, the selectors of its rows are exclusive and complete: every case selects exactly one row (second counter-review B6); and every enumerated pair absent from the tables is refused with `transition_not_allowed` or `step_mismatch` for a command, recorded as `result_rejected` with `result_kind_mismatch` for a result, and handled as R32 says for an observation. The rows of the table Project transitions join the enumeration with R45 to R48. Verification: property test (exhaustive enumeration of the table) and TDD (section 3 of the counter-review).
- **AC2** (R1, R5): Given states reached by random sequences of inputs decided and applied from the initial state, and a random input, when `decide`, `apply`, `due_events` and `next_steps` run twice, then both outputs are byte-identical in canonical JSON; and the core crate passes `cargo clippy -- -D clippy::disallowed_methods -D clippy::disallowed_types` with a `clippy.toml` that disallows reading the system clock, the environment, the file system and random sources, and the hash maps and sets whose iteration order is random. Verification: property test (section 3 of the counter-review).
- **AC3** (R5, R19): Given a random set of issues, lanes and free workers, when the next steps are computed for the same state with the issues stored in different orders, then the output is identical and ordered as section Ready work and lanes says. Verification: property test.
- **AC4** (R8): Given an issue of tier `contract`, when the review step starts, then three verifiers are dispatched with distinct lenses and none of them is the implementer or the counter-reviewer; given the verifier of one lens that times out, then one more dispatch of that lens is started and a second failure of any lens holds the issue with `executor_failure`, so that at most four dispatches of `review` are started. Verification: TDD.
- **AC5** (R9): Given every combination of three votes, when tallied, then the outcome matches the rule of R9. Verification: property test.
- **AC6** (R10): Given a `covered` vote with no citation, when tallied, then it counts as `uncovered` and its `coverage_verdict` records `downgrade` `uncited`. Verification: TDD.
- **AC7** (R11): Given an issue of tier `substantial`, when the review step starts, then exactly one verifier is dispatched with the `proof` lens; given an issue of tier `small`, then none is, even under a policy that lists no skip. Verification: TDD.
- **AC8** (R45, R44): Given a recorded configuration with approvers `maintainer`, 20 turns and a sprint budget of 100,000 provider tokens, when a run starts with the approver `other` added, 30 turns and a sprint budget of 50,000 provider tokens, then `limits_set` records the budget of 50,000 at once, a gate of kind `configuration` holds only the new approver and the 30 turns, the limit stays 20 while it is pending, an approval by `other` is ignored with `actor_not_authorised`, and an approval by `maintainer` records `limits_set` with both changes on top of the recorded configuration; given a second run before the approval, then the first gate is withdrawn with the reason `configuration_replaced` (decided by the maintainer on 2026-11-25, counter-review item 11); given a recorded `policy_set` approved by `maintainer` and a run of the account `wayloop-bot` that removes a skip, then the `policy_set` recorded at once has `approved_by` `maintainer`, never `wayloop-bot` (#372, B5, decided by the maintainer on 2026-11-28); given, with the profiles enabled (R65), a recorded policy with the profile `critical` and the security-sensitive path `.github/workflows/`, when a run starts with the profile `delegated`, `kept_gates` holding `{kind: merge, tiers: [contract]}` and no security-sensitive path, then `policy_set` records `kept_gates` at once, one gate of kind `configuration` holds only the profile `delegated` and the removal of `.github/workflows/`, the profile stays `critical` while it is pending, every issue of the project keeps its proposed actions (R64), and an approval by `maintainer` records `policy_set` with the profile `delegated`, the path removed and `kept_gates` kept; given a run that moves the profile from `delegated` to `supervised`, then `policy_set` records it at once and no gate is opened; given a run whose effective configuration has no `autonomy_profile`, then the recorded profile is unchanged and no gate is opened; given, with the profiles enabled, a recorded policy `critical` with `waived_gates` holding `{kind: merge, tiers: [contract]}`, when a run names the profile `supervised` and `waived_gates` holding `{kind: merge, tiers: [contract, small, substantial]}`, then nothing is recorded at once, since the profile `supervised` alone with the recorded `waived_gates` would be refused with `policy_merge_gates_unordered`, and one gate of kind `configuration` holds both keys (#372, decided by the maintainer on 2026-11-29, review of #375, item 1); given a removal of the approver `maintainer` and a tightening in the same run, then the `policy_set` recorded at once keeps `approved_by` `maintainer` (#372, decided by the maintainer on 2026-11-29, review of #375, item 14) (#372, ADR 0032 D3, decided by the maintainer on 2026-11-28; the absent member, B10, decided by the maintainer on 2026-11-28). Verification: TDD.
- **AC9** (R46): Given recorded approvers `maintainer` and `wayloop-bot`, when a run starts with the account `wayloop-bot`, then `run_started` is recorded, no action is proposed and the stop reason is `engine_account_is_approver`; given no `run_started` recorded, then no action is proposed and the stop reason is `run_not_started`. Verification: TDD.
- **AC10** (R47): Given the fixture states of the table Project phase, when the phase is derived, then each gives its phase; given a project with an approved milestone and no brief, then the phase is `delivery`; given a `complete` project and a new brief approved, then the phase is `council`. Verification: TDD.
- **AC11** (R48, R29): Given a project in phase `council` with an approved brief and no council report, when the next steps are computed, then `run_council` is proposed; given the budget `budgets.council` exhausted for that brief, then it is not proposed and the stop reason is `budget_exhausted` with the scope; given an approved council report of that brief, then `run_council` is not proposed again. Verification: TDD.
- **AC12** (R12): Given a draft council report at its gate, when an approver rejects it, then the report is `superseded`, no `run_council` is proposed and the stop reason is `rejected_awaiting_input`; given `unblock_requested` by an approver on the brief, then `subject_resumed` is recorded and `run_council` is proposed again. Verification: TDD.
- **AC13** (R13, R14, R17, R44, R61): Given a recorded policy of each profile, `supervised` with and without the waiver of `merge` of the tier `small`, `critical` and `delegated`, and any sequence of random inputs in which no recorded approver acts, when decided and applied, then under every profile: no gate is resolved, no `approval_recorded` or `question_answered` is recorded, no `limits_set` or `policy_set` widens the configuration, no gate class of the floor (R61) is recorded in `gate_waived`, no `gate_waived` of kind `brief` or `roadmap_change` is recorded for a subject that an actor other than a recorded approver or the engine originated (R67), and every person transition of SPEC-0001 that an artifact passes is recorded with the engine as actor and the reference of the `gate_waived` that allows it (SPEC-0001, actor rule); under `supervised` alone, in addition, no issue reaches `done` except through a merge observation with `gate_bypassed` or a `gate_waived` of `merge` of the tier `small`, and no artifact passes a person transition (#372, ADR 0032, decided by the maintainer on 2026-11-28). Verification: property test.
- **AC14** (R14): Given an issue at `merge` and an approval from an agent account, when processed, then `input_ignored` with `actor_not_authorised` is recorded and the gate stays pending. Verification: TDD.
- **AC15** (R15): Given a draft council report with one question without an answer, when an approver approves it, then `input_ignored` with `question_unanswered` is recorded and the gate stays pending. Verification: TDD.
- **AC16** (R16, R40): Given an issue at `build` with an open question, when its task is superseded, then the issue is `superseded`, its checkout is released with the reason `superseded`, its holds are cleared and the question gate is withdrawn. Verification: TDD.
- **AC17** (R17, R39, R60, R63, R66): Given the profile `supervised` with `waived_gates` holding `{kind: merge, tiers: [small]}`, an issue whose area and changed paths are `small`, and green required checks at the recorded head, when the checks are observed, then `gate_waived` names the kind `merge`, the tier `small`, no `subject`, the profile `supervised`, the policy revision, the approver of that revision and `critical` false, no `gate_resolved` is recorded, and the action `merge` is proposed; given a changed path of tier `substantial`, then a merge gate is opened instead; given, with the profiles enabled (R65), the profile `critical` and an issue of tier `substantial`, then `gate_waived` is recorded with `critical` false, and for an issue of tier `contract` a merge gate is opened; given the profile `delegated` and an issue of tier `contract`, then `gate_waived` is recorded with `critical` true; given the profile `delegated` and a changed path at the recorded head under a security-sensitive path of the policy, then a merge gate is opened and no `gate_waived` is recorded (R66); given the profile `delegated` and `kept_gates` holding `{kind: merge, tiers: [contract]}`, then an issue of tier `contract` opens a merge gate (#372, ADR 0032, decided by the maintainer on 2026-11-28). Verification: TDD.
- **AC18** (R19): Given one ready issue, when each readiness condition is made false in turn, then the issue is not ready and the report names exactly that condition's code. Verification: TDD.
- **AC19** (R19, R35): Given an active sprint with two lanes of three ready issues each and three free workers, when the next steps are computed, then two claims are proposed, the first ready issue of each lane, and `ready` is empty; given one lane whose first issue waits at `merge` without a checkout, then no claim is proposed for that lane. Verification: TDD.
- **AC20** (R19): Given random sprints, workers and inputs, when a model runtime follows the proposed actions in their order, turning each into its command and answering each dispatch with a result whose outcome is drawn at random (pass, fail, question, executor failure), while observations of checks and merges arrive in a random order, then no lane ever has two issues in states from `claim` to `merge` and the number of checkouts never exceeds the workers. Verification: property test (runtime model: section 3 of the counter-review).
- **AC21** (R19): Given no active sprint and a policy with the areas `core` and `docs`, when the next steps are computed, then each area is a lane and an issue whose area is not an area of the policy is reported with `not_in_lane`; given two areas where the path of one is a prefix of the path of the other, then the policy is refused with `area_paths_overlap`. Verification: TDD.
- **AC22** (R20, R43): Given the first claim of a task whose story, two specifications `SPEC-0003` and `SPEC-0001`, epic and milestone are `approved`, when accepted, then the issue is at `claim` with a checkout naming its branch and worktree, and `artifact_status_changed` is recorded for the task, the story, `SPEC-0001`, `SPEC-0003`, the epic and the milestone, in that order, each to `implementing` (decided by the maintainer on 2026-11-25, counter-review item 7). Verification: TDD.
- **AC23** (R21): Given an issue at `build` with dispatch D2 after a retry of dispatch D1, when a result citing D1 arrives with an executor call record, then it is refused with `dispatch_stale` and only `executor_call_recorded` is recorded; given a result citing D2, then it is accepted. Verification: TDD.
- **AC24** (R22): Given a lease of 120 minutes and a session whose latest event extending its lease was recorded at 10:00, when `due_events` runs at 11:59, then it returns nothing; when it runs at 12:00, then it returns `checkout_released` with `lease_expired` and `session_ended` with `abandoned`, in that order and with no `summary_recorded` (until #52, decided by the maintainer on 2026-11-25, counter-review item 80), the issue keeps its state and its task moves to `approved`; given `lease_renewed` at 11:30, then nothing is due at 12:00; given an issue with a recorded `step_completed` of `pull_request`, then its task stays `implementing`, also after its pull request was closed and cleared (second counter-review B1); given an issue whose pull request is recorded while its `pull_request` dispatch is open, then its task moves to `approved`; given a session that holds no checkout and whose latest event extending its lease was recorded at 10:00, when `due_events` runs at 12:00, then it returns only `session_ended` with `abandoned` (second counter-review B12). Verification: TDD.
- **AC25** (R23): Given `limits.executor_retries` set to 2, when the executor of a step times out three times, then two `step_retried`, one `step_failed` and one `issue_blocked` with `executor_failure` are recorded; given a result that does not validate against the schema of its step, then `result_rejected` with the code `result_schema` and the reason the schema interpreter gives is recorded and counts as one retry (second counter-review B7). Verification: TDD.
- **AC26** (R24): Given a checklist result that omits requirement R2 cited by the task, a counter-review result with an objection without a ruling and a review result of the lens `proof` without a vote for one coverage unit of the task, when each is submitted, then each is recorded as `result_rejected` with `checklist_incomplete`, `objection_unruled` or `vote_missing`. Verification: TDD.
- **AC27** (R25, R11): Given a policy in which the tier `small` skips `counter_review`, when an issue of area tier `small` completes `reanalysis`, and `verify` with the changed paths at the verified head recorded, then it moves to `checklist` and `pull_request`, and each `step_completed` lists the skipped step; given a changed path of tier `substantial` observed before `verify` completes, then `review` is not skipped. Verification: TDD.
- **AC28** (R26): Given an issue at `verify` at attempt 1 of 3, when the verification fails on check `unit`, then `attempt_failed` with the source `verification` names `unit` and carries a failure note, the attempt number is 2 and the issue is at `build`. Verification: TDD.
- **AC29** (R27): Given `limits.attempts` 3 and `limits.same_failure` 5, when attempts 1, 2 and 3 fail on different checks, then the failures of attempts 1 and 2 move the issue to `build` and the failure of attempt 3 opens the question `repeated_failure`; no attempt 4 is started. Verification: TDD.
- **AC30** (R27, R31): Given `limits.same_failure` 2, when check `unit` fails on two consecutive attempts, then a question of category `repeated_failure` with the options `retry` and `stop` is opened and the issue is held; when an approver answers `retry`, then the attempt number is 1, the failure counts are reset and the issue resumes at `build`; when an approver answers `stop` instead, then the hold becomes `stopped_by_person`. Verification: TDD.
- **AC31** (R28): Given a limit of N turns, when N executor steps have started and another is requested, then the issue is held with `turn_limit` and no `step_started` is recorded; given `limits_set` with N + 5 turns after an approved configuration gate, then the hold is removed and the step can be requested. Verification: TDD.
- **AC32** (R29): Given a sprint budget of N provider tokens, when an executor call brings the recorded provider tokens of the sprint to N, then `budget_exhausted` is recorded, no step of the sprint other than a dispatch of `review` covered by the verification reserve is proposed, and a result of a step already started is still accepted; given `limits_set` with a budget above N, then `budget_restored` is recorded and steps are proposed again; given N − 1 provider tokens recorded and a `limits_set` that lowers the budget to N − 1, then `budget_exhausted` is recorded right after the `limits_set` (second counter-review S8). Verification: TDD.
- **AC33** (R30, R31): Given an issue at `counter_review`, when its result raises a question of category `security_sensitive_action`, then the issue keeps `counter_review`, is held with `question` and no action is proposed for it; given an answer from a person who is not an approver, then `input_ignored` is recorded; given a free-text answer from an approver, then `question_answered` and `issue_unblocked` are recorded and the issue resumes at `counter_review`. Verification: TDD.
- **AC34** (R32, R34): Given an issue at `pull_request` before its checks complete, when `pull_request_merged` is observed, then the issue is `done` and `gate_bypassed` and `reconciliation_required` are recorded; given an issue at `build`, when `issue_closed` not caused by its pull request is observed, then it is held with `reconciliation_required` and the code `issue_closed_without_merge`; given a `done` issue, when `issue_reopened` is observed, then `reconciliation_required` is recorded with the code `issue_reopened`, no hold is added and the issue stays `done`. Verification: TDD.
- **AC35** (R33): Given any observation delivered k times with the same external identifier, k from 1 to 5, in any interleaving with other inputs, when decided and applied, then the state and the ledger equal those after one delivery. Verification: property test.
- **AC36** (R34, R35): Given an issue at `merge` with an approved merge gate, when its pull request is merged, then the issue is `done`, its task is `done` and no `gate_bypassed` is recorded; given an issue whose `pull_request` dispatch is closed by its result, then the checkout is released with the reason `awaiting_checks` and its task stays `implementing`, also after a later claim and lease expiry. Verification: TDD.
- **AC37** (R36): Given an issue at `merge`, when its pull request is closed without merge, then it is held with `pull_request_closed`, its pull request is cleared and the merge gate withdrawn; given `pull_request_reopened` of the same number while a required check is still pending, then the hold is removed, the pull request is restored as at the close and the issue is at `pull_request` (with every required check `success` at `verified_head`, AC84: the merge gate opens again; final check 2); given `unblock_requested` by an approver instead, then it resumes at `build`. Verification: TDD.
- **AC38** (R37, R38): Given an issue at `merge` with an approved gate at head H1, when the head H2 is observed, then the gate is withdrawn and the issue is at `pull_request`; given then a check result and a review at H1, then each is recorded as `input_ignored` with `head_stale`, the check result after its `pull_request_checks_completed`, whose conclusions are kept in `seen_checks` at H1 (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); given required checks at H2 with one `cancelled` and later `success`, then the merge gate opens; given one `timed_out`, then `attempt_failed` is recorded. Verification: TDD.
- **AC39** (R39): Given an issue at `merge` with an approved gate, when the next steps are computed before the required checks at the recorded head are all `success`, then no `merge` action is proposed; after they are, then one is. Verification: TDD.
- **AC40** (R41): Given a revision R1, an event on issue 13 and a command on issue 12 with the expected revision R1, when decided, then it is accepted; given an event on issue 12 after R1, then the command is refused with `revision_stale`, `expected` holds the current revision and the ledger is unchanged; given a project command after a `gate_opened` on another issue, then it is refused. Verification: TDD.
- **AC41** (R42, R5): Given a project with a pending council report gate, an issue held with `turn_limit` and a sprint budget exhausted, when `next_steps` is computed with `integrity` valid, then the stops are `approval_required`, `turn_limit` and `budget_exhausted`, each naming its gate, issue or scope, and every value matches `^[a-z][a-z0-9_]*$`; given the same state with `integrity` broken, then the only stop is `ledger_broken` and no action is proposed. Verification: TDD (the output of `wayloop status` is tested by SPEC-0004; section 3 of the counter-review).
- **AC42** (R43): Given the last task of a story merged while another task of the story is superseded, when processed, then the story moves to `done`; given an epic whose only task is superseded, then the epic does not move. Verification: TDD.
- **AC43** (R1, R5, R18, R20, R26, R34, R58): Given the scenarios of `examples/`, each valid against the trace schema of section Examples, when the runner applies each input in order to its initial state, binding every symbol to the value the engine produced at its first appearance and requiring equal values at every later appearance, then every expected state, hold, refusal and recorded event matches, and a scenario with an unbound symbol, an unknown field or a missing required field fails the schema. Verification: end-to-end (section 3 of the counter-review).
- **AC44** (R6, R19): Given an issue with one dependency not done, a hold and a checkout held by another session, when a claim is requested, then it is refused with `dependency_not_done`, `issue_on_hold` and `checkout_held` in one pass, in the order of the guard column, each with its pointer, and the ledger is unchanged; given an issue at `merge`, when a claim is requested, then it is refused with `awaiting_external` (I2, second counter-review N3); given a `step_requested` from a session for an issue that is not checked out, then it is refused with `checkout_not_held`, not with `transition_not_allowed` (second counter-review B2). Verification: TDD.
- **AC45** (R4): Given a `step_result` without a dispatch and a `pull_request_merged` without an external identifier, when submitted, then each is refused with `input_class` and the reason `missing` at the missing field; given a `pull_request_merged` that carries `expected_revision`, then it is refused with `input_class` and the reason `unknown_field`; given a `claim` command without an expected revision through the entry point, then it is refused with `command_input` and the reason `missing`, and `decide` is not called. Verification: TDD.
- **AC46** (R7): Given a ledger whose latest `limits_set` sets 20 turns and a configuration file changed to 30 turns after it, when the ledger is replayed and the next steps are computed, then the limit applied is 20. Verification: TDD.
- **AC47** (R1, R2, R3): Given a random sequence of inputs decided one after the other by a writer, when the recorded events are applied again from the initial state, then the state is byte-identical to the state the writer held after each event, and no call of `decide` happens during the replay; and given any state and input, when `decide` runs, then every emitted event carries the `input_hash`, the `dispatch` or the `external_id` of the input, according to its class. Verification: property test.
- **AC48** (R49, R8, R11): Given an issue of tier `contract` whose task cites one requirement with two acceptance criteria, when the review step starts, then three dispatches follow one another with the lenses `presence`, `behaviour` and `proof`; given a verifier that ran `build` of the issue, then its dispatch is refused with `verifier_not_independent`; given the votes `covered` from every lens, then the issue moves to `pull_request`; given one `uncovered` vote, then it moves to `build`; given one `needs_validation` vote and no `uncovered` one, then it is held with a question of category `needs_validation`. Verification: TDD.
- **AC49** (R50): Given two units `0002/R8/AC4` and `0002/R9/AC5` in state `stale` and one ready issue, when the next steps are computed, then `ready` lists the issue first and then the two units in that order. Verification: TDD.
- **AC50** (R51): Given a unit `0001/R1/AC1` `covered` by verdicts produced on commit C0 of an earlier issue, citing `crates/a.rs`, when `pull_request_merged` of another issue is observed with `changed_paths` holding `crates/a.rs`, at `merge` with an approved gate (I18) and, in a second run, at `build` without approval (I24), then in both runs `coverage_stale` names the unit, the merge commit as `commit` and `crates/a.rs` (SPEC-0003 R16); given `changed_paths` without `crates/a.rs`, then the unit stays `covered`; given the merge of the pull request whose merged head H1 is the commit of every verdict of the unit, with `changed_paths` holding `crates/a.rs`, then no `coverage_stale` is recorded; given the merge of a pull request that closes no planned issue, or one whose issue is `done`, with `changed_paths` holding `crates/a.rs`, then P13 records `pull_request_merged` and `coverage_stale` for the unit, and `reconciliation_required` for the `done` issue; given `default_branch_pushed` of commit C9 with `changed_paths` holding `crates/a.rs`, then `coverage_stale` names the unit and C9 as `commit`; given either observation with no cited file in `changed_paths`, then only `input_ignored` with `no_effect` is recorded. Verification: TDD.
- **AC51** (R49): Given the paths of the branch observed at head H2 during `build`, and then `verify` passed with a `verification_result` that names H2, when the next steps are computed, then `run_step` of `review` is proposed and a `step_requested` for `review` is accepted, although no `branch_changes_observed` was recorded after `build`; given `verify` that names H3 while the paths are recorded at H2, then no action is proposed for the issue, its report of unmet conditions (R19) names `awaiting_external`, and a `step_requested` for `review` is refused with `head_not_observed` and H3 in `expected`; given then `branch_changes_observed` at H3, then the step is accepted. Verification: TDD.
- **AC52** (R52, R61, R65): Given a policy whose `skips` holds `{tier: substantial, steps: [review]}`, when `wayloop init` or a run start carries it, then it is refused with `policy_skip_not_allowed`, the reason `enum` and `counter_review` in `expected`; given, while the constant of R65 enables only `supervised`, `waived_gates` holding `{kind: merge, tiers: [substantial]}`, then it is refused with `policy_waiver_not_allowed`, the reason `enum` and `small` in `expected`; given, under the same constant, `waived_gates` holding `{kind: specification}`, or the profile `delegated`, then it is refused with `policy_waiver_not_allowed`; given, under every constant, `waived_gates` holding `{kind: configuration}`, then it is refused with `policy_floor_not_waivable`, the reason `enum`, the pointer of its `kind` and in `expected` the waivable kinds that the constant enables (`merge` while it enables only `supervised`), and given `{kind: question, categories: [security_sensitive_action]}`, then the same code with the pointer of the category and in `expected` the waivable categories that the constant enables (none while it enables only `supervised`), and no `policy_waiver_not_allowed` for that entry (one error per entry, floor first); given `{kind: question, categories: [needs_validation]}` with the profiles enabled, then it is accepted and the question of I46 stays a person gate; given `kept_gates` holding `{kind: configuration}`, then it is accepted and the effective set is unchanged; given one gate class in both `waived_gates` and `kept_gates`, then it is refused with `policy_override_conflict` and both pointers; given `security_sensitive_paths` holding `.github/` only, then it is refused with `policy_floor_not_waivable`, the reason `missing` and `wayloop.toml` in `expected`; given, with the profiles enabled, the profile `supervised` with `waived_gates` holding `{kind: merge, tiers: [contract]}`, or the profile `delegated` with `kept_gates` holding `{kind: merge, tiers: [small]}`, then it is refused with `policy_merge_gates_unordered`, the reason `conflict` and the pointers of the entries; in every case every error is reported in one pass and nothing is recorded (#372, ADR 0032, decided by the maintainer on 2026-11-28; the codes, Q24, the floor first with one error per entry and the kept floor class, B6, the project file, B3, the order of merge tiers, B4, and `expected` of `policy_floor_not_waivable`, point 9, each decided by the maintainer on 2026-11-28). Verification: TDD.
- **AC53** (R53): Given `wayloop init` with approvers and every token budget but no limit, when it runs, then the first `limits_set` records `turns_per_issue` 20, `attempts` 3, `same_failure` 2, `executor_retries` 2, `lease_minutes` 120 and `waived_roadmap_changes` 3, and `meta.defaults_applied` lists the six keys of `limits` (the sixth, #372 M3, decided by the maintainer on 2026-11-28); given a given limit, then it is recorded and not listed; given no `budgets.sprint`, then the configuration is refused with `budget_missing`, the reason `missing` and the pointer of the key, and no ledger is created; given a valid configuration, then `genesis` returns `ledger_created`, `limits_set` and `policy_set` with `seq` 0, 1 and 2, chained, each with the `input_hash` of the configuration (R3, second counter-review S2). Verification: TDD.
- **AC54** (R54): Given the tables Issue transitions, Session transitions, Gate transitions and Project transitions of this file, when a test reads them and the constant table of the core, then every row of one has a row of the other with the same identifier, source states, input, target and recorded events in the same order; a row added, removed or changed on one side only fails the test with the identifier of the row. Verification: contract test.
- **AC55** (R55): Given the guard predicates of the core and the table Errors, when a test enumerates them, then every guard predicate names exactly one code of the table, every selector names none, and every code of the table with the severity `refusal` or `recorded` is named by at least one predicate or rule of its row. Verification: TDD.
- **AC56** (R56): Given states reached by random sequences of decided inputs, when every event is applied, then the invariants of section Invariants hold after each event. Verification: property test.
- **AC57** (R57): Given any sequence of events that `decide` produced, and the same sequence with one event removed or repeated, when applied, then `apply` returns a state and never panics; given a ledger whose `seq` does not follow on, then the loader stops with `ledger_sequence_gap` (SPEC-0003 R60) before `apply` is called. Verification: property test.
- **AC58** (R1): Given a state whose last event has `seq` 41 and hash H41, when `decide` accepts a claim that emits three events at the time `at`, then the events carry `seq` 42, 43 and 44, the first has `prev_hash` H41 and each next one the `hash` of the one before, every `recorded_at` is `at`, every `hash` verifies under SPEC-0003 R58, and after `apply` the state holds the last `(seq, hash)` of the three. Verification: TDD.
- **AC59** (R6): Given an issue at `build` and a `step_requested` for `verify` with three subject guards failing, when decided, then the only error is `step_mismatch`; given a `step_requested` for `build` from a session that does not hold the checkout, with a dispatch open and the turn limit reached, then the errors are `checkout_not_held` and `dispatch_open` in the order of the guard column; given a `step_result` whose checklist misses a requirement, then nothing is refused and `result_rejected` with `checklist_incomplete` is recorded. Verification: TDD.
- **AC60** (R18): Given an issue at `build` with a dispatch of `build`, when a `verification_result` citing that dispatch arrives with an executor call record, then `executor_call_recorded` and then `result_rejected` with `result_kind_mismatch` are recorded and the retries increase by one; given a `step_result` with the outcome `changes_requested` for a dispatch of `checklist`, then the same code is recorded. Verification: TDD.
- **AC61** (R59): Given a session whose lease has ended, when a result or an observation that changes state arrives, then the due events are recorded before the events of that input; given `now` earlier than the `recorded_at` of the last event, then the due events carry that `recorded_at`; given an input time with a fraction of a second, then the input is refused by its schema. Verification: TDD.
- **AC62** (R53): Given `wayloop init` with `limits.attempts` 0, `limits.lease_minutes` 0 or `budgets.sprint` 0, when it runs, then it is refused with `limit_range`, the reason `range` and the pointer of the key, and nothing is recorded; given `limits.executor_retries` 0, then it is accepted. Verification: TDD.
- **AC63** (R44): Given `wayloop init` with the approvers `maintainer` and `maintainer`, when it runs, then it is refused with `approver_duplicate` and the reason `duplicate`; given the recorded approver `maintainer` and an approval whose actor is `Maintainer`, when decided, then `input_ignored` with `actor_not_authorised` is recorded, because the core compares exactly what the adapter gives. Verification: TDD.
- **AC64** (R20, R53): Given a claim of issue 12 whose task has the title "Record a time entry" and no `branch_type`, in a project named `wayloop`, when accepted, then `checkout_acquired` carries the branch `feat/12-record-a-time-entry` and the worktree `wayloop-12` (section Names of a checkout); given a task with the `branch_type` `fix`, then the branch starts with `fix/12-` (this clause is tested by task T13, which builds the member); given a `claim` result that reports another worktree name, then `result_rejected` with `checkout_mismatch` is recorded with the derived names in `expected`; given `wayloop init` without `project.name`, or with `Way Loop`, then it is refused with `project_name_invalid` and the reason `missing`, or `syntax` with `fix` `way-loop`, and nothing is recorded; given the name `---`, from which the producer gives only `work`, then it is refused with the reason `syntax` and no `fix`. Verification: TDD.
- **AC65** (R37): Given an issue at `build` after a failed required check, when `pull_request_synchronized` at H2 is observed, then the head is recorded, the issue stays at `build` and no hold is added; given a re-run of check `rust` at the recorded head while the issue is at `build`, whether it passes or fails, then only the conclusion of `rust` in `checks` changes, and no `attempt_failed` is recorded and no count of R27 changes (I42, second counter-review B3); given an issue at `pull_request` with no dispatch and a run of the required checks `docs` `success` and `rust` `cancelled`, then the run is recorded, `checks` holds `docs` `success` and the issue stays at `pull_request` (I51); given checks at a head H4 not yet observed while the issue is at `build`, then they are kept in `pending_checks`, and when the issue is at `pull_request` without dispatch and `pull_request_synchronized` at H4, which is `verified_head`, is observed, then `checks` holds them and the row they select applies (I22, I47, second counter-review B4); given an issue at `merge` with an approved gate and a failing required check at the recorded head, then the gate is withdrawn with `checks_failed`, `attempt_failed` is recorded and the issue is at `build`; given a `pull_request_checks_completed` at head H3 not yet observed, then it is recorded and the issue is unchanged, and when `pull_request_synchronized` at H3 follows, then its conclusions apply at that input. Verification: TDD.
- **AC66** (R37): Given an issue at `review` with `verified_head` H2, when `branch_changes_observed` at H3 is observed, then the issue is at `verify`, its open dispatch of `review` is closed, `verified_head` is cleared and the attempt number is unchanged. Verification: TDD.
- **AC67** (R25): Given an issue of tier `small` whose verification passes at H1 while no changed paths at H1 are recorded, when the `verification_result` is decided, then the issue is at `review` and not at `pull_request`; when `branch_changes_observed` at H1 then gives the tier `small`, then the issue is at `pull_request` and `step_completed` for `review` with the outcome `completed` and `skipped` `[review]` is recorded; given paths at H1 that give the tier `substantial`, then the issue stays at `review` and `run_step` of `review` is proposed. Verification: TDD.
- **AC68** (R35, R22): Given an issue at `pull_request` with `verified_head` H1, when `pull_request_opened` at H2 is observed, then the pull request is recorded and the issue is at `verify` with no attempt counted; given `pull_request_opened` at H1, then the issue stays at `pull_request` with its pull request recorded and its dispatch open until the `step_result` of `pull_request` closes it; given that `step_result` while the recorded head is H1 and `verified_head` is H3, or while `head_pending` is true, then the dispatch is closed, the checkout released and no row of the checks is applied, and the issue waits at `pull_request` for I22 or I39 (second counter-review B5); given a task in `approved` whose issue is `open` when the merge of its closing pull request is observed, then the task moves to `done` (SPEC-0001, as amended). Verification: TDD.
- **AC69** (R30, R31): Given an issue held with `reconciliation_required` and `stopped_by_person`, when an approver sends `unblock_requested` naming `stopped_by_person`, then only that hold is removed and no `issue_unblocked` is recorded; when an approver sends `unblock_requested` naming no reason, then the last hold is removed, `issue_unblocked` is recorded and its `resumed_at` is the state the issue is in at that moment (final check 2); given an answer `retry` on a question `repeated_failure` while another hold remains, then the attempt number and the failure counts change only when that question hold is removed. Verification: TDD.
- **AC70** (R30, R40): Given an issue held with `stopped_by_person` while its `build` dispatch is open, when the result of that dispatch arrives, then it is decided as usual and the issue moves to `verify`, still held; given an issue whose task is superseded while a dispatch is open, then the dispatch is closed and a later result of it is refused with `dispatch_stale`, its executor call record kept; given `issue_closed` marked as caused by the closing pull request before `pull_request_merged`, then `input_ignored` with `no_effect` is recorded, and the merge then makes the issue `done` with no hold. Verification: TDD.
- **AC71** (R54; SPEC-0003 R12, R48): Given a session that holds no checkout, when its holder sends `session_end_requested` without a hand-over, then `session_ended` with the outcome `completed` is recorded; given a session whose lease ended without a hand-over, when its last holder submits a hand-over before another claim of the issue, then `handover_recorded` with `late` `true` is recorded; given another session that claimed the issue first, then the late hand-over is refused with `checkout_not_held`; given a session that holds no checkout, then `session_end_requested` with a hand-over and `lease_renewal_requested` are refused with `checkout_not_held`, and given a session that holds a checkout, then `session_end_requested` without a hand-over is refused with `handover_input` and the reason `missing` (S2 to S4, second counter-review S4). Verification: TDD.
- **AC72** (R23): Given a step with one retry used, when the step completes, then the retries of the issue are 0; given an issue held with `executor_failure`, when an approver removes the hold, then the retries are 0. Verification: TDD.
- **AC73** (R26, R27): Given an issue at attempt 1 of 3, when the tally of its review gives a unit `uncovered`, then `attempt_failed` with the source `review` is recorded and the issue is at `build` at attempt 2; given an issue at `merge` whose gate an approver rejects at attempt 3 of 3, then `attempt_failed` with the source `merge_rejected` is recorded and the question `repeated_failure` is opened. Verification: TDD.
- **AC74** (R27): Given `limits.same_failure` 2, when check `unit` fails in `verify`, then passes as a required check, then fails in `verify`, then the count of `unit` is 1 and no question is opened; given a failure of `unit`, then a run of the checks that does not report `unit`, then a failure of `unit`, then the count is 2 and the question is opened. Verification: TDD.
- **AC75** (R38): Given a policy with no required check, when `pull_request_opened` at `verified_head` is observed, then the issue moves to `merge` and the merge gate opens; given a policy with the required check `rust` and an issue at `pull_request` with its pull request recorded and no conclusion of `rust`, then the stop reason `awaiting_checks` names the issue. Verification: TDD.
- **AC76** (R14, R54): Given an issue at `merge` with a pending gate, when a `pull_request_review_submitted` with the state `approved` by an approver is observed, then `input_ignored` with `no_effect` is recorded and the gate stays pending. Verification: TDD.
- **AC77** (R19): Given an active sprint with one lane of three ready issues and no free worker, when the next steps are computed, then `ready` lists only the first issue of the lane; given an issue listed in two lanes of the baseline plan, then `reconciliation_required` with the code `issue_in_two_lanes` is recorded, the issue is not ready and its readiness report gives `not_in_lane` (second counter-review N2); given a lane occupied by issue 7 at `merge`, then the readiness report of the next issue of the lane gives `lane_busy` with 7 in `found`. Verification: TDD.
- **AC78** (R49): Given an issue of tier `substantial`, when a `step_requested` for `review` names the lens `presence`, then it is refused with `lens_not_expected` and `proof` in `expected`; given a verifier whose executor and holder equal those of the `build` dispatch, then it is refused with `verifier_not_independent`; given a task that cites no requirement with an acceptance criterion, when the review step is requested, then the issue is held with a question of category `needs_validation` and no `step_started` is recorded; given then an answer from an approver, then `question_answered`, `step_completed` of `review` and `issue_unblocked` are recorded and the issue is at `pull_request` (second counter-review S9); given a hold `stopped_by_person` that remains when the question is answered, then the issue stays at `review` with no `step_completed`, and when an approver removes that hold, `step_completed` of `review` and `issue_unblocked` are recorded, the issue is at `pull_request` and no question is opened again (second counter-review check N-S2); given the question of I46 pending and a `pull_request_synchronized` at a head other than `verified_head` (I43), then the issue is at `verify`, `gate_withdrawn` with the reason `review_left` is recorded for the question, its hold is removed, `no_unit_acknowledged` is not set and `issue_unblocked` records `resumed_at` `verify` (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability). Verification: TDD.
- **AC79** (R28): Given an issue at `review` whose turns equal `limits.turns_per_issue` and whose review dispatch is covered by the verification reserve, when the step is requested, then `step_started` is recorded and no `turn_limit` hold is added. Verification: TDD.
- **AC80** (R29): Given a sprint budget of N provider tokens, when two calls each bring the sprint above N, then exactly one `budget_exhausted` is recorded, at the first; given a stale result whose call brings the sprint to N, then `executor_call_recorded` and `budget_exhausted` are recorded and nothing else; given two sprints S01 and S02, then the provider tokens of S01 do not count in S02. Verification: TDD.
- **AC81** (R41): Given a session holding issue 12 and an observation on issue 12 after the revision R1, when the holder sends `lease_renewal_requested`, then `lease_renewed` is recorded, since the command carries no revision; given a second `lease_renewal_requested` of the same session with the same content, then a second `lease_renewed` is recorded and the lease is extended again, since R52 of SPEC-0003 does not apply to it (second counter-review B8); given `session_end_requested` with the revision R1 and only events of the issues of other sessions after R1, then it is accepted; given a `checkout_released` of the session after R1, then it is refused with `revision_stale`; given a revision that is not the hash of an event of the current segment, then it is refused with `revision_stale`. Verification: TDD.
- **AC82** (R19, R22): Given an issue whose `pull_request` step completed (I44) and whose pull request was then closed (I25) and unblocked to `build`, when it passes `verify` and `review` again and reaches `pull_request`, and the lease of its session ends before the `pull_request` step is dispatched, then the issue is ready and its task stays `implementing`; given an issue at `pull_request` whose step completed in the current pass and whose pull request is not yet observed, then it is not ready and its readiness report gives `awaiting_external`; given that pull request then observed (I15), then it is still not ready (decided by the maintainer on 2026-11-25). Verification: TDD.
- **AC83** (R42, R29): Given a reconciliation that belongs to no milestone and an active sprint, when its `reconcile` step runs, then its provider tokens are charged to `budgets.sprint` of that sprint; given no active sprint, when the next steps are computed, then no `reconcile` action is proposed for it and `stops` holds `no_active_sprint` naming its subject; given a `reconcile` dispatch started while sprint S1 was active and a `plan_observed` that ends S1 before its result, when its `executor_call_recorded` is recorded, then no scope is charged, `unassigned_provider_tokens` grows by its provider tokens, no `budget_exhausted` is recorded and `state.yaml` shows the new total (final check, decided by the maintainer on 2026-11-25); given a `project_step_requested` for that `reconcile` step with no active sprint, then it is refused with `no_active_sprint` and the reason `state`, and nothing is recorded (decided by the maintainer on 2026-11-25). Verification: TDD.
- **AC84** (I26, I16, I39, R18; I10, I44, I51, R37, R38 added on 2026-11-28, final check 5): Given an issue moved to `build` by a failed required check at H1 (I20), which then pushes H2 (I41) and completes `build` (I9), so that it is at `verify` with `verified_head` H1 and `pull_request_pass_completed` set, when its pull request is closed (I25) and reopened (I26), then the issue is at `verify`, not at `pull_request`, and `issue_unblocked` is recorded; given an issue at `pull_request`, held with `pull_request_closed` after its `pull_request` step completed, when the pull request is reopened, then it is at `pull_request` with `pull_request_pass_completed` still set and the pull request restored with its head, `heads`, `checks`, `seen_checks` and `head_pending` as at the close; given an issue at `merge` whose required checks were all `success` at `verified_head` when its pull request was closed, when the pull request is reopened, then I16 is applied from the restored checks and the issue is at `merge` with `gate_opened` (kind `merge`) recorded, or `gate_waived` for the tier `small` with a waiver (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability); given an issue at `review` with `no_unit_acknowledged` set whose last hold is `pull_request_closed`, when the pull request is reopened, then it is at `pull_request`, `step_completed` of `review` is recorded and `pull_request_pass_completed` is cleared; given an issue at `pull_request` with no dispatch whose recorded head H2 differs from `verified_head` H1, when a `pull_request_checks_completed` at H2 makes every required check `success`, then the issue is at `verify` with `verified_head` cleared, no attempt counted, and neither `gate_opened` (kind `merge`) nor `gate_waived` is recorded, also for the tier `small` with a waiver (final check, decided by the maintainer on 2026-11-25); given an issue whose pull request is recorded at H3 (I41) while `verify` passes at H2 and `review` passes, when it reaches `pull_request` (I13), then I39 applies at once and the issue is at `verify` with `verified_head` cleared and no attempt counted; given the same head at the close of the `pull_request` dispatch (I44), then the same (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability); given a failed required check at H1 (I20), a push of H2 during `build` (I41) and a passing `verify` at H2, when the `pull_request` step completes (I44), then `head_pending` is false and I44 applies the row that the checks at H2 select, and the issue is not ready for another `pull_request` dispatch (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability); given a failed required check at H1, a push of H2 during `build` (I41) and a local commit H3 that is not pushed, when `verify` passes at H3 (I10), then the issue stays at `pull_request`, the `pull_request` step is dispatched, I21 records H3 when it is observed, and no move back to `verify` happens; given the result of I44 naming `verified_head`, pushed and not yet observed, then the issue stays at `pull_request` (decided by the maintainer on 2026-11-25, final check 4; criterion: stability and maintainability); given an issue at `pull_request` whose pull request is recorded at H2 with `verified_head` H3 not in `heads` and the `pull_request` step dispatched, when the result of the step names H2, then `result_rejected` with `result_head_mismatch` and `found` H2 is recorded, the dispatch is closed and the retries increase by one, and after the retries reach `limits.executor_retries` the next such result records `step_failed` and the issue is held with `executor_failure`; when the result names no head, then `result_rejected` with `result_schema` is recorded, with the same retries; when the runtime reports a rejected push as `executor_failure`, then I28 or I29 applies and no move to `verify` happens; given an issue at `verify` whose pull request has `heads` H1, H2 with H2 recorded, when a `verification_result` passes at H1, then `result_rejected` with `result_head_mismatch`, no `expected` and `found` H1 is recorded, the issue stays at `verify`, `verified_head` is unchanged and the retries increase by one; given an issue at `pull_request` with no dispatch whose pull request is recorded at H2 with `verified_head` H3 not in `heads`, when a `pull_request_checks_completed` at H2 makes every required check `success`, or one `failure`, then only `checks` is updated, the issue stays at `pull_request`, no attempt is counted and no `gate_opened`, `gate_waived` or `attempt_failed` is recorded (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability); given an issue at `pull_request` with no dispatch whose pull request has `heads` H1, H2, with H2 recorded and equal to `verified_head`, when a `pull_request_synchronized` at H1 is observed (a force-push back outside the engine), then `heads` is H1, H2, H1, H1 is the recorded head and the issue is at `verify` by I39 with `verified_head` cleared and no attempt counted; a check run at H2 that follows is ignored with `head_stale` and its conclusions are kept in `seen_checks` at H2, so that when H2 is recorded again they are in `checks` with no new run (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability) (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability); given, in that case, every required check `success` at H1 while H1 was the recorded head, then after the sync to H1 `checks` holds those conclusions again and H2's are kept in `seen_checks`, and when `verify` passes at H1, the issue reaches `pull_request` and its step completes (I44), I16 or I17 applies from those conclusions with no new check run; given a `pull_request_synchronized` at the recorded head with a new `external_id`, then `input_ignored` with `head_unchanged` is recorded and nothing else changes (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning); given a required check failed at H1 (I20, `head_pending` true) and a `build` that adds no commit, when a `verification_result` passes at H1, then `result_rejected` with `result_head_mismatch`, no `expected` and `found` H1 is recorded, the issue stays at `verify`, the retries increase by one, and after the retries reach `limits.executor_retries` the issue is held with `executor_failure`, with no `pull_request` dispatch (Q23) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability). Verification: TDD.
- **AC85** (R30, R31, R36): Given an issue at `review` held with `pull_request_closed`, when a `branch_changes_observed` at a head other than `verified_head` moves it to `verify` (I43) and the pull request is then reopened, then the issue stays at `verify`, `issue_unblocked` records `resumed_at` `verify`, and it is ready; given an issue at `build` with its `build` dispatch open when the hold `pull_request_closed` is entered, when that dispatch completes (I9) and the pull request is then reopened, then the issue stays at `verify` and is not sent back to `build`; given an issue at `pull_request` held with `pull_request_closed` and `stopped_by_person`, when an approver sends `unblock_requested` naming `pull_request_closed`, then the issue moves to `build` at once, `closed_pull_request` is dropped and no `issue_unblocked` is recorded; given an `issue_blocked` of any reason, then it carries no target (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability); given an issue at `merge` with every required check `success` at H1 = `verified_head`, when its pull request is closed, H2 is pushed and the pull request is reopened at H2, then H2 is recorded, the issue is at `verify` by I39, no merge gate is opened and `issue_unblocked` is the last event with `resumed_at` `verify`; given a `pull_request_merged` at a head other than the recorded head at `merge` with an approved gate, then I24 applies with `merged_without_approval`; given an issue at `pull_request` held with `pull_request_closed`, when a new pull request is opened at `verified_head` (I15), then the hold and `closed_pull_request` are removed; given an issue held with `pull_request_closed` and a `review` dispatch open, when an approver unblocks it, then the issue is at `build`, the dispatch is closed and its later result is refused with `dispatch_stale` with its `executor_call_recorded` recorded; given an issue held with `pull_request_closed` whose task is superseded, then `closed_pull_request` is deleted and invariant 9 holds (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability). Verification: TDD.
- **AC86** (R54, R56): Given the explorer of the issue cycle of plan rule 10, whose environment lets the head named by a `verification_result` and by the result of the `pull_request` step be a free choice among the recorded head, an earlier head of `heads`, an unpublished head and nothing pushed (a), and counts a wait for a tracker event that no modelled actor will produce as stuck, not as `awaiting_external` (b), when every reachable state is explored, then: E3, no `gate_opened` of kind `merge`, no `gate_waived` of kind `merge` and no merge accepted by I18 at a recorded head other than `verified_head` (the kind, #372 B8, decided by the maintainer on 2026-11-28); E4, no stuck state: from every reached state other than `done` and `superseded`, some sequence of inputs of the modelled actors changes the `issue_state` of the issue or removes a hold, through a row other than I24, I34 and I36, which are always possible; E5, no unbounded cycle: no cycle through at least two issue states, or through a dispatch, along which no turn, attempt or retry is counted and no new external head is observed, a new external head being a head that a modelled actor outside the engine pushed and the tracker reported, never a head named by a result (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability) (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability). E3, E4 and E5 hold under each distinct effective set of person gates of the classes that the model reaches (`merge` of the tiers `small` and `substantial`, the questions `repeated_failure` and `needs_validation` of I38 and I46, and a changed path that is security-sensitive or not), computed by the function of R60 from every profile and override that R52 accepts and explored once each, with the modelled person able to remove the hold `stopped_by_policy` (#372, ADR 0032 D7, decided by the maintainer on 2026-11-28; the configurations, #372 point 12, decided by the maintainer on 2026-11-28). R60 itself is tested apart (AC87). The model has no issue of tier `contract`: a defect specific to the waiver of its merge is not explored, which plan rule 10 states as a limit. Verification: model exploration.
- **AC87** (R60): Given each profile with no override, when the effective set of person gates is computed, then it equals the column of that profile in the table Profiles, floor included; given `supervised` with `waived_gates` holding `{kind: merge, tiers: [small]}`, then the set equals the set of ADR 0029: every gate class but `merge` of the tier `small`; given `delegated` with `kept_gates` holding `{kind: question, categories: [repeated_failure]}`, then that class is a person gate and every other class outside the floor is waived; given a gate class that the table Profiles lists and the function does not, then the test fails with its name (#372, ADR 0032 D1, decided by the maintainer on 2026-11-28). Verification: TDD, property test (the set never lacks a gate class of the floor).
- **AC88** (R61, R66): Given each profile and every override that the schema accepts, when a subject reaches each approval state of the floor (a run start that loosens the configuration, a question of category `security_sensitive_action` or `irreversible_action`, a merge whose changed paths at the recorded head match a security-sensitive path, and a `review` request for a task with no coverage unit), then `gate_opened` is recorded and no `gate_waived`; given the default `security_sensitive_paths` of `genesis` and a pull request of tier `small` that deletes `.github/workflows/ci.yml`, or renames `.github/workflows/ci.yml` to `ci/ci.yml`, or changes `wayloop.toml`, then the merge gate is opened; given a pull request of tier `small` that uses a waiver of a rule of SPEC-0021 given by an agent account, or by a commit trailer of any author, then the merge gate is opened, and given a waiver label whose application the tracker reports with a recorded approver as actor, then the merge gate class follows the effective set (the rule-waiver clauses rest on SPEC-0021 R7 and are outside the slice, Q34; #372, decided by the maintainer on 2026-11-29, review of #375, item 2 and 4) (#372, ADR 0032 D3, decided by the maintainer on 2026-11-28; the default paths, deleted and renamed paths, B3 and point 7, and the rule waiver, B2, each decided by the maintainer on 2026-11-28). Verification: TDD.
- **AC89** (R62, R17): Given the profile `delegated` with the profiles enabled, when a `step_result` raises a question of category `decision` with the recommendation `option b`, then `step_completed` (`question_raised`) and `gate_waived` with the category `decision`, the resolution `recommendation_taken` and the `question` as `gate_opened` would carry it are recorded, no `gate_opened` and no `issue_blocked` are recorded, and the next brief of the issue carries `option b`; given the tally of a review with a unit `needs_validation` and none `uncovered` (I38) at attempt 1 of 3, then `gate_waived` with the resolution `uncovered` and `attempt_failed` with the source `review` are recorded and the issue is at `build` at attempt 2; given the same at attempt 3 of 3, then R27 applies and the question `repeated_failure` that follows is waived with the resolution `stop`, and the issue is held with `stopped_by_policy`; when an approver removes that hold, then the attempt number is 1, the failure counts are reset and the issue resumes at `build`, as after the answer `retry`; given `tracker_block_invalid` naming the issue, then the resolution is `no_answer` and the issue is held with `awaiting_valid_block` until a valid `plan_observed` of the item or an `unblock_requested` of an approver; given `tracker_block_invalid` naming no issue, then `gate_waived` is recorded with `critical` true and no hold; given a question `outside_worktree` waived, then the next brief carries its recommendation and the confinement of the executor is unchanged (#372, ADR 0032 D4, decided by the maintainer on 2026-11-28; Q25, Q26 and points 3 to 6, decided by the maintainer on 2026-11-28). Verification: TDD.
- **AC90** (R63): Given the profile `delegated`, when a merge of tier `contract` and a question of category `methodology_choice` are waived, then both `gate_waived` carry `critical` true; when a merge of tier `substantial` or a gate of kind `specification` is waived, then `critical` is false; given the profile `supervised` with `waived_gates` holding `{kind: merge, tiers: [contract, small, substantial]}`, then the `gate_waived` of a merge of tier `contract` carries `critical` true; in every case no stop reason is reported for the waiver; the profiles are enabled in each case (R65) (#372, ADR 0032 D4, decided by the maintainer on 2026-11-28). Verification: TDD.
- **AC91** (R64): Given an active sprint with three lanes and two free workers, where issue 1, first of lane A, is held with `question`, issue 2, first of lane B, is at `merge` with a pending merge gate, issue 3, first of lane C, is ready, issue 4 of lane C depends on issue 2, a gate of kind `configuration` is pending, a `council_report` gate of brief B1 is pending and brief B2 is approved without a report, when the next steps are computed, then `claim` of issue 3 and `run_council` of B2 are proposed, nothing is proposed for issue 1, issue 2 or B1, the next issue of lane A is reported with `lane_busy` and issue 1 in `found`, issue 4 is reported with `dependency_not_done`, and the stops name the question, the merge gate, the configuration gate and the report gate; given the same state without the configuration gate, then the actions are the same (#372, ADR 0032 D5, decided by the maintainer on 2026-11-28). Verification: TDD; property test (over random states of AC20, removing a pending gate or a hold of one issue never removes an action of an issue of another lane that does not depend on it); and a structural test: the readiness of an issue X is equal on two states that differ only outside X with its task and the artifacts its task cites, the issue that occupies the lane of X, the tasks of its `depends_on` and the budget scopes of X (ADR 0032 D5, checked here instead of by an explorer property E7, Q31, decided by the maintainer on 2026-11-28).
- **AC92** (R54, R61, R67): Given the explorer of plan rule 10 with the configurations of plan rule 10 (the distinct effective sets of person gates of the classes the model reaches), when every reachable state is explored, then E6: no `gate_waived` records a gate class of the floor, and no `approval_recorded`, `question_answered` or `gate_resolved` is recorded without a modelled recorded approver as its actor; and, in the model of the reconciliation of P12 and P13 with the limit of R67, E8: every sequence of merges, roadmap change proposals and changes applied under a waiver, with no input of a person, reaches a state with no waivable proposal after at most `limits.waived_roadmap_changes` waived changes in a sprint, every later proposal waiting at a person gate (#372, ADR 0032 D5 and "What follows", decided by the maintainer on 2026-11-28; E7 moved to AC91, Q31, and E8, M3, decided by the maintainer on 2026-11-28). Verification: model exploration.
- **AC93** (R65, R53): Given the constant of R65 that enables only `supervised`, when `wayloop init` runs without any member of the autonomy, then the first `policy_set` records `supervised`, `waived_gates` holding `{kind: merge, tiers: [small]}`, `kept_gates` empty and `security_sensitive_paths` holding the entries of `DEFAULT_SECURITY_SENSITIVE_PATHS` (section Autonomy profiles), `AGENTS.md`, `Cargo.toml`, `scripts/` and `wayloop.toml` among them, and `meta.defaults_applied` lists the four pointers (#372, decided by the maintainer on 2026-11-29, review of #375, Q-B); given the profile `critical`, then it is refused with `policy_waiver_not_allowed`; given the constant that enables the three profiles, when `wayloop init` runs without a profile, then the first `policy_set` records `delegated` with `waived_gates` empty, and `meta.defaults_applied` lists them; given a ledger whose recorded policy is `supervised` with the merge of tier `small` waived, replayed and run by an engine whose constant enables the three profiles, then the recorded policy is unchanged and no `policy_set` is recorded (#372, ADR 0032 D2 and D7, decided by the maintainer on 2026-11-28; Q27, Q30, B3, B9 and B10, decided by the maintainer on 2026-11-28). Verification: TDD.
- **AC94** (R17, R43; SPEC-0001 actor rule): Given the profile `delegated` with the profiles enabled, when a brief is submitted on its gate issue by a recorded approver, then `gate_waived` with the kind `brief` and the brief as `subject` is recorded, followed by `artifact_status_changed` of the brief to `approved` and of its gate issue to `done`, each with no `by`, the engine as actor and the `gate_waived` as its `waiver`, and no `approval_recorded` or `gate_resolved`; given a council report with an unanswered question, then its gate is opened under G1 (`question_unanswered`); given the profile `supervised`, then `gate_opened` is recorded and the brief stays `draft` until an approver approves it (#372, ADR 0032 D6, decided by the maintainer on 2026-11-28; Q32, decided by the maintainer on 2026-11-28). Verification: TDD.
- **AC95** (R67): Given the profile `delegated` with the profiles enabled and an active sprint, when a brief is submitted by a handle that is not a recorded approver, then `gate_opened` of kind `brief` is recorded and no `gate_waived`; given a reconciliation opened by a request of such a handle, then its `roadmap_change` gate is opened under G1; given `limits.waived_roadmap_changes` 2 and three reconciliations opened by the engine on merges in the same sprint, then the first two changes are waived and applied and the third opens a gate; given a new sprint activated by a plan of a person, then the count starts again from 0; given a new sprint opened by a change applied under a waiver, then it continues the count of the sprint that was active when that change was waived (#372, decided by the maintainer on 2026-11-29, review of #375, Q-C); given no active sprint, then the gate is opened (#372, B1 and M3, decided by the maintainer on 2026-11-28). Verification: TDD.
- **AC96** (R17; section Gates and approval states): Given the profile `delegated` with the profiles enabled, when `specification_submitted` is decided for a specification in `draft`, then no gate is opened; when the pull request that sets it to `Approved` is merged while the specification is valid and has no open question, then `gate_waived` of kind `specification` is recorded, followed by `artifact_status_changed` to `approved` with the engine as actor and the `gate_waived` as its `waiver`, and `coverage_planned`; given the same merge while an open question remains, then `gate_opened` of kind `specification` is recorded and only an `approval` of a recorded approver resolves it (#372 point 10 and Q32, decided by the maintainer on 2026-11-28). Verification: TDD.
- **AC97** (R17, R66; section Gates and approval states): Given an issue of tier `small` at `merge` after `gate_waived` of kind `merge` under `supervised` with the merge of `small` waived, when a `pull_request_review_submitted` with the state `changes_requested` at the recorded head from a recorded approver is observed, then I19 applies: `attempt_failed` (`merge_rejected`) is recorded, the issue is at `build` with the attempt plus one, and no `approval_recorded` or `gate_resolved` is recorded; given the same review from an account that is not a recorded approver, then `input_ignored` with `actor_not_authorised` is recorded; given, instead, a `waiver_used` for its pull request at the recorded head by an actor who is not a recorded approver, then `gate_opened` of kind `merge` is recorded, no `merge` action is proposed, and an approval by a recorded approver lets it proceed (#372, decided by the maintainer on 2026-11-29, review of #375, Q-A and Q-D). Verification: TDD.

## Model

### Machines and state

The engine runs four machines over one state, which is a projection of the ledger (SPEC-0003):

| Machine | Instances | State | Section |
| --- | --- | --- | --- |
| Project phase | One per project | `phase`, derived from artifact statuses | Project phase |
| Gate | One per approval, question or configuration change | `gate_state` and its resolution | Gates and approval states |
| Session | One per session | open or ended, its holder, executor and checkouts | Sessions |
| Issue cycle | One per planned task issue | `issue_state`, checkout, holds, dispatch, counters | Issue cycle |

The state also holds the recorded configuration (approvers, limits, budgets, policy), the plan
as last observed, the sessions and the latest event that extends the lease of each, the project
dispatches, the recorded `external_id` values, the map from the `input_hash` of each command to
the `seq` of the first and last event it caused, renewals of a lease left out (SPEC-0003 R52,
second counter-review check N-S4), the map from the hash of each
event of the current segment to its `seq` (section Revisions), the last event `(seq, hash)`
(R1), the provider tokens recorded per budget scope, the provider tokens recorded with no budget scope
(`unassigned_provider_tokens`, section Limits and budgets; always present, 0 when no token is
unassigned, so that the shape of the state and of `state.yaml` is fixed from the first state
(decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability)) and the account of the runtime. The set of
`external_id` values grows without limit with the ledger (decided by the maintainer on
2026-11-25, counter-review item 63).

The issue-cycle state is not the status of the task artifact (SPEC-0001 R5). A task in status
`implementing` may be at any non-terminal issue-cycle state, checked out or not, held or not.
`blocked` is not a value of any enum: an issue is blocked while its set of holds is not empty.

The state of one issue:

| Field | Meaning |
| --- | --- |
| `issue_state` | One of the values of the table Issue states |
| `checkout` | Absent, or `{holder, session, executor, branch, worktree}` from `checkout_acquired` (SPEC-0003) |
| `holds` | Set of `{reason, gate}`, keyed by `(reason, gate)`; `gate` names the question of a hold with the reason `question`. No target is stored: the target of a removal is computed when the hold is removed, from the state at that moment (table Holds) (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability) |
| `closed_pull_request` | Absent, or the value of `pull_request` that I25 cleared, kept unchanged while the hold `pull_request_closed` remains, so that I26 restores it; dropped whenever that hold ends: when it is removed, also by I15 or I39 when they record another pull request, which remove the hold with it, and when the holds are cleared (R40, I18, I24, I34), so that invariant 9 holds after every `apply`; a later reopen of the old number matches no row and is handled under R32 (decided by the maintainer on 2026-11-25, final check 2; the removal by I15 and I39 and the clearing (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability)) |
| `dispatch` | Absent, or the hash of the open `step_started` event |
| `turns` | Executor steps started for the issue, a count |
| `attempt` | Number of the current attempt, from 1 |
| `failures` | For each check name, the number of consecutive attempts on which it failed |
| `retries` | Failures of the open step, a count: executor failures and rejected results; reset at every `step_completed` and when a hold `executor_failure` is removed (R23) |
| `panel_repeated` | Whether the one repetition of the panel of the current review step is used (R8) |
| `verifiers` | The verifiers `(executor, holder)` of the lenses already dispatched in the current review step, and those of `build` and `counter_review` (R49) |
| `pull_request` | Absent, or `{number, head_sha, heads, checks, seen_checks, head_pending}` (`seen_checks` added (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability)); `head_sha` is the recorded head, the one meaning of "recorded head" in this specification (second counter-review S1); `heads` lists every head that a row records as the recorded head, in order: a head recorded again, as after a force-push back to an earlier head outside the engine, is appended again (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability), and a `pull_request_synchronized` at the recorded head appends nothing (`head_unchanged`) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); `checks` maps each check name to its latest conclusion at `head_sha`, after each run is applied: a `cancelled` conclusion leaves the entry of its check unchanged (R38); `head_pending` is true from a failed required check (I20) until the new head is observed (I21, I22, I39, I41, I43; I41 and I43 added (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability)), and while it is true I44 applies no row of the checks (second counter-review B5) |
| `pending_checks` | For each head of the pull request not yet observed, the conclusions of the check runs recorded at it (I47). When a row records that head as the head of the pull request (I15, I21, I22, I26, I39, I41, I43), its conclusions are applied to `checks` as the field `seen_checks` says and the entries of earlier heads are dropped (R37; decided by the maintainer on 2026-11-25, second counter-review B4) |
| `seen_checks` (member of `pull_request`) | For each head of `heads` other than the recorded head, the conclusions that `checks` held when that head was last the recorded head, with the check runs at that head that arrived while it was not the recorded head applied over them (I23) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); conclusions are kept per head. It is the one rule for the checks of a recorded head: when a row records a head `h` (I15, I21, I22, I26, I39, I41, I43), `checks` is first kept in `seen_checks` at the head it replaces, then `checks` becomes the entry of `seen_checks` at `h`, removed from it, or empty when `h` was never recorded, and the conclusions of `pending_checks` at `h` are applied over it as runs (R38). A head that returns, as after a force-push back, gets back the conclusions recorded at it, so that no issue waits for checks that a CI will not run again (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability) |
| `changed_paths` | The paths of the latest `branch_changes_observed` and the head they were observed at |
| `verified_head` | Absent, or the head named by the latest passing `verification_result` (I10); `review` needs `changed_paths` at this head (I3) |
| `pull_request_step_completed` | Whether a `step_completed` of the step `pull_request` is recorded for the issue; set by I44 and never cleared, also when the pull request is closed and cleared (I25). R22 and I31 read it (decided by the maintainer on 2026-11-25, second counter-review check N-S2) |
| `pull_request_pass_completed` | Whether the `pull_request` step of the current pass has completed; set by I44, cleared when the issue enters `pull_request` from `verify` or `review` (I10, I13, I48, and the move of R49 at the removal of the last hold), which starts a new pass, and kept when it returns from `merge` (I22) or by a reopen (I26) while the issue is at `pull_request` or `merge`, which continue the same pass; a reopen in an earlier state leaves the issue in that state, and its next entry to `pull_request` clears the field (final check, decided by the maintainer on 2026-11-25); the state is the one at the reopen, not at the close (final check 2). It is not cleared at I15 or at the dispatch of the step (I3): the pull request may be observed after I44, and before the dispatch a second pass must already be ready. The table Ready work and lanes reads it, so that no issue waits for an external event that never comes (decided by the maintainer on 2026-11-25) |
| `no_unit_acknowledged` | Whether an approver has answered the question of I46 that the task has no coverage unit; set by that `question_answered`, which can only happen at `review`, since any move out of `review` withdraws that question and removes its hold (I43, I48; (final check, decided by the maintainer on 2026-11-25)); cleared when the issue leaves `review`. While it is set, the removal of the last hold moves the issue to `pull_request` (R49, table Holds; decided by the maintainer on 2026-11-25, second counter-review check N-S2) |

### Invariants

Checked by `State::check_invariants` after every `apply` in the tests (R56, AC56):

1. An issue at `merge`, `done` or `superseded` has no checkout and no dispatch.
2. An issue has a dispatch only in a state from `claim` to `pull_request`, and at most one.
3. An issue has no two holds with the same `(reason, gate)`.
4. An issue at `done` or `superseded` has no hold and no pending gate.
5. No lane has two issues in states from `claim` to `merge`.
6. A checkout names an open session, and two issues never share a checkout of two sessions.
7. `attempt` is at least 1, and no attempt starts once the failed attempt number is at least `limits.attempts`; no retry starts once `retries` is at least `limits.executor_retries`. A `limits_set` that lowers a limit below the current count is legal (R45), so the counts are not bounded by the current limits (decided by the maintainer on 2026-11-25, second counter-review S7).
8. The last event `(seq, hash)` of the state is the event last applied.
9. An issue has `closed_pull_request` only while it holds `pull_request_closed` (final check 2).
10. While a pull request is recorded, its recorded head is the last entry of its `heads` (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability).

### Named conditions

A condition that several rows, requirements or sections use is defined once here, as one named
predicate of the core, and cited by its name; no row restates it (R55; decided by the maintainer
on 2026-11-28, final check 5; criterion: stability and maintainability). They read the state of
one issue after the input is applied where they say so, and nothing else. A selector or a guard
that cites one of them adds only what is its own.

| Name | Holds when | Cited by |
| --- | --- | --- |
| `new_head(h)` | `h` differs from the recorded head. A head already in `heads`, as after a force-push back, is a new head when it is not the recorded head, and is decided like any other new head; a `pull_request_synchronized` at the recorded head is not new and records `input_ignored` (`head_unchanged`) (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning) | R37, I21, I22, I26, I39, I41, I43, section Errors (`head_unchanged`) |
| `stale_head(h)` | `h` is a head of `heads` other than the recorded head (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability) | R37, section The functions of the core, I10, I23, section Errors (`head_stale`, `result_head_mismatch`) (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning) |
| `at_verified_head` | A pull request is recorded and its recorded head equals `verified_head` | R38, I16, I17, I44, notes on the table Issue transitions |
| `moved_after_verify` | The pull request moved after `verify`: a pull request is recorded, `verified_head` is in `heads`, and the recorded head differs from `verified_head` | R37, R38, section The functions of the core (the shared step of `apply`), I10, I13, I16, I39, I44, I48, section Errors (`result_head_mismatch`) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability) |
| `verified_head_unpublished` | The verified head is not yet published: `verified_head` is set and is not in `heads`; it holds when no pull request is recorded | R38, section The functions of the core, I12, I16, I20, I39, I51 (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability) |
| `required_checks_green` | Every required check of the recorded policy is `success` in `checks`, which a row decided on a check run reads after the run is applied (second counter-review B3); it holds when the policy lists no required check (I39, final check 2) | R38, R39, section Gates and approval states (merge gate), I16, I17, I39, I51, the introduction and the notes of the table Issue transitions, section Errors (`checks_not_green`) (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning) |
| `required_check_failed` | A required check of the recorded policy is `failure` or `timed_out` in `checks`, which a row decided on a check run reads after the run is applied | I12, I20, I42, I51, notes on the table Issue transitions |

While `verified_head` is set and a pull request is recorded, exactly one of `at_verified_head`,
`moved_after_verify` and `verified_head_unpublished` holds, since the recorded head is the last
entry of `heads` (invariant 10). While the recorded policy lists at least one required check,
`required_checks_green` and `required_check_failed` never hold together.

### Time

Time enters the core only as data, as one type `Timestamp`: whole seconds of UTC, written
`YYYY-MM-DDTHH:MM:SSZ` (decided by the maintainer on 2026-11-25, counter-review item 9).

- `decide` takes `at`, the time the writer gives for the events of this input after the rule of
  SPEC-0003 R27; it is written as `recorded_at` of every event it returns, and no guard compares
  it with any other time.
- `due_events(state, now)` is the only function that compares a recorded time with the current
  time. The runtime calls it, and appends what it returns under the lock, at the later of `now`
  and the `recorded_at` of the last event, before it decides any input that changes state:
  command, result or observation (R59); a read never calls it.
- The lease of a session, its end and its renewal are defined once, in SPEC-0003 section Clock
  times (R46); its length is `limits.lease_minutes` of section Limits and budgets.

### Input classes

Every input belongs to one class (R4); the class of each input is given by the table Inputs of
section Events. The class decides the cause recorded, how staleness is
detected and what happens when the input does not fit the state.

| Class | Sent by | Carries | Cause recorded (R3) | When it does not fit the state |
| --- | --- | --- | --- | --- |
| Command | Runtime or agent, through a command (SPEC-0004) | `expected_revision`, except the commands of the table Subjects of commands that carry none | `input_hash` | Refused (R6, R18, R41); nothing recorded |
| Result | Runtime, for an open dispatch: executor output, check results, a council report or a plan | `dispatch` | `dispatch` | Stale dispatch: refused, only its cost recorded (R21). Invalid, of a kind or outcome its step does not accept, or failing a guard: `result_rejected` (R18, R23), because model output that does not validate becomes an error event (ADR 0003) |
| Observation | Adapters: tracker, git, plan; persons act through the tracker (ADR 0012) | `external_id`, `actor` when a person acts | `external_id` | Never refused for its state (R32); duplicates ignored (R33); unauthorised actors recorded as `input_ignored` (R14) |

The ledger records what happened, not what was asked: an accepted input is recorded through the
events it causes, and a refused command or a stale result is not. An observation always causes
at least one event, so that its `external_id` is recorded; one that changes nothing is recorded
as `input_ignored` with the code `no_effect`, and one that fails a guard of its row is recorded as
`input_ignored` with the code of that guard, as `actor_not_authorised` (R14) and `head_unchanged`
(R37) are (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and
maintainability).

Persons act only through the tracker. The tracker adapter turns a comment, a review or a label
change of an authenticated handle into an observation whose `actor` is that handle, in lower
case (SPEC-0005, SPEC-0007); the core compares the handle with the recorded approvers by exact
spelling (R44). The commands a person runs locally, such as `wayloop init` and `wayloop ledger
recover`, follow SPEC-0003 section Person-only commands: they are not exposed through the MCP
server, the SDKs or tool definitions.

### The functions of the core

```text
decide(state, input, at)                   -> Ok { events: [event] } | Refused { error_report }
apply(state, event)                        -> state
due_events(state, now)                     -> [event]
next_steps(state, integrity, free_workers) -> { actions, ready, stops }
genesis(configuration, ledger_id, at)      -> Ok { events: [event] } | Refused { error_report }
```

- `genesis` is the decision of `wayloop init` (R53), the one input that has no state to decide
  on (decided by the maintainer on 2026-11-25, second counter-review S2). It validates the
  configuration given to `wayloop init` (R44, R52, R53, section Names of a checkout, lanes, and
  the budgets of SPEC-0003 R37) and returns the three finished events `ledger_created`, the first
  `limits_set` and the first `policy_set`, with `seq` 0, 1 and 2, the first with 64 zeros as
  `prev_hash` (SPEC-0003 R2, R57), every `recorded_at` equal to `at`; or a refusal with every
  error found, in one pass. `wayloop init` is a command, so each event carries as its cause (R3)
  the `input_hash` of the configuration given, its canonical JSON. Like the other functions it
  reads no clock, file or environment: the person-only command of SPEC-0003 reads the file and
  the clock and gives the values.

- `decide` validates the input, evaluates the guards and returns the events in the order they
  are recorded, which is the order of the column Recorded of its row (decided by the maintainer
  on 2026-11-25, counter-review item 7). Each event is finished: `decide` assigns its `seq`, its
  `prev_hash`, its `recorded_at` and its `hash` from the last event `(seq, hash)` of the state
  (R1), so that a gate or a dispatch is named by the hash of its event inside the same output.
  A refusal is the `ErrorReport` of `wayloop-schemas` (ADR 0009 C3, ADR 0030 G1); for a command
  it reaches the caller as the refused outcome of its envelope (`Outcome::refused`, SPEC-0004
  R18), and no type of the core repeats its shape. It is total: every pair of state and input
  gives events or a refusal, never a panic. Each event it returns is applied before the next one
  is computed, so that `apply(apply(s, e1), e2)` is the state after the input.
- `apply` is the only way the state changes (R1). It is total over the kinds of the catalogue of
  SPEC-0003 and records each event as a fact: it never refuses and never panics, whatever the
  sequence, including an event that names an issue it does not know or a release of a checkout
  that is absent (R57). It is not idempotent: it increments counters, and the loader alone
  guarantees that each event is applied once, by checking that `seq` follows on (decided by the
  maintainer on 2026-11-25, counter-review item 8). A replay is a fold of `apply` (R2); the
  events carry everything the fold needs, including the tier inputs, the plan and the policy.
  After applying any event that leaves an issue at `pull_request` with no open dispatch,
  `head_pending` false and `moved_after_verify` holding (section Named conditions), `apply` runs
  the move of I39 as one shared step, written once and not repeated per event kind; that move
  records no event of its own, since every input of it is recorded (decided by the maintainer on
  2026-11-25, final check 3; the condition `moved_after_verify`, final check 4; the clause on the
  order of the heads dropped and the condition named, decided by the maintainer on 2026-11-28,
  final check 5; criterion: stability and maintainability). When `verified_head_unpublished`
  holds, the head that `verify` passed is not yet on the pull request: the local branch is ahead
  of the pull request, or has diverged from it after a push outside the engine observed during
  `verify` (I41). The step does not apply, and the `pull_request` step publishes that head (I21);
  this is also the case of a head that the result of I44 names and that is not yet observed. The
  `pull_request` step never force-pushes: the runtime reports a push that the tracker rejects, as
  for a diverged branch, as `executor_failure` with `error`, never as a `completed` result, and
  I28 or I29 decides it; a `completed` result that names a head other than `verified_head` while
  `moved_after_verify` does not hold is rejected with `result_head_mismatch` (I44) (decided by the
  maintainer on 2026-11-28, final check 5; criterion: stability and maintainability; the
  condition widened (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability)). While
  `verified_head_unpublished` holds, a check run at the recorded head only updates `checks`
  (I51), so that no check of a head `verify` did not pass moves an issue whose verified head
  waits to be published (decided by the maintainer on 2026-11-28, final check 5; criterion:
  stability and maintainability). Bound: no path between `verify` and `pull_request` repeats
  without counting a turn, an attempt or a retry of `limits.executor_retries`, unless each
  repetition is caused by a new external head: a head other than `verified_head` that an actor
  outside the engine pushed and the tracker reported, never a head named by a result (AC86 E5).
  `verify` cannot pass at a head `h` for which `stale_head(h)` holds, nor at the recorded head
  while `head_pending` is true (I10, Q23); unless
  `moved_after_verify` holds, which only a new external head makes true, the result of the
  `pull_request` step names `verified_head` as the head on the branch after the step, or it is
  rejected (I44); each rejection counts a retry, and the retries end in the hold
  `executor_failure` that a person sees (I28, I29) (decided by the maintainer on 2026-11-25,
  final check 4; corrected by the maintainer on 2026-11-28, final check 5, and on 2026-11-28,
  final check 6; criterion: stability and maintainability). The Bound holds without exception:
  after a failed required check, the next head that reaches `pull_request` is a new head, pushed
  by `build` (I41) or published by the `pull_request` step (I21, I22), which clears
  `head_pending` (Q23) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability).
- `due_events` returns the events due at `now`, in the order of section Ready work and lanes.
- `next_steps` changes nothing and takes no time (R5). `integrity` is the value the loader gives
  after verifying the chain: `valid`, `broken` or `regressed` (SPEC-0003 R4, R49); a state
  rebuilt from the valid prefix of a broken ledger cannot know it is broken, so the loader tells
  it (decided by the maintainer on 2026-11-25, counter-review items 2 and 3). `actions` lists
  what the runtime may start now, each of kind `run_step`, `merge`, `run_council`,
  `generate_plan`, `reconcile` or `claim`; `ready` lists ready issues that get no action for
  lack of workers; `stops` lists the stop reasons (R42). The runtime turns an action into a
  command; it never chooses among actions (ADR 0006: the core decides, the runtime executes).
- The same arguments give the same output, byte for byte in canonical JSON (constitution II).

### Configuration in the state

Approvers, limits, budgets and policy come from the state (R7), so that a replay never depends
on the configuration of the machine that replays.

- `wayloop init`, run by a person at an interactive terminal, records the first `limits_set`,
  with the explicit list of approvers it is given, and the first `policy_set`, each with that
  person as `approved_by` (R44). Agents, bots and the account of the runtime are never
  approvers; `wayloop init` refuses an empty list with `approvers_empty` and a list that holds
  one handle twice with `approver_duplicate`.
- `run_start_requested` carries the effective configuration (ADR 0010) and the account of the
  runtime. `decide` compares it with the recorded one (R45), key by key, under the table
  Direction of a configuration change. The tightening changes are recorded at once in
  `limits_set` or `policy_set`. The loosening changes open one gate of kind `configuration`
  whose `gate_opened` carries the keys that loosen and their proposed values, never the whole
  configuration and never a file (decided by the maintainer on 2026-11-25, counter-review items
  10 and 11). Only an already recorded approver resolves it, and its approval records
  `limits_set` or `policy_set` with those keys applied on top of the configuration recorded at
  the time of the approval, with that approver as `approved_by`; a later tightening is therefore
  never undone. A new `run_start_requested` withdraws every configuration gate still pending,
  with the reason `configuration_replaced`. A configuration that removes every approver is
  refused with `approvers_empty`.
- `run_started` records the account of the runtime (R46). While that account is an approver, the
  engine proposes nothing: the runtime would otherwise approve its own work. Before the first
  `run_started`, no account is known, and the engine proposes nothing either (R46, decided by the
  maintainer on 2026-11-25, counter-review item 15).
- The plan enters the state through `plan_observed`, which the plan adapter emits from the
  tracker and the repository: items with their type, status, links, area and dependencies, and
  the active sprint with its lanes. It carries the artifact kinds and links that phase and
  readiness read (decided by the maintainer on 2026-11-25, counter-review item 19): briefs;
  council reports with their brief; gate issues with their subject; milestones with their
  council report; epics with their milestone; stories with their epic; tasks with their epic,
  milestone, story, cited specifications and requirements, dependencies and area;
  specifications with their status and, for an approved one, its coverage units; and the sprint
  with its lanes. The first `plan_observed` after `ledger_created` is the baseline and is taken
  as it is; it records `coverage_planned` for every approved specification it holds (SPEC-0003
  R14; decided by the maintainer on 2026-11-25, counter-review item 54).
- Later observations follow three rules (decided by the maintainer on 2026-11-25, counter-review
  items 16, 17 and 18). A plan is applied only when its last part has arrived, so that readiness
  never reads half a plan; the parts are kept apart in the state until then, and parts of two
  plans never mix, because each part names its plan. A new item is taken in `draft`, or in the
  status the ledger already recorded for its identifier, as when a roadmap gate approved it
  before its tracker item existed (SPEC-0001 R25). A status that differs from the state is not
  taken: the ledger is the authority on statuses (SPEC-0001 R17); `decide` records
  `reconciliation_required` with the code `status_conflict` for an item only when the observed
  status equals neither the current nor the previous status that the ledger recorded for it,
  since the tracker adapter writes a status after the engine records it. Statuses change through
  gates, person requests and the transitions of R43.
- The paths changed on a branch enter through `branch_changes_observed`, which the git adapter
  emits for the head of the branch. The engine computes the tier from them (R25); the agent
  never reports its own tier. The changed paths of a head are every path added, modified or
  deleted relative to the base of the branch, and both the old and the new path of a renamed
  file, so that a deletion or a rename of a security-sensitive file is seen (R66) (#372, B3 and
  point 7, decided by the maintainer on 2026-11-28).
- The default branch is the branch that the tracker reports as the default of the repository
  (SPEC-0005), the branch of SPEC-0001 R23. The tracker and git adapters report
  `pull_request_merged` and `default_branch_pushed` only for merges and pushes into it.
- The autonomy of the loop is part of the recorded policy (SPEC-0021): the profile
  `autonomy_profile`, the overrides `waived_gates` and `kept_gates`, and
  `security_sensitive_paths`. The engine computes the effective set of person gates from the
  latest `policy_set` (R7, R60), never from the file; every `gate_waived` names the revision it
  was decided under and the approver of that revision (R17) (#372, ADR 0032 D1 and D4, decided by
  the maintainer on 2026-11-28). A revision that only narrows keeps the approver of the revision
  it narrows (R45, B5). The members of the autonomy take their defaults only at `genesis` (R53);
  a member absent from a later run is unchanged (#372, B10, decided by the maintainer on
  2026-11-28).

The policy is flat (#356, decided by the maintainer on 2026-11-28): every member of the policy
is a value or a list of flat entries at its root, so that the policy carried by `gate_opened` of
kind `configuration` stays within the four levels of objects of ADR 0009 C4 (event, `payload`,
`configuration`, an entry of a list). The members of ADR 0032 follow that rule: the profile is a
value at the root, and each override is a flat entry `{kind, tiers, categories}` of one of two
lists at the root, `waived_gates` (the entries of #356, which remove a gate class) and
`kept_gates` (which add one), where `tiers` is required for `merge` and `categories` for
`question`, each absent otherwise. ADR 0032 D1 wrote one member `autonomy` with a `profile` and
an ordered list `overrides`; a nested `autonomy` would put its overrides at a fifth level, and
an ordered list would break the sorted lists of #356, so the form is flat, with a conflict
between the two lists refused instead of resolved by order (#372, Q24 and M4, decided by the
maintainer on 2026-11-28; recorded as an amendment of ADR 0032 D1).

Direction of a configuration change (decided by the maintainer on 2026-11-25, counter-review
item 12). A change listed in the second column is recorded at once; every other change, a change
of a key that no row lists included, counts as loosening and needs the configuration gate.

| Key | Tightening, recorded at once | Loosening, through the gate |
| --- | --- | --- |
| `approvers` | Removing a handle, while one remains | Adding a handle |
| `limits.turns_per_issue`, `limits.attempts`, `limits.same_failure`, `limits.executor_retries`, `limits.lease_minutes`, `limits.waived_roadmap_changes` | Lowering, within the minimum of section Limits and budgets | Raising |
| `budgets.council`, `budgets.planning`, `budgets.sprint`, `budgets.milestone` | Lowering, within the minimum | Raising |
| `ledger_budgets` (SPEC-0003) | Lowering, within the bounds of SPEC-0003 R37 | Raising |
| `policy.areas` | Raising the tier of an existing area | Adding, removing or renaming an area; changing its paths; lowering its tier |
| `policy.path_tiers` | Raising the tier of an existing pattern | Adding, removing or changing a pattern; lowering its tier |
| `policy.skips` | Removing a skip | Adding a skip |
| `policy.autonomy_profile` | A move to a narrower profile, in the order `supervised`, `critical`, `delegated` from the narrowest | A move to a wider profile (#372, ADR 0032 D3, decided by the maintainer on 2026-11-28) |
| `policy.waived_gates` | Removing an entry, or a tier or a category of an entry | Adding an entry, or a tier or a category of an entry (#356 and #372, ADR 0032 D3, decided by the maintainer on 2026-11-28) |
| `policy.kept_gates` | Adding an entry, or a tier or a category of an entry | Removing an entry, or a tier or a category of an entry (#372, ADR 0032 D3, decided by the maintainer on 2026-11-28) |
| `policy.security_sensitive_paths` | Adding a path | Removing or changing a path (#372, ADR 0032 D3, decided by the maintainer on 2026-11-28); removing `wayloop.toml` is refused under R52 (#372, B3, decided by the maintainer on 2026-11-28) |
| `policy.required_checks` | Adding a check | Removing or renaming a check |
| `project_name` | None | Any change: it names the worktrees of the issues claimed after it, while the issues claimed before keep their names (section Names of a checkout) (decided by the maintainer on 2026-11-25, second counter-review N5) |

### Names of a checkout

The engine derives the branch and the worktree of an issue at its first claim and records them
in `checkout_acquired`; later claims of the issue reuse them (R20; decided by the maintainer on
2026-11-25, counter-review item 28). The branch is the output of the producer of SPEC-0001 R11
for the type, the issue and the title of its task. The type is the member `branch_type` of the
task (SPEC-0001, Task, as amended), and `feat` while the task has none, until that member is built
(decided by the maintainer on 2026-11-25; the member named `branch_type`, not `type`, because
`type` already names the artifact type of an item of `plan_observed`: decided by the maintainer
on 2026-11-25, second counter-review B10). The worktree is named `<project>-<issue>`, where
`<project>` is the name of the project (decided by the maintainer on 2026-11-25). The name is the
key `project.name` of `wayloop.toml`, given to `wayloop init`, which refuses it with
`project_name_invalid` when it is absent (reason `missing`) or not a slug of SPEC-0001 R11, one
to five words of `[a-z0-9]+` joined by single hyphens (reason `syntax`, with the slug that the
producer of SPEC-0001 R11 gives for it in `fix`, except when the producer gives its fallback
`work` because nothing of the name is left, where no `fix` is given: decided by the maintainer on
2026-11-25, second counter-review N4); the first `policy_set` records it as `project_name`,
so that a replay never depends on the configuration file (R7) (decided by the maintainer on
2026-11-25, Q21). The result of the step `claim` reports
the names the runtime prepared, and a name that differs is `result_rejected` with
`checkout_mismatch`, so that the core never trusts a name it did not derive.

### Project phase

The phase is a function of artifact statuses, evaluated in this order; the first row that
holds gives the phase (R47). Deriving it, instead of storing it, keeps it consistent with the
artifacts by construction, and lets a project adopt Wayloop with an existing roadmap: it starts
in `delivery`.

An open brief is an approved brief, not superseded, for which no milestone generated from one of
its council reports is `approved`, `implementing` or `done`. Several briefs may be open at once;
each is a subject of its own.

| Phase | Holds when |
| --- | --- |
| `delivery` | At least one milestone is `approved` or `implementing` |
| `planning` | An open brief has an `approved` council report |
| `council` | A brief is open |
| `complete` | At least one milestone is `done` |
| `intake` | Otherwise |

A project in `complete` returns to `council` when a new brief is approved: the phase is derived,
so it never reaches a state without a way out.

Project transitions (each records `phase_changed` when the derived phase changes):

| # | From | Input (class) | Guard | Actor | To | Recorded |
| --- | --- | --- | --- | --- | --- | --- |
| P1 | Any | `brief_submitted` (observation) | Brief valid (SPEC-0001), in `draft` (`subject_invalid`) | Person | Same | `gate_opened` (kind `brief`) |
| P2 | Any | `approval` approving the brief gate | G2 | Person | Derived: `council` unless `delivery` holds | `approval_recorded`, `gate_resolved`, `artifact_status_changed` (brief `approved`, gate issue `done`), `phase_changed` |
| P3 | Any | `project_step_requested` (command), step `council` or `plan` | R48 applies to the subject (`project_step_not_applicable`); budget of the step kind for the brief not exhausted (`budget_exhausted`); no open project dispatch for the subject (`dispatch_open`) | Engine | Same | `step_started` (project dispatch) |
| P4 | Any | `council_report` (result) | Dispatch current; report valid, its brief open (`subject_invalid`) | Agent | Derived | `step_completed`, `gate_opened` (kind `council_report`) |
| P5 | Any | `approval` approving the council report gate | G2; every question answered (SPEC-0001) | Person | Derived: `planning` | `approval_recorded`, `gate_resolved`, `artifact_status_changed` (report `approved`, gate issue `done`; second counter-review check N-S3), `phase_changed` |
| P6 | Any | `plan_proposal` (result) | Dispatch current; every item valid (SPEC-0001), at least one milestone, from the approved report, its brief open (`subject_invalid`) | Agent | Derived | `step_completed`, `gate_opened` (kind `roadmap`) |
| P7 | Any | `approval` approving a `roadmap` or `roadmap_change` gate that approves a milestone, carrying the content of the proposal | G2; the SHA-256 of the content carried equals the `proposal` of the gate (`proposal_hash_mismatch`) | Person | Derived: `delivery` | `approval_recorded`, `gate_resolved`, `artifact_status_changed` for each item, `phase_changed` |
| P8 | Any | `approval` rejecting a `council_report` or `roadmap` gate | G3 | Person | Derived | `approval_recorded`, `gate_resolved` (`rejected`), `artifact_status_changed` (report or plan items to `superseded`; for a `council_report` gate, its gate issue to `superseded`, second counter-review check N-S3); stop `rejected_awaiting_input` (R12) |
| P9 | Any | `unblock_requested` on a brief with a rejected report or plan | Actor is an approver (`actor_not_authorised`) | Person | Same | `subject_resumed` naming the brief; R48 applies again |
| P10 | `delivery` | `status_change_requested`: milestone to `done` (gate met) | SPEC-0001 transition allowed (`transition_refused`); actor is an approver | Person | Derived: `complete` when no milestone remains `approved` or `implementing` | `artifact_status_changed`, `phase_changed` |
| P11 | Any | `status_change_requested`: a brief or council report to `superseded` | SPEC-0001 transition allowed (`transition_refused`); actor is an approver | Person | Derived | `artifact_status_changed`, `gate_withdrawn` for its gates, `phase_changed` |
| P12 | Any | `project_step_requested`, step `reconcile`, then `roadmap_change_proposal` (result) | For a reconciliation that belongs to no milestone, a sprint is active (`no_active_sprint`; the request is refused and nothing is recorded (decided by the maintainer on 2026-11-25)); dispatch current; change valid against the current plan (`plan_changed`) | Agent | Same | `step_started`; then `step_completed`, `gate_opened` (kind `roadmap_change`) |
| P13 | Any | `pull_request_merged` (observation) of a pull request merged into the default branch that is not the closing pull request of a non-terminal planned issue (a pull request without issue, of a gate issue or of a dependency update, or one whose issue is `done` or `superseded`); or `default_branch_pushed` (observation) | None | Any (fact) | Same | `pull_request_merged` for a merge; `coverage_stale` for each unit of R51; `reconciliation_required` (`merged_after_end`) when the issue is `done` or `superseded` (I36); `input_ignored` (`no_effect`) when nothing else is recorded |

P4 and P6 run from any phase, because P3 runs in any phase and `delivery` takes priority in the
derivation: a second brief approved during `delivery` gets its report and its plan (decided by
the maintainer on 2026-11-25, counter-review item 21). P9 records `subject_resumed`, a kind of
its own, because `issue_unblocked` removes a hold of an issue and a brief has no hold (decided by
the maintainer on 2026-11-25, counter-review item 23). An approval or an answer on the tracker
that fails a guard of a project transition is recorded as `input_ignored` with the code of the
guard (G6), because an observation is never refused; an observed status change that SPEC-0001
does not allow is recorded the same way with `transition_refused` (decided by the maintainer on
2026-11-25, counter-review item 64).

The questions of a council report are answered by an `answer` that names the report gate and
the identifier `Q<k>` of the question; it may wait until the phase machine is built (decided by
the maintainer on 2026-11-25, counter-review item 24).

Reconciliation (SPEC-0007 R3) runs in any phase. Its proposal opens a gate of kind
`roadmap_change`, and the change is applied by the `gate_resolved` that approves it, through the
`artifact_status_changed` events it records (SPEC-0007 R4). The survey (SPEC-0010, SPEC-0011)
may run in any phase and changes no phase by itself.

P13 keeps the coverage true for every change of the default branch, not only for planned issues
(R51, SPEC-0003 R16, Q12 of SPEC-0003). A push to the default branch is covered by the same rule
when the git adapter observes it as `default_branch_pushed`; a push it does not observe makes no
unit stale, which the guide of the adapter states as a limit.

### Gates and approval states

A gate is a pending decision of a person (constitution IV as amended by ADR 0032, ADR 0012). An
approval state opens a gate when its gate class is in the effective set of person gates of the
recorded policy (R13, R60), and is waived under R17 otherwise (section Autonomy profiles). The
loop cannot pass an open gate: no transition resolves a gate without an input from a recorded
approver (R14), and `next_steps` proposes no action that depends on a pending gate (R13); every
other action is proposed (R64). The identity of a gate is the hash of its `gate_opened` event.

Approval states:

| Gate kind | Opened when | Subject guards checked on approval | Effect of `approved` | Effect of `rejected` |
| --- | --- | --- | --- | --- |
| `brief` | A brief is submitted (P1) | Brief valid (`subject_invalid`) | Brief `approved` (P2) | Brief stays `draft`; its gate issue moves to `superseded`; a new submission opens a new gate |
| `council_report` | A report is returned (P4) | Every question answered (`question_unanswered`) | Report `approved` (P5) | Report `superseded`; stop `rejected_awaiting_input` (P8) |
| `roadmap` | A plan proposal is returned (P6) | Every item valid (`subject_invalid`); the content carried matches the proposal (`proposal_hash_mismatch`) | Items `approved` (P7) | Items `superseded`; stop `rejected_awaiting_input` (P8) |
| `roadmap_change` | A reconciliation proposal is returned (P12) | Change applies to the current plan (`plan_changed`); the content carried matches the proposal (`proposal_hash_mismatch`) | Change applied (SPEC-0007 R4) | Nothing changes |
| `specification` | `specification_submitted` for a specification in `draft` or `surveyed` | Specification valid (`subject_invalid`) | Specification `approved`; `coverage_planned` with the coverage units of its active requirements (SPEC-0003 R14) | Stays as it was |
| `merge` | An issue reaches `merge` and the effective policy keeps its gate class, the tier at the recorded head, or a changed path is security-sensitive, or the pull request uses a rule waiver that no recorded approver gave (I16, R60, R66) | `required_checks_green` (section Named conditions) (`checks_not_green`) | The merge may happen; `done` follows the merge (I18) | Issue to `build`, attempt ended (I19) |
| `configuration` | A run starts with a wider configuration (R45) | The proposal still differs from the recorded configuration (`configuration_unchanged`) | `limits_set` or `policy_set` with the proposed keys on top of the recorded configuration | Recorded configuration kept |
| `question` | An agent or the engine raises a question (table Questions) | For `repeated_failure`: answer `retry` or `stop` (`option_unknown`) | Not applicable: resolution `answered` | Not applicable |

A gate of kind `specification` has no gate issue, since a gate issue names only a brief or a
council report as its subject. It is approved by the observed merge, by a recorded approver, of
the pull request that sets the specification to `Approved`: the tracker adapter reports that
merge as an `approval` of the gate, with the person who merged as actor, and G2 records
`approval_recorded` and `gate_resolved`. A merge by an account that is not a recorded approver
is `input_ignored` with `actor_not_authorised`, and the gate stays pending (decided by the
maintainer on 2026-11-25, Q14). Where the class `specification` is waived, the approval state
of a specification is that observed merge, whoever merged, and not its submission:
`specification_submitted` opens no gate, and at the merge G7 applies when the specification is
valid and has no open question, otherwise G1 opens the gate, which only an `approval` of a
recorded approver resolves (G2) (#372 point 10 and Q32, decided by the maintainer on
2026-11-28). It is outside the slice of `plan.md`.

Gate transitions:

| # | From | Input | Guard | Actor | To | Recorded |
| --- | --- | --- | --- | --- | --- | --- |
| G1 | (none) | Subject reaches an approval state | None | Engine | `pending` | `gate_opened` |
| G2 | `pending` | `approval` with decision `approve` | Actor is a recorded approver (`actor_not_authorised`, R14); subject guards (R15) | Person | `resolved`, resolution `approved` | `approval_recorded`, `gate_resolved`, then, when the gate has a gate issue, `artifact_status_changed` (gate issue to `done`) |
| G3 | `pending` | `approval` with decision `reject` | Actor is a recorded approver (`actor_not_authorised`) | Person | `resolved`, resolution `rejected` | `approval_recorded`, `gate_resolved`, then, when the gate has a gate issue, `artifact_status_changed` (gate issue to `superseded`) |
| G4 | `pending`, kind `question` | `answer` | Actor is a recorded approver (`actor_not_authorised`); for `repeated_failure`, the answer is an option (`option_unknown`) | Person | `resolved`, resolution `answered` | `question_answered`, `gate_resolved` |
| G5 | `pending` | Subject superseded; new head, failed required check or close of the pull request of a merge gate; issue `done` through a bypass; a new run for a configuration gate; the issue leaves `review` while the question of I46 is pending (`review_left`, I43, I48) (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) | None | Engine, on the trigger | `withdrawn` | `gate_withdrawn` with the reason; when the gate has a gate issue in `draft`, `artifact_status_changed` (gate issue to `superseded`); when the subject is superseded and has a replacement, `gate_opened` for the replacement subject |
| G6 | `pending` | `approval` or `answer` failing G2 to G4 | None | Any | `pending` | `input_ignored` with the code of the failure |
| G7 | (none) | Subject reaches an approval state whose gate class is not in the effective set of person gates (R60), outside the floor (R61) | Selector: the subject guards of the kind hold (R15), for `specification` also no open question, and for `brief` and `roadmap_change` the origin and the limit of R67 hold; otherwise G1 (#372, Q32, B1 and point 10, decided by the maintainer on 2026-11-28). The tier, for `merge`, computed by the engine at the recorded head (R25), no changed path security-sensitive and no rule waiver that no recorded approver gave (R66) | Engine, under the policy | No gate: waived; then the effect of `approved` of its kind (table Approval states), or for a question the effect of its resolution (R62) | `gate_waived` with the gate class, the subject, the question or the proposal, the profile, the policy revision, its approver, `critical` (R63) and, for a question, the resolution; then, for a question, the events of its resolution (table Resolution of a waived question), and for another kind the events of the row of the approval of its kind, without `approval_recorded` and `gate_resolved`, each person transition of SPEC-0001 with the engine as actor and this `gate_waived` as its reference (#372, ADR 0032 D4 and D6, decided by the maintainer on 2026-11-28) |

`gate_state` is `pending`, `resolved` or `withdrawn`; `resolution` is `approved`, `rejected` or
`answered`. A gate issue of SPEC-0001 is `done` when its gate is `approved`, and `superseded` when
its gate is withdrawn or rejected (decided by the maintainer on 2026-11-25, counter-review item
25; SPEC-0001 Gate issue, as amended); G2, G3 and G5 record that transition in their column
Recorded, so that AC54 compares complete rows (second counter-review S6). When the subject of a gate is superseded, G5 opens a new
gate for the replacement subject, as SPEC-0001 requires: the gate issue of a gate in `draft`
becomes `superseded` with `superseded_by` naming the new gate, and a gate issue in `done` stays
`done` (decided by the maintainer on 2026-11-25, counter-review item 25). How a person expresses
an approval or an answer on the tracker is decided by SPEC-0007; this machine consumes the
normalised observation.

Only an `approval` resolves the merge gate. A `pull_request_review_submitted` with the state
`changes_requested` at the recorded head, from an approver, rejects it (I19); any other review
has no effect and is recorded as `input_ignored` with `no_effect` (decided by the maintainer on
2026-11-25, counter-review item 47).

A merge waiver does not silence a person (#372, decided by the maintainer on 2026-11-29, review of #375, Q-A and Q-D):

- WHILE an issue is at `merge` after `gate_waived` of kind `merge` and before its merge is
  observed, a `pull_request_review_submitted` with the state `changes_requested` at the recorded
  head from a recorded approver applies I19 with no gate: the issue returns to `build` with the
  attempt counted, and `approval_recorded` and `gate_resolved` are not recorded, since no gate
  was opened; when the limits of R27 are reached, I12 applies as from I19.
- WHILE an issue is at `merge` after `gate_waived` of kind `merge` and before its merge is
  observed, a `waiver_used` of SPEC-0021 R7 for its pull request at the recorded head, given by an
  actor who is not a recorded approver (R66), withdraws the merge waiver: the engine records
  `gate_opened` of kind `merge`, the merge action is no longer proposed (R39), and only an
  approval of a recorded approver lets the merge proceed (I18).

A waiver (G7) follows ADR 0032, which generalises ADR 0029: an approval state is not a person
gate when the recorded policy waives its gate class. The person accountable is the approver of
the policy revision that holds the waiver, and `gate_waived` names both. A waiver is never
recorded as `approval_recorded`, `question_answered` or `gate_resolved`, and a policy change that
widens the autonomy passes the `configuration` gate (R45). Wherever a row of this specification
records `gate_opened` of a kind that a profile may waive (P1, P4, P6, P12, I12, I16, I27, I37,
I38, and the gate of kind `specification`), G7 applies in its place when the class is waived:
the row keeps its events before `gate_opened` and the effects that do not depend on the gate;
for a question, the resolution of R62 then decides the target, the hold and the events that
follow, as the table Resolution of a waived question gives them, instead of the hold `question`
and the `issue_blocked` of the row. This is the one rule for every such row, not repeated in
each (#372, ADR 0032 D4, decided by the maintainer on 2026-11-28).

Three effects of G7 follow from the rows it replaces (#372, decided by the maintainer on
2026-11-28):

- A waived `brief` or `council_report` moves its gate issue to `done` in the same decision, with
  the engine as actor, no `approved_by` and the hash of the `gate_waived` in the member `waiver`
  of the gate issue (SPEC-0001, Gate issue; Q32, and SPEC-0001 Q7). The status in the file of
  the brief or the report is written through a pull request, as after an approval (SPEC-0001
  R17).
- A waived `roadmap` or `roadmap_change` gate is decided in the same `decide` as the result that
  returns the proposal (P6, P12): `gate_waived` carries the `proposal` `{file, sha256}` as
  `gate_opened` would, and the items or the change applied are those of the validated
  `plan_proposal` or `roadmap_change_proposal` of that result, so that no content is read or
  carried afterwards and P7 has no hash to compare (Q33).
- A waived question carries the `question` of its `gate_opened`, its recommendation included,
  so that the option taken by `recommendation_taken` is read there and not repeated (#372 point
  3).

### Autonomy profiles

The recorded policy names one profile and its overrides (R60, section Configuration in the
state). A gate class is a gate kind of the table Approval states, refined where the kind has a
variant that matters: `merge` by tier and `question` by category (ADR 0032 D1). Table
Profiles, from the narrowest profile to the widest (#372, ADR 0032 D1, decided by the maintainer
on 2026-11-28):

| Gate class | `supervised` | `critical` | `delegated` |
| --- | --- | --- | --- |
| `brief`, `council_report`, `roadmap`, `roadmap_change`, `specification` | Person gate | Waived | Waived |
| `merge` of the tier `small` | Person gate | Waived | Waived |
| `merge` of the tier `substantial` | Person gate | Waived | Waived |
| `merge` of the tier `contract` | Person gate | Person gate | Waived, critical |
| `question` of the categories `repeated_failure`, `needs_validation` (raised by a tally, I38), `decision`, `methodology_choice`, `broken_plan`, `outside_worktree`, `invalid_tracker_block` | Person gate | Person gate | Waived, critical, with the resolution of R62 |
| `question` of the category `rollback_blocked` of SPEC-0023 (the class of `repeated_failure` for a rollback) | Person gate | Person gate | Waived, critical, with the resolution `stop`: the rollback stays held (SPEC-0023 R18) |
| Floor (R61): `configuration`; `question` of the categories `security_sensitive_action` and `irreversible_action`; `question` `needs_validation` of a task with no coverage unit (I46), which an override naming `needs_validation` never names (R52); `merge` with a security-sensitive changed path, `wayloop.toml` always among them, or with a rule waiver that no recorded approver gave (R66) | Person gate | Person gate | Person gate |
| The stop `rejected_awaiting_input` after a rejection (R12) | Person action | Person action | Person action |

- `supervised` is the behaviour without any waiver. The waiver of ADR 0029 is `supervised` with
  `waived_gates` holding `{kind: merge, tiers: [small]}`.
- The mark `critical` of `gate_waived` is true for every waived class that `critical` keeps as a
  person gate, whatever the profile in force (R63).
- The row `rollback_blocked` is written with SPEC-0023 (PR #374, open at the time of this
  amendment), which adds the category to `question_category` and the resolution `stop` to its
  question; whichever of the two pull requests merges second aligns the row with the other
  (#372, decided by the maintainer on 2026-11-29, review of #375, item 12).
- A gate class added to this specification later is added as a row of this table with its value
  for each profile, so that no class has an undefined default (ADR 0032, option (c)).
- The floor of R61 covers, in ADR 0032 D3, also every action that touches secrets, permissions,
  or performs a destructive or irreversible operation. The engine knows such an action only
  through the two question categories and the security-sensitive paths; it does not detect
  commands or tool calls. The guarantee against an action an agent does not declare is the
  confinement of the executor to its worktree and its tools (SPEC-0006), which no waiver widens
  (R62), and the default paths below, which keep a person at the merge of every change to the
  workflows, the permissions and the configuration of the project. This limit is stated in the
  guide of the profiles; a detection of other actions is a later rule of SPEC-0021 with its own
  specification (#372, Q29, decided by the maintainer on 2026-11-28).
- Default security-sensitive paths. When the person gives no `security_sensitive_paths`,
  `genesis` records the entries of one constant of `wayloop-core`, `DEFAULT_SECURITY_SENSITIVE_PATHS`,
  each a prefix in M1, sorted by code point, and lists `/policy/security_sensitive_paths` once in
  `meta.defaults_applied` (R53). The constant is derived from what decides whether a change is
  safe to merge without a person, and holds: `.github/` (the workflow definitions, which run the
  required checks, and the permission files of the repository); `wayloop.toml` (the project file
  of ADR 0010, which holds the policy, the approvers and `policy.required_checks`); the files that
  define and run the required checks: the task runner files `justfile`, `Justfile`, `Makefile`
  and `Taskfile.yml`, the folder `scripts/` that they call, the build manifests `Cargo.toml`,
  `pyproject.toml` and `package.json`, and the lint configuration `clippy.toml`, `rustfmt.toml`,
  `ruff.toml`, `deny.toml` and `.pre-commit-config.yaml`; and the instructions of the agents:
  `.agents/`, `AGENTS.md` and `CLAUDE.md`. A prefix that matches no file of the project matches
  nothing and costs nothing, so `genesis` reads no file and stays pure. Limit: a script outside
  `scripts/` that the task runner calls is not derived, and the person adds it with a tightening
  change. Removal follows the floor: removing `wayloop.toml` is refused with
  `policy_floor_not_waivable` (R52); removing any other path loosens and passes the gate of kind
  `configuration`, which is itself in the floor (R45, R61). Paths of a tracker other than GitHub
  are outside M1 (#372, B3, decided by the maintainer on 2026-11-28; the two first paths and the refusal code, #372, decided by the maintainer on 2026-11-28; the
  derivation of the other paths, #372, decided by the maintainer on 2026-11-29, review of #375, Q-B).
- Enabling. The profiles `critical` and `delegated`, and every waiver beyond `merge` of the tier
  `small`, are accepted only when the constant `ENABLED_AUTONOMY_PROFILES` of `wayloop-core`
  lists them; the pull request that delivers rollback (#370, SPEC-0023) widens it, together with
  the notifications of SPEC-0007 R10 (R65). The floor, the security-sensitive paths included,
  applies from the version that introduces it, also to the waiver of `merge` of the tier
  `small` (#372, Q28, Q30 and B9, decided by the maintainer on 2026-11-28).

Table Resolution of a waived question (R62), recorded in the member `resolution` of
`gate_waived`; the column Recorded lists the events after `gate_waived`:

| Category | Resolution | Effect | Recorded |
| --- | --- | --- | --- |
| `decision`, `methodology_choice`, `broken_plan`, `outside_worktree` | `recommendation_taken` | The recommendation of the question reaches the next brief of the issue; no hold; the issue stays in its state and its next dispatch is proposed as usual, counting a turn (R21), so that a question raised again is bounded by `limits.turns_per_issue` | Nothing |
| `repeated_failure` | `stop` | The issue stays at `build`, held with `stopped_by_policy`, so that a failing issue never retries without bound (E5); an approver removes the hold with `unblock_requested`, with the effect of the answer `retry` (table Holds) (#372, Q25 and point 6, decided by the maintainer on 2026-11-28) | `issue_blocked` (`stopped_by_policy`) |
| `needs_validation` raised by a tally (I38) | `uncovered` | The tally is read as `uncovered`, as I14: the issue to `build` with the attempt counted; when the limits of R27 are reached, I12 applies instead and its `repeated_failure` follows this table | `attempt_failed` (source `review`) |
| `needs_validation` raised because the task has no coverage unit (I46) | Not waivable | The gate is opened in every profile (R61): a waiver would pass work that no lens can verify | Not applicable |
| `invalid_tracker_block` | `no_answer` | For a block that names an issue, the hold `awaiting_valid_block`, removed by a valid `plan_observed` of the item or by an approver with `unblock_requested`; for a block that names no issue, no hold: the approvers are informed by the notification of the critical waiver (R63) only (#372, Q26 and point 5, decided by the maintainer on 2026-11-28) | `issue_blocked` (`awaiting_valid_block`), for a block that names an issue; nothing otherwise |
| `rollback_blocked` (SPEC-0023) | `stop` | The rollback stays held until an approver acts on it (SPEC-0023 R18); no issue of this specification changes | As SPEC-0023 K5 and its rows say |
| `security_sensitive_action`, `irreversible_action` | Not waivable | Floor (R61) | Not applicable |

### Sessions

A session is opened by `session_started` and closed by `session_ended` (SPEC-0003); it holds zero
or more checkouts. Session transitions:

| # | From | Input (class) | Guard | Actor | To | Recorded |
| --- | --- | --- | --- | --- | --- | --- |
| S1 | (none) | `session_start_requested` (command) | None | Runtime or agent | Open | `session_started` with the identifier of SPEC-0003 R47 |
| S2 | Open | `session_end_requested` (command) with a hand-over | Selector: the input carries a hand-over. Sender is the holder of the session (`checkout_not_held`); the session holds a checkout (`checkout_not_held`); hand-over valid (SPEC-0001 R22, `handover_input`) and within its budget (`handover_budget`) | Agent | Ended | `handover_recorded`, `checkout_released` (`handed_over`) for each checkout of the session by issue number, `session_ended` (`handed_over`) |
| S3 | Open | `session_end_requested` (command) without a hand-over | Selector: the input carries no hand-over. Sender is the holder of the session (`checkout_not_held`); the session holds no checkout, since a session that holds one ends only with a hand-over (`handover_input`, reason `missing`, at the pointer of the hand-over) | Agent | Ended | `session_ended` (`completed`) |
| S4 | Open | `lease_renewal_requested` (command, no revision) | Sender is the holder of the session (`checkout_not_held`); the session holds a checkout (`checkout_not_held`) | Runtime of the holder | Open, lease extended | `lease_renewed` |
| S5 | Ended `abandoned` | `handover_submitted` (command) by its last holder, for an issue it held | The lease of the session ended; no other session has claimed the issue since (`checkout_not_held`); hand-over valid and within its budget | Agent | Ended | `handover_recorded` with `late` `true` |
| S6 | Open | Due: the lease of the session ended (`due_events`), whether or not it holds a checkout | `now` not earlier than the end of the lease | Engine | Ended `abandoned` | For each checkout of the session, by issue number, the events of I31; then `session_ended` (`abandoned`) |

S3 lets a session that never held a checkout, or released every one before, end as `completed`
(decided by the maintainer on 2026-11-25, counter-review item 41). S5 is the late hand-over of
SPEC-0003 R12 as a row with its guards (decided by the maintainer on 2026-11-25, counter-review
item 42). S4 carries no revision: it applies to the session, not to an issue, so that an
observation on an issue during a step never makes a heartbeat stale (decided by the maintainer on
2026-11-25, counter-review item 60). Every heartbeat is a new renewal and extends the lease,
although its content, and so its `input_hash`, repeats: the retry rule of SPEC-0003 R52 does not
apply to `lease_renewal_requested` (decided by the maintainer on 2026-11-25, second counter-review
B8). The From column of S2 to S4 names only that the session is open; whether it holds a checkout
is a guard with a code (R6), so that every refusal has one code (second counter-review S4). S6
ends a session at the end of its lease whether or not it holds a checkout: a session that holds
none, such as one after I44, ends as `abandoned` `limits.lease_minutes` minutes after its latest
event that extends a lease (SPEC-0003 R46), so that open sessions do not pile up (decided by the
maintainer on 2026-11-25, second counter-review B12).

### Issue cycle

Issue states, in order. `Actor` is who does the work of the step; `Turn` says whether starting
it counts a turn (R21).

| `issue_state` | Meaning | Actor | Turn |
| --- | --- | --- | --- |
| `open` | Planned, never claimed | None | No |
| `claim` | First checkout in progress: branch and worktree being prepared | Engine | No |
| `reanalysis` | The issue, story, specification and code are read again | Agent | Yes |
| `counter_review` | A second agent looks for gaps; every objection ends in a ruling or a question | Agent | Yes |
| `checklist` | The checklist is generated from the specification and published | Agent, validated by the engine | Yes |
| `build` | Tests where they pay, then the code | Agent | Yes |
| `verify` | Deterministic checks decide | Engine | No |
| `review` | Verifiers by risk tier, one dispatch per lens, none of them the implementer or the counter-reviewer (R8, R11, R49) | Agent | Yes |
| `pull_request` | The pull request is opened or updated, then its required checks run | Engine | No |
| `merge` | Approval state: the merge gate is pending, approved or waived; the merge is awaited | Person, or the engine under a waiver (ADR 0032) | No |
| `done` | Closing pull request merged; terminal | None | No |
| `superseded` | Task superseded; terminal | None | No |

The values from `claim` to `merge` are the identifiers of `IssueStep` in `crates/wayloop-schemas`,
re-exported by `wayloop-core`, the `step` values of the hand-over (SPEC-0001). `issue_state` is
built from `IssueStep` plus `open`, `done` and `superseded` by one helper in `state.rs` of
`wayloop-schemas` that writes the schema from `IssueStep::ALL` (#355, decided by the maintainer on
2026-11-28), so that the steps are listed once (decided by the
maintainer on 2026-11-25, counter-review item 66). The descriptions of the steps in
`IssueStep` follow the column Meaning of this table; task T1 of `tasks.md` aligned the
description of `merge` with ADR 0029, and ADR 0032 leaves the column Meaning unchanged.

Issue transitions. `X` is any state from `claim` to `pull_request`; `N` is any non-terminal
state. The column From names issue states only, with the conditions on the pull request and the
dispatch that pick the row; a condition on the checkout is a guard (R6, second counter-review
B2). A row without a checkout guard applies whether or not the issue is checked out. A condition
written "Selector:" chooses between rows of the same source state and input and has no code
(R55, second counter-review B6). Row I0 is evaluated before every other row (R33). Every result row has, before its own guards, the guards
"dispatch current" (`dispatch_stale`, R21) and "a kind and an outcome that the step of the
dispatch accepts" (`result_kind_mismatch`, R18); a result row whose own guard fails records
`result_rejected` with the code of the guard under I28 or I29. The column Recorded gives the
events in the order they are appended (R43 for the artifact transitions). A row chained by
another row (I15, I22, I26, I44 chain the row that the checks select) applies its effects and
records its events except its own observed event, which the chained row did not receive.
Row identifiers are stable: a retired row keeps its number, which is never reused. I40 is
retired: I16 and I17 cover a policy that lists no required check, since `required_checks_green`
holds for it, so one selection gives one row (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability).

| # | From | Input (class) | Guard | Actor | To | Recorded |
| --- | --- | --- | --- | --- | --- | --- |
| I0 | Any | Any observation whose `external_id` is recorded | None | None | Unchanged | Nothing |
| I1 | `open` | `claim_requested` (command) | The session is open (`session_not_open`); ready (R19) | Engine | `claim`, checked out | `checkout_acquired` with the names of section Names of a checkout, then the artifact transitions of R43 |
| I2 | `N` except `open` | `claim_requested` (command) | The session is open (`session_not_open`); ready (R19), which refuses an issue checked out by another session with `checkout_held` and an issue at `merge` with `awaiting_external` (second counter-review B2 and N3) | Engine | Same state, checked out | `checkout_acquired`, task to `implementing` if `approved` |
| I3 | `X` | `step_requested` (command) | Selector: not I4 and not I46. Sender holds the checkout of the issue (`checkout_not_held`); the step is the current state (`step_mismatch`); no open dispatch (`dispatch_open`); no hold (`issue_on_hold`); for `review`: the lens is the next lens R49 requires (`lens_not_expected`), the verifier ran neither `build` nor `counter_review` of the issue and is not the verifier of an earlier lens of the step (`verifier_not_independent`, R49), and the head of `changed_paths` equals `verified_head`, whatever the order in which the two were observed (`head_not_observed`), so that SPEC-0003 R17 has a head to compare with; no budget scope of the issue exhausted, except for a dispatch of `review` covered by the verification reserve (`budget_exhausted`, R29) | Engine | Same state, dispatch open | `step_started` |
| I4 | `X` | `step_requested` (command) | Selector: an executor step, turns at least the limit (R28), not a dispatch of `review` covered by the reserve, and not I46. The guards of I3 | Engine | Same state, hold `turn_limit` | `issue_blocked` |
| I5 | `claim` | `step_result` (result) of `claim` | Result reports the branch and worktree names of the checkout (`checkout_mismatch`) | Engine | `reanalysis` | `step_completed` |
| I6 | `reanalysis` | `step_result`, outcome `completed` | Result valid against the schema of its step (`result_schema`, R23; second counter-review B7) | Agent | `counter_review`, or `checklist` when the tier skips it (R25) | `executor_call_recorded`, `step_completed` |
| I7 | `counter_review` | `step_result`, outcome `completed` | As I6; every objection ruled (`objection_unruled`, R24) | Agent | `checklist` | `executor_call_recorded`, `step_completed` |
| I8 | `checklist` | `step_result`, outcome `completed` | As I6; checklist names every cited requirement (`checklist_incomplete`, R24) | Agent | `build` | `executor_call_recorded`, `step_completed` |
| I9 | `build` | `step_result`, outcome `completed` | As I6 | Agent | `verify` | `executor_call_recorded`, `step_completed` |
| I10 | `verify` | `verification_result` (result), every check passed, naming the head it verified | `stale_head(h)` does not hold for the head `h` it verified (section Named conditions) (`result_head_mismatch`, R37) (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability); while `head_pending` is true, the head it verified is not the recorded head, since a failed required check asks for a new head (`result_head_mismatch`, R37; Q23) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); the target depends on the tier at that head (R25), within this one row | Engine | `pull_request` when the tier skips `review` (R25) and the changed paths at that head are recorded; otherwise `review`; in both, `verified_head` set to that head, `pull_request_pass_completed` cleared when it moves to `pull_request` (decided by the maintainer on 2026-11-25) | `step_completed` with `head_sha`; the counts of the passing checks reset in `failures` (R27); then the shared move of I39 (section The functions of the core; final check 2, under `moved_after_verify` (decided by the maintainer on 2026-11-25, final check 4; named by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability)) |
| I11 | `verify` | `verification_result`, a check failed | Selector: limits of R27 not reached | Engine | `build`, attempt plus one | `attempt_failed` (`verification`) |
| I12 | `verify`, `review`, `pull_request`, `merge` | A failure that ends an attempt under R26 (I11, I14, I19, I20); for a check run, `required_check_failed` holds and, at `pull_request`, `verified_head_unpublished` does not, as in I20 (section Named conditions) (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability) | Selector: limits of R27 reached; the guards of the failing row | Engine | `build`, hold `question` | The events of the failing row up to `attempt_failed`, then `gate_opened` (question `repeated_failure`), `issue_blocked` |
| I13 | `review` | `step_result` of a lens dispatch, outcome `completed` | Selector: a lens of R49 has not voted yet, or the tally of R9 gives `covered` for every unit. As I6; one vote of the lens per coverage unit (`vote_missing`, R24); the evidence is valid (`verdict_commit_stale`, `verdict_tree_dirty`, SPEC-0003 R17) | Agent | `review` while a lens of R49 has not voted; otherwise `pull_request` when the tally of R9 gives `covered` for every unit, `pull_request_pass_completed` cleared when it moves to `pull_request` (decided by the maintainer on 2026-11-25) | `executor_call_recorded`, `coverage_verdict` for each vote by unit identifier, `step_completed`; at `pull_request` then the shared move of I39 (section The functions of the core; final check 2, under `moved_after_verify` (decided by the maintainer on 2026-11-25, final check 4; named by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability)) |
| I14 | `review` | As I13, the last lens | Selector: the tally gives a unit `uncovered`; limits of R27 not reached. The guards of I13 | Agent | `build`, attempt plus one | `executor_call_recorded`, `coverage_verdict` for each vote, `step_completed` (`changes_requested`), `attempt_failed` (`review`) |
| I15 | `pull_request`, or `merge` (decided by the maintainer on 2026-11-25, final check 4; criterion: stability and maintainability), no pull request recorded | `pull_request_opened` (observation) at the head `verified_head` | Branch of the issue and body that closes the issue (SPEC-0001 R10), otherwise hold `reconciliation_required` (`pull_request_unlinked`) | Engine | Same state, or `pull_request` from `merge` (decided by the maintainer on 2026-11-25, final check 4; criterion: stability and maintainability), pull request recorded; `checks` set for that head as the field `seen_checks` says (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability); a hold `pull_request_closed` removed with `closed_pull_request` (target none) (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) | `pull_request_opened`; then, when no dispatch is open, the row I12, I16, I17 or I20 that the recorded checks select (I12 added by the maintainer on 2026-11-25, second counter-review check N-S5); `issue_unblocked` last when it removed the last hold (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) |
| I16 | `pull_request`, pull request recorded, no dispatch | `pull_request_checks_completed` (observation) at the recorded head | Selector: `required_checks_green` (second counter-review B3) and `at_verified_head` (section Named conditions); under `moved_after_verify` I39 applies instead (final check, decided by the maintainer on 2026-11-25), under `verified_head_unpublished` I51 (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability); the merge gate class of the issue is a person gate: its tier at the recorded head is in the effective set (R60), or a changed path is security-sensitive or the pull request uses a rule waiver that no recorded approver gave (R66), or the changed paths at the recorded head are not recorded (R25) (#372, ADR 0032, decided by the maintainer on 2026-11-28) | Engine | `merge` | `pull_request_checks_completed`, `gate_opened` (kind `merge`) |
| I17 | As I16 | As I16 | Selector: `required_checks_green` and `at_verified_head` (section Named conditions), as I16 (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability), and the merge gate class of the issue is waived: the changed paths at the recorded head are recorded, its tier there is not in the effective set (R60), no changed path is security-sensitive and no rule waiver that no recorded approver gave is used (R66) (#372, ADR 0032, decided by the maintainer on 2026-11-28) | Engine | `merge` | `pull_request_checks_completed`, `gate_waived` (G7) |
| I18 | `merge` | `pull_request_merged` (observation) | Selector: merge gate `approved` or waived, and the `head_sha` of the merge equals the recorded head; a merge of another head follows I24 (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) | Person or engine | `done`, holds cleared, `closed_pull_request` deleted (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) | `pull_request_merged`, `issue_done`, task to `done` and the transitions of R43, `coverage_stale` for each unit of R51 |
| I19 | `merge` | `approval` rejecting the merge gate, or `pull_request_review_submitted` with the state `changes_requested` at the recorded head | Selector: limits of R27 not reached. Actor or reviewer is a recorded approver (`actor_not_authorised`) | Person | `build`, pull request kept, attempt plus one | `pull_request_review_submitted` when it is the input, `approval_recorded`, `gate_resolved` (`rejected`), `attempt_failed` (`merge_rejected`) |
| I20 | `pull_request` with no dispatch, or `merge`, pull request recorded | `pull_request_checks_completed` at the recorded head | Selector: `required_check_failed` (section Named conditions; second counter-review B3); at `pull_request`, `verified_head_unpublished` does not hold, otherwise I51 (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability); limits of R27 not reached | Engine | `build`, attempt plus one, same branch, `head_pending` | `pull_request_checks_completed`, `gate_withdrawn` (`checks_failed`) at `merge`, `attempt_failed` (`pull_request_checks`) |
| I21 | `pull_request`, dispatch open, pull request recorded | `pull_request_synchronized` (observation) at the branch of the issue, at the head `verified_head` | `new_head` of that head (section Named conditions) (condition named by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability); an observation at the recorded head is not new and records `input_ignored` (`head_unchanged`) (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning) | Engine | Same state, head recorded, `checks` set for that head as the field `seen_checks` says (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability), `head_pending` false | `pull_request_synchronized`; the recorded checks are applied by I44 when the dispatch closes |
| I22 | `pull_request` without dispatch, or `merge` | `pull_request_synchronized` at the head `verified_head`; a new head other than `verified_head` follows I39, back to `verify` (decided by the maintainer on 2026-11-25, Q19) | `new_head` of that head (section Named conditions) (condition named by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability); an observation at the recorded head is not new and records `input_ignored` (`head_unchanged`) (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning) | Any (fact) | `pull_request`, head recorded, `head_pending` false, `checks` set for that head as the field `seen_checks` says (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability) (second counter-review B4) | `pull_request_synchronized`, `gate_withdrawn` (`head_changed`) for a pending merge gate (decided by the maintainer on 2026-11-25, final check 4; criterion: stability and maintainability); then the row I12, I16, I17 or I20 that the new `checks` select, when they select one (I12 added by the maintainer on 2026-11-25, second counter-review check N-S5) |
| I23 | `N` with a pull request | `pull_request_checks_completed` or `pull_request_review_submitted` at a head `h` for which `stale_head(h)` holds (section Named conditions) (condition named by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability) | None | Any (fact) | Unchanged, except that the conclusions of a check run are applied to `seen_checks` at its head, as a run (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability) | For a check run, `pull_request_checks_completed`, which carries the conclusions so that a replay keeps them (R2); then `input_ignored` (`head_stale`) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability) |
| I24 | `N` | `pull_request_merged` of the closing pull request | Selector: not I18: the merge gate neither `approved` nor waived, or the merged head differs from the recorded head (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) | Any (fact) | `done`, holds cleared, `closed_pull_request` deleted (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) | `pull_request_merged`, `issue_done`, `gate_bypassed`, `gate_withdrawn` for pending gates, `checkout_released` (`merged`) if checked out, `reconciliation_required` (`merged_without_approval`), task to `done` from `implementing` or `approved`, `coverage_stale` for each unit of R51 |
| I25 | `N` with a pull request | `pull_request_closed` (observation) | None | Any (fact) | Same state, pull request cleared and kept in `closed_pull_request` (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability), hold `pull_request_closed` | `pull_request_closed`, `gate_withdrawn` (`pull_request_closed`), `checkout_released` (`pull_request_closed`) if checked out, `issue_blocked` |
| I26 | `N`, held with `pull_request_closed` | `pull_request_reopened` (observation) of the number of `closed_pull_request` | None | Any (fact) | `closed_pull_request` restored as `pull_request` with its head, `heads`, `checks`, `seen_checks` and `head_pending` as recorded at the close, and dropped; when `new_head` holds for the `head_sha` of the reopen against the restored pull request (section Named conditions) (condition named by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability), that head is then recorded as by a `pull_request_synchronized` (appended to `heads`, `checks` set for that head as the field `seen_checks` says (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability), `head_pending` false) and decided by the row that a `pull_request_synchronized` at that head selects in the state the issue is in (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability); the only observed event recorded is `pull_request_reopened`, with its own `external_id`: the effects of that row apply, its observed event is not recorded and no synthetic event is added (decided by the maintainer on 2026-11-25, final check 4; criterion: stability and maintainability); hold removed; `pull_request` when the issue is at `pull_request` or `merge` at that moment, otherwise the state it is in (R31, R36) (final check, decided by the maintainer on 2026-11-25); the state at the reopen (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability) | `pull_request_reopened`; when the head differs, the events of the row of a moved head other than its observed event (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability; decided by the maintainer on 2026-11-25, final check 4; criterion: stability and maintainability); `step_completed` of `review` and the move of R49 while `no_unit_acknowledged` is set and no hold remains; then, at `pull_request` with no dispatch, the row I12, I16, I17, I20, I39 or I51 that the restored pull request and its checks select, as I15, I22 and I44 do (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability); `issue_unblocked` last, when no hold remains, with the final state (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) |
| I27 | An executor step with a dispatch | `step_result`, outcome `question_raised` | Question valid: context, options with cost, recommendation (`question_invalid`, SPEC-0007 R1) | Agent | Same state, hold `question` | `executor_call_recorded`, `step_completed` (`question_raised`), `gate_opened` (kind `question`), `issue_blocked` |
| I28 | Any state with a dispatch | `step_result` invalid or failing a guard, or `executor_failure` (result) | Selector: retries below `limits.executor_retries`; for a dispatch of `review` of tier `contract`, instead, the repetition of the panel not yet used (R8, Q12) | Engine | Same state, dispatch closed, retries plus one | `executor_call_recorded` when carried, `result_rejected` or `step_retried` |
| I29 | As I28 | As I28 | Selector: retries at least `limits.executor_retries`; for a dispatch of `review` of tier `contract`, instead, the repetition of the panel already used (R8, Q12) | Engine | Same state, dispatch closed, hold `executor_failure` | `executor_call_recorded` when carried, `result_rejected` when the output is invalid, `step_failed`, `issue_blocked` |
| I30 | `N` | `session_end_requested` with a hand-over (S2) | As S2, for each issue that the session holds | Agent | Same state, not checked out | The events of S2 |
| I31 | `N` | Due: the lease of the session ended (`due_events`), for each issue that the session holds (S6) | `now` not earlier than the end of the lease | Engine | Same state, not checked out, dispatch closed | `checkout_released` (`lease_expired`), task to `approved` while `pull_request_step_completed` is false (second counter-review B1, check N-S2); after the releases of the session, `session_ended` (`abandoned`) of S6 |
| I32 | `N`, held | Input of the table Holds for a reason of the issue, other than the observations that their own rows decide (I26 for a reopen, I15 and I39 for a new pull request (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability), I43 and I48 for a withdrawal with `review_left`), so that one input selects one row (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability) | As the table says | Person or engine | That hold removed; the target of the table Holds, computed from the state at that moment; `pull_request` when it was the last and `no_unit_acknowledged` is set (R31, R49) (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability) | Its effects on counters (table Holds), then, when no hold remains, `step_completed` of `review` while `no_unit_acknowledged` is set, and `issue_unblocked` |
| I33 | `N` | `stop_requested` (observation) | Actor is an approver (`actor_not_authorised`) | Person | Same state, hold `stopped_by_person` | `issue_blocked` |
| I34 | `N` | `status_change_requested`: task to `superseded` (observation), or task expanded (SPEC-0013 R3) | SPEC-0001 transition allowed (`transition_refused`); actor is an approver (`actor_not_authorised`), or the expansion was approved through a `roadmap_change` gate | Person | `superseded`, dispatch closed, holds cleared, `closed_pull_request` deleted (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) | `issue_superseded`, `checkout_released` (`superseded`) if checked out, `gate_withdrawn` for each pending gate |
| I35 | `N` | `issue_closed` (observation) not marked as caused by the closing pull request | None | Any (fact) | Same state, hold `reconciliation_required` | `reconciliation_required` (`issue_closed_without_merge`), `issue_blocked` |
| I36 | `done`, `superseded` | Any observation of the issue not consistent with it, `issue_reopened` included; a `pull_request_merged` follows P13, which records the same event | None | Any (fact) | Unchanged | `reconciliation_required` (`issue_reopened` or `merged_after_end` or `observation_inconsistent`) |
| I37 | `N` | `tracker_block_invalid` (observation) naming the issue | None | Engine | Same state, hold `question` | `gate_opened` (question `invalid_tracker_block`), `issue_blocked` |
| I38 | `review` | As I13, the last lens | Selector: the tally gives no unit `uncovered` and a unit `needs_validation`. The guards of I13 | Agent | Same state, hold `question` | `executor_call_recorded`, `coverage_verdict` for each vote, `step_completed`, `gate_opened` (question `needs_validation`), `issue_blocked` |
| I39 | `pull_request`, or `merge` (Q19) | `pull_request_opened` or `pull_request_synchronized` at the branch of the issue, at a head other than `verified_head`; or, at `pull_request` with a pull request recorded and no dispatch, `pull_request_checks_completed` at the recorded head while `moved_after_verify` and `required_checks_green` hold (section Named conditions) (condition named by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability) (under `verified_head_unpublished`, I51 instead (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability)), so that no row opens or waives the merge gate on a head `verify` never checked (final check, decided by the maintainer on 2026-11-25); with a policy that lists no required check, every check run at such a head selects this row, which is intended (final check 2); or, at once, the issue reaching `pull_request` with no dispatch (I10, I13, I48, the move of R49, I26) or the close of its dispatch (I44) under `moved_after_verify` (section Named conditions), the condition of the shared step of `apply` (section The functions of the core) (decided by the maintainer on 2026-11-25, final check 4; named on 2026-11-28, final check 5; criterion: stability and maintainability), so that no issue waits for an observation of a head already observed (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability); the move at once is the shared step of `apply` (section The functions of the core) (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) | For a `pull_request_synchronized`, `new_head` of that head (section Named conditions); an observation at the recorded head records `input_ignored` (`head_unchanged`) (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning) | Any (fact) | `verify`, pull request recorded at that head, `checks` set for that head as the field `seen_checks` says (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability), dispatch closed, no attempt counted, `verified_head` cleared; for a `pull_request_opened` while the hold `pull_request_closed` remains, that hold removed with `closed_pull_request` (target none) (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) | The observed event (`pull_request_opened`, `pull_request_synchronized` or `pull_request_checks_completed`), or, when applied at once, nothing beyond the events of the row that led to it; `issue_unblocked` last when the row removed the last hold; at `merge`, `gate_withdrawn` (`head_changed`) for a pending merge gate (decided by the maintainer on 2026-11-25, final check 4; criterion: stability and maintainability) |
| I41 | `build`, `verify`, `review` with a pull request | `pull_request_synchronized` at the branch of the issue | `new_head` of that head (section Named conditions) (condition named by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability); an observation at the recorded head is not new and records `input_ignored` (`head_unchanged`) (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning); at `review`, the head equals `verified_head` (otherwise I43) | Any (fact) | Same state, head recorded, `head_pending` false (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability), `checks` set for that head as the field `seen_checks` says (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability) (B4) | `pull_request_synchronized` |
| I42 | `N` other than `pull_request`, with a pull request | `pull_request_checks_completed` at the recorded head, with any conclusions | Selector: not at `merge`, or at `merge` while `required_check_failed` does not hold (section Named conditions) (condition named by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability) (a failure at `merge` follows I20) | Any (fact) | Same state, `checks` updated; no `attempt_failed` and no count of R27 changes (decided by the maintainer on 2026-11-25, second counter-review B3) | `pull_request_checks_completed` |
| I43 | `review` | `branch_changes_observed` or `pull_request_synchronized` at a head other than `verified_head` | For a `pull_request_synchronized`, `new_head` of that head (section Named conditions); an observation at the recorded head records `input_ignored` (`head_unchanged`) (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning) | Any (fact) | `verify`, dispatch closed, `verified_head` cleared, no attempt counted; for a `pull_request_synchronized`, the head recorded, `head_pending` false and `checks` set for that head as the field `seen_checks` says (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability) (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) | The observed event; when the question of I46 is pending, `gate_withdrawn` (`review_left`) for it, its hold removed, and `issue_unblocked` when no hold remains (final check, decided by the maintainer on 2026-11-25) |
| I44 | `pull_request`, dispatch open | `step_result` of `pull_request`, outcome `completed` | Result valid against the schema of its step, in which the head is required (`result_schema`, R23) (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability); unless `moved_after_verify` holds (section Named conditions), when the shared move of I39 decides, the head the result names equals `verified_head` (`result_head_mismatch`, R37) (decided by the maintainer on 2026-11-28, final check 5; extended to every case but `moved_after_verify` (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability)). The result names the head of the branch of the issue on the tracker after the step: the head it pushed, or, when it pushed nothing, the head already there (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability) | Engine | Same state, dispatch closed, not checked out, `pull_request_step_completed` set (check N-S2) and `pull_request_pass_completed` set (decided by the maintainer on 2026-11-25) | `step_completed`, `checkout_released` (`awaiting_checks`) if checked out; then, when `at_verified_head` holds and `head_pending` is false, the row I12, I16, I17 or I20 that the checks recorded at its head select; when `moved_after_verify` holds and `head_pending` is false, the shared move of I39 (decided by the maintainer on 2026-11-25, final check 2; the condition, final check 4; conditions named on 2026-11-28, final check 5); otherwise no row of the checks, and I15, I22 or I39 decides when the head is observed (decided by the maintainer on 2026-11-25, Q15 and Q20; the condition on the head decided by the maintainer on 2026-11-25, second counter-review B5) |
| I45 | `N` | `issue_closed` (observation) marked as caused by the closing pull request | None | Any (fact) | Unchanged | `input_ignored` (`no_effect`) |
| I46 | `review` | `step_requested` for `review` | Selector: the task has no coverage unit; I46 has priority over I4, because a dispatch with no coverage unit can never pass review, so the question that only a person can answer comes before a limit that a `limits_set` lifts (decided by the maintainer on 2026-11-25, second counter-review check N-S1). The guards of I3 | Engine | Same state, hold `question`; the answer leads to `pull_request` under R49 (S9) | `gate_opened` (question `needs_validation`, naming the missing coverage units), `issue_blocked` |
| I47 | `N` with a pull request recorded | `pull_request_checks_completed` at a head of the pull request not in `heads` | None | Any (fact) | Unchanged; conclusions kept in `pending_checks` (second counter-review B4) | `pull_request_checks_completed` |
| I48 | `review`, no dispatch | `branch_changes_observed` at `verified_head` | Selector: the tier computed with these paths is `small` (R11, R25); otherwise I50 | Engine | `pull_request`, `pull_request_pass_completed` cleared (decided by the maintainer on 2026-11-25) | `branch_changes_observed`, `step_completed` (step `review`, outcome `completed`, `skipped` `[review]`) (decided by the maintainer on 2026-11-25, Q17); when the question of I46 is pending, `gate_withdrawn` (`review_left`) for it, its hold removed (final check, decided by the maintainer on 2026-11-25); then the shared move of I39 (section The functions of the core; final check 2, under `moved_after_verify` (decided by the maintainer on 2026-11-25, final check 4; named by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability)); `issue_unblocked` last, when no hold remains, with the final state (R31) (decided by the maintainer on 2026-11-25, final check 4; criterion: stability and maintainability) |
| I49 | `pull_request`, dispatch open, pull request recorded | `pull_request_checks_completed` at the recorded head | None | Any (fact) | Same state, `checks` updated; applied by I44 when the dispatch closes | `pull_request_checks_completed` (decided by the maintainer on 2026-11-25, Q20) |
| I50 | `N` | `branch_changes_observed` at the branch of the issue, other than the cases of I43 and I48 | None | Any (fact) | Same state, `changed_paths` recorded with their head | `branch_changes_observed` (the recording of section Configuration in the state, written as a row so that AC1 enumerates it) |
| I51 | `pull_request`, pull request recorded, no dispatch | `pull_request_checks_completed` at the recorded head | Selector: neither I16, I17, I20 nor I39 (final check 2): neither `required_checks_green` nor `required_check_failed` holds (section Named conditions) (condition named by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability), as when a check is `cancelled` or reported by another suite; or `verified_head_unpublished` holds, whatever the conclusions, since the head `verify` passed waits to be published by the `pull_request` step (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability) | Any (fact) | Same state, `checks` updated; no attempt counted and no count of R27 changed; the issue waits for the other runs (`awaiting_checks`, R38), or for the `pull_request` step to publish `verified_head` | `pull_request_checks_completed` (decided by the maintainer on 2026-11-25, second counter-review B3) |

Notes on the table:

- Every result that carries an executor call record records `executor_call_recorded` first,
  whatever its outcome, refused stale results included (R21): the cost of a step is never lost
  (constitution VI).
- Engine steps (`claim`, `verify`, `pull_request`) are dispatched like executor steps (I3) so
  that every result names its dispatch; they count no turn. The dispatch of `pull_request` is
  closed by its own result (I44), not by an observation, so that a step with nothing to push
  still ends (decided by the maintainer on 2026-11-25, counter-review item 35).
- A pull request opened or updated at a head other than `verified_head` sends the issue back to
  `verify` (I39), so that no unverified commit reaches review or merge (decided by the maintainer
  on 2026-11-25, counter-review item 34). After a failed required check the pull request stays
  open while the agent rebuilds; a push during `build`, `verify` or `review` records the new head
  and changes nothing else (I41), and a re-run of the checks outside `pull_request` and `merge`,
  passing or failing, updates `checks` only, with no attempt counted and no count of R27 changed
  (I42) (decided by the maintainer on 2026-11-25, counter-review items 29 and 30; any conclusion,
  second counter-review B3).
- I16, I17 and I20 apply at `pull_request` only after the dispatch of the step is closed
  (I44). A check run at the recorded head that arrives while that dispatch is still open is
  recorded and kept in `checks` (I49), and I44 applies the row it selects when it closes the
  dispatch, so that no fact is lost, no invariant bends, and the order of the result and the
  observation does not matter (decided by the maintainer on 2026-11-25, Q20). I16, I17, I20, I39
  (its trigger of the final check) and I51 read `checks` after the run is applied, not the run
  alone, through `required_checks_green` and `required_check_failed` (section Named conditions),
  so that two suites that report the required checks of one head, or a `cancelled` check
  followed by a `success`, open the merge gate (second counter-review B3). I44 applies a row only
  while `at_verified_head` holds and `head_pending` is false, so that `verify` has checked the head that reaches
  `merge`, and a failure of an earlier head is never counted twice (second counter-review B5).
- A check run at a head not yet observed is recorded at once, so that its `external_id` is
  recorded, and applied when that head is observed (I47, I15, I21, I22, I39, I41, in any
  non-terminal state, field `pending_checks`); a check run or a review at a
  head the pull request had before is stale (I23) (decided by the maintainer on 2026-11-25,
  counter-review item 31).
- At `review`, a move of the branch away from `verified_head` returns the issue to `verify`
  without counting an attempt (I43), so that review never waits for paths at a head that is no
  longer the branch (decided by the maintainer on 2026-11-25, counter-review item 32).
- The skip of `review` for the tier `small` needs the changed paths at the verified head (I10);
  without them the issue goes to `review`, where I3 waits for them (counter-review item 33).
  When they arrive and the tier is `small`, I48 moves the issue to `pull_request` and records the
  skip, so that no retry is spent on the order of the adapters and R11 holds (decided by the
  maintainer on 2026-11-25, Q17).
- A new head pushed outside a step, at `pull_request` without dispatch or at `merge`, follows I22
  only when it is `verified_head`; any other head returns the issue to `verify` by I39, so that
  no head that `verify` never checked reaches `merge` (decided by the maintainer on 2026-11-25,
  Q19). A merge observed before the `pull_request_synchronized` of its own head is a merge at a
  head other than the recorded head: it ends in I24 with `merged_without_approval`, by design, and
  the reconciliation is expected (decided by the maintainer on 2026-11-25, final check 4; criterion: stability and maintainability).
- After a release (I30, I31, I44) the issue keeps its state, so that a new claim (I2) resumes
  where the work stopped and the brief starts from the resume pack (SPEC-0003 R44). Once a
  `step_completed` of `pull_request` is recorded for the issue (`pull_request_step_completed`)
  the task stays `implementing`
  (R22, R35), also after the pull request is closed and cleared (I25) and the issue is claimed
  again (second counter-review B1).
- An issue at `merge`, or at `pull_request` with `pull_request_pass_completed` set and before a
  check fails, needs a person or the tracker, not an agent: it is not ready (R19). An issue at
  `merge` is not checked out and still occupies its lane.
- I11 and I20 differ on the branch. A failed verification before the pull request ends the
  attempt; the runtime discards the branch and worktree (SPEC-0006 R8). A failed required check
  after the pull request is opened keeps the branch, so that the pull request stays open; the
  next `pull_request` step pushes a new head (I21).
- A hold blocks only new dispatches (R30): a result of a dispatch already open is decided by its
  row, and the issue stays held (decided by the maintainer on 2026-11-25, counter-review item
  38).
- `done` and `superseded` clear every hold (I18, I24, I34), and an `issue_closed` caused by the
  closing pull request has no effect (I45), so that a close observed before the merge never
  leaves a hold on a finished issue (decided by the maintainer on 2026-11-25, counter-review item
  39).

### Holds

A hold is the `blocked` state of the conventions page: the issue keeps its state and cannot
start a new dispatch until every hold is removed (R30, R31). Holds survive a release: a held
issue is not ready, whoever holds its checkout. Holds form a set keyed by `(reason, gate)`; the
same key is never held twice. The effects of a removal on counters, and its target, apply when
that hold is removed, not when the input that asks for it arrives (decided by the maintainer on
2026-11-25, counter-review item 37). The target is computed at the removal from the state the
issue is in at that moment, since rows may move a held issue (R30: an open dispatch is decided as
usual; I43 and I50 apply to a held issue); no target is stored when the hold is entered, and a
removal without a target leaves the issue where it is (R31; decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability).

| Reason | Entered by | Removed by | A person may remove it with `unblock_requested` | Target at removal (from the state at that moment), and effects |
| --- | --- | --- | --- | --- |
| `question` | I12, I27, I37, I38, I46 | `answer` on its question gate by an approver (G4); for `invalid_tracker_block`, also a later valid `plan_observed` of the item, which withdraws the gate; for the question of I46, also any move of the issue out of `review` (I43, I48), which withdraws the gate with `review_left` (final check, decided by the maintainer on 2026-11-25) | No | None; for `repeated_failure`: answer `retry` sets `attempt` to 1, resets `failures` and moves the issue to `build`; answer `stop` replaces the hold with `stopped_by_person`; for `needs_validation` of I38: when the issue is at `review`, `review` again from its first lens, otherwise none; for a withdrawal with `review_left`: none, the row that withdrew it (I43, I48) sets the state (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability); for `needs_validation` of I46, raised because the task has no coverage unit: none; the answer sets `no_unit_acknowledged`, and the move of R49 to `pull_request` applies at the removal of the last hold, the one exception of R31 (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability); that move records `step_completed` (step `review`, outcome `completed`) after `question_answered`, which is the acknowledgement of the approver (decided by the maintainer on 2026-11-25, second counter-review S9); when another hold remains, the `step_completed` and the move to `pull_request` are recorded when the last hold is removed, whatever the target of that removal, and the question is not asked again (decided by the maintainer on 2026-11-25, second counter-review check N-S2) |
| `turn_limit` | I4 | `limits_set` with `limits.turns_per_issue` above `turns` (R28) | No | None |
| `executor_failure` | I29 | `unblock_requested` by an approver | Yes | None; retries and the repetition of the panel reset (R23) |
| `pull_request_closed` | I25 | `pull_request_reopened` (I26); a new pull request recorded (I15, I39) (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability); or `unblock_requested` by an approver | Yes | After a reopen: `closed_pull_request` restored as the recorded pull request; `pull_request` when the issue is at `pull_request` or `merge`, otherwise none, so that a head `verify` never checked does not reach `pull_request` (final check, decided by the maintainer on 2026-11-25); then the row of I26. After a new pull request (I15, I39): none, and `closed_pull_request` dropped (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability). After an unblock: `build`, and `closed_pull_request` dropped (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability); the move to `build` closes an open dispatch, whose later result is refused with `dispatch_stale` with its `executor_call_recorded` kept, as under R40 and I34 (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) |
| `reconciliation_required` | I15, I35, and R32 for an inconsistent observation | `unblock_requested` by an approver | Yes | None |
| `stopped_by_person` | I33, or answer `stop` | `unblock_requested` by an approver | Yes | None |
| `stopped_by_policy` | G7 for a `repeated_failure` waived with the resolution `stop` (R62) | `unblock_requested` by an approver | Yes | As the answer `retry`: `attempt` set to 1, `failures` reset, the issue to `build` (#372, Q25 and point 6, decided by the maintainer on 2026-11-28) |
| `awaiting_valid_block` | G7 for an `invalid_tracker_block` naming the issue, waived with the resolution `no_answer` (R62) | A later valid `plan_observed` of the item; or `unblock_requested` by an approver | Yes | None (#372, Q26 and point 5, decided by the maintainer on 2026-11-28; the name `awaiting_valid_block`, #372, decided by the maintainer on 2026-11-28; a name distinct from the category `invalid_tracker_block` and the observation `tracker_block_invalid`, so that each name keeps one meaning) |

A hold is entered and removed under a waiver as without one: a waived gate never removes a hold,
and the holds that R62 leaves are removed by a person or by the input that the table names, so
that a waiver never resumes work that a deterministic check or an agent review has not accepted
(#372, ADR 0032 D4, decided by the maintainer on 2026-11-28).

An `unblock_requested` names one reason, and removes the hold of that reason; one that names no
reason removes every hold of the issue that a person may remove. When holds remain,
`issue_unblocked` is not recorded, but the target of each removal applies at once (R31).

Questions (`question_category`):

| Category | Raised by | Answer | Effect of the answer | Under a waiver (R62, section Autonomy profiles) |
| --- | --- | --- | --- | --- |
| `decision`, `outside_worktree`, `broken_plan`, `methodology_choice` | Agent, with context, options with cost and a recommendation (SPEC-0007 R1) | Free text; it may name an option | None on the state; the answer reaches the next brief | `recommendation_taken`: the recommendation reaches the next brief |
| `irreversible_action`, `security_sensitive_action` | As above | As above | As above | Never waived (floor, R61) |
| `repeated_failure` | Engine (R27) | One of the fixed options `retry` and `stop` | As the table Holds says | `stop`: the issue is held with `stopped_by_policy` |
| `needs_validation` | Engine (R49, I38, I46), naming the missing fact, the evidence gathered and who can answer (SPEC-0009 R10) | Free text | As the table Holds says; for I38, the answer reaches the brief of the next verifier; for I46, the answer lets the issue go to `pull_request` (S9) | For I38, `uncovered`; for I46, never waived (floor, R61) |
| `invalid_tracker_block` | Engine, on a structured block of the tracker that does not validate (SPEC-0005 R3), for the issue it names, or for the project when it names no issue | Free text | None on the state; the gate is also withdrawn by a later valid `plan_observed` of the item | `no_answer`: the issue it names is held with `awaiting_valid_block`; no hold for a block of the project |

The engine knows the effect of an answer only for `repeated_failure`, which is why only that
category has fixed options.

The tracker adapter spells the state as labels (SPEC-0005): `in-progress` while a checkout
exists, `blocked` while a hold exists, `needs-decision` while a question is pending. The core
never reads a label.

### Ready work and lanes

An issue is ready when every condition holds (R19). Each condition has the code reported when
it fails.

| Condition | Code |
| --- | --- |
| The issue is a planned task issue in state `open`, from `claim` to `verify`, `review` while the head of `changed_paths` equals `verified_head`, or `pull_request` while `pull_request_pass_completed` is false or, after a failed check, before its new head is observed (`head_pending`) (decided by the maintainer on 2026-11-25) | `awaiting_external` for `merge`, for `pull_request` awaiting checks and for `review` before the changed paths at `verified_head` are observed (I3); `transition_not_allowed` for `done` and `superseded`, since no claim leaves a terminal state |
| The task is `approved` or `implementing` | `task_not_approved` |
| Its epic and milestone are `approved` or `implementing` | `plan_not_approved` |
| Every cited specification is `approved`, `implementing` or `done` | `specification_not_approved` |
| Every task in `depends_on` is `done` | `dependency_not_done` |
| No hold | `issue_on_hold` |
| No checkout | `checkout_held` |
| No other issue of its lane is in a state from `claim` to `merge` | `lane_busy`, with the issue that occupies the lane in `found` (decided by the maintainer on 2026-11-25, counter-review item 51) |
| The issue is in exactly one lane: while a sprint is active, in a lane of the sprint; without one, its area is an area of the policy | `not_in_lane` (decided by the maintainer on 2026-11-25, counter-review item 50) |
| No budget scope of the issue is exhausted | `budget_exhausted` |

Lanes. While a sprint is active, the lanes are those of the sprint in the latest
`plan_observed`, whose paths are disjoint (SPEC-0006 R4, ADR 0013), and an issue outside every
lane is not ready. Without an active sprint, each area of the recorded policy is a lane with the
paths of the area, and the issues of a lane are the issues whose task names that area. In M1
area and lane paths are prefixes, compared by code point, and two paths overlap when one is a
prefix of the other; `policy_set` is refused with `area_paths_overlap` when two areas have
overlapping paths, and an issue listed in two lanes of a sprint is recorded as
`reconciliation_required` with the code `issue_in_two_lanes` and is not ready (decided by the
maintainer on 2026-11-25, counter-review item 49). Glob patterns of `path_tiers` follow
SPEC-0021; in M1 they are prefixes too. A lane runs one issue at a time: it is the unit of
parallelism, and two issues of one lane may change the same files. An issue occupies its lane
from its first claim until it is `done` or `superseded`, including while it waits at `merge` or
under a hold (R35); an issue that was released keeps its lane and is the one claimed next. A
hold of a person may occupy a lane for long; the readiness report of the next issue names the
occupying issue (`lane_busy`, item 51). A gate or a hold stops one subject, never the loop
(R64): the lane of a held issue, the issues that depend on it and the steps of a brief at its
gate wait, and every other lane, issue and brief proceeds (#372, ADR 0032 D5, decided by the
maintainer on 2026-11-28).

Order. `due_events` returns, for every session whose lease ended, by session identifier, its
`checkout_released` events by issue number, each followed by the task transition of I31, then
its `session_ended`. The `summary_recorded` events of SPEC-0003 R36 and R43 follow, after the
`session_ended`, once #52 is built: until then `due_events` returns none, and AC24 is amended
when #52 lands (decided by the maintainer on 2026-11-25, counter-review item 80). `next_steps`
lists actions in this order, and stops when `free_workers` actions that need a worker are
listed:

1. `run_step` for checked-out issues with no dispatch and no hold, by issue number; their
   workers are already counted as busy by the runtime, so they need no free worker. An issue at
   `review` whose `changed_paths` are not at `verified_head` gets no action and is reported with
   `awaiting_external` until the paths of that head are observed (I3).
2. `merge` for issues where R39 holds, by issue number; it needs no worker.
3. `run_council`, `generate_plan` and `reconcile` where they apply, by subject identifier; each
   needs a free worker (decided by the maintainer on 2026-11-25, counter-review item 48).
4. `claim` for the first ready issue of each lane without an issue from `claim` to `merge`:
   lanes in the order of the sprint, or of the areas of the policy without a sprint, issues in
   the order of the lane, then by issue number.

`ready` lists, in the same order, only the issues that would get a `claim` if more workers were
free: the first ready issue of each lane that got no `claim` for lack of workers, never a second
issue of a lane (decided by the maintainer on 2026-11-25, counter-review item 48). It is followed
by the coverage units in state `stale`, by unit identifier in code point order (R50). This
machine does not dispatch their verification: the convergence run of SPEC-0009 R11 does.

### Limits and budgets

Two words have one meaning each in this specification and in SPEC-0003 (decided by the
maintainer on 2026-11-25, counter-review items 56 and 57; the name `model_turns` and the naming
rule of the two units below decided by the maintainer on 2026-11-25, with the amendment):

- A **turn** is one executor step started for an issue (I3). The model turns inside one executor
  call are a different count, `model_turns` of `executor_call_recorded` (SPEC-0003).
- **Provider tokens** are the tokens the provider of a model reports, `tokens_in` plus
  `tokens_out` of `executor_call_recorded`; the budgets of this section count them, with the type
  `ProviderTokens`. **Size tokens** are the size of a stored document, the bytes of its canonical
  JSON divided by four, rounded up (SPEC-0001 Q6); `ledger_budgets`, hand-overs and summaries
  count them, with the type `SizeTokens`. In the contracts a member that counts provider tokens is
  named `tokens_in`, `tokens_out` or `provider_tokens`, and a member named `tokens` counts size
  tokens. Neither is converted into the other.

| Limit | Key (ADR 0010) | Default | Minimum | Counts | On reaching it |
| --- | --- | --- | --- | --- | --- |
| Turns per issue | `limits.turns_per_issue` | 20 turns | 1 | Executor steps started (I3) | Hold `turn_limit` when the turns are at least the limit (I4, R28) |
| Attempts per issue | `limits.attempts` | 3 attempts | 1 | The attempt number; a failure of R26 ends an attempt | Question `repeated_failure` when the failed attempt number is at least the limit (I12, R27) |
| Same failure | `limits.same_failure` | 2 attempts | 1 | Consecutive attempts on which one check, by name, fails | Question `repeated_failure` when the count is at least the limit (I12, R27) |
| Executor retries per step | `limits.executor_retries` | 2 retries | 0 | Executor failures and rejected results of the open step; for `review` of tier `contract`, the one repetition of the panel replaces this limit (R8, Q12) | `step_failed`, hold `executor_failure` (I29, R23) |
| Lease | `limits.lease_minutes` | 120 minutes | 1 | The end of the lease, as SPEC-0003 section Clock times defines it | Release (I31, R22) |
| Roadmap changes waived per sprint | `limits.waived_roadmap_changes` | 3 changes | 0 | `gate_waived` of kind `roadmap_change` recorded while the sprint is active, per sprint identifier | The next `roadmap_change` gate of the sprint is opened as a person gate (G1, R67); 0 waives none; with no active sprint every `roadmap_change` gate is a person's (#372, M3, decided by the maintainer on 2026-11-28; the default 3, the minimum 0 and the rule without a sprint, #372, decided by the maintainer on 2026-11-28) |
| Budget of council steps | `budgets.council` | None | 1 provider token | Provider tokens of the executor calls of `council` steps, per brief | `budget_exhausted` (R29) |
| Budget of plan steps | `budgets.planning` | None | 1 provider token | Provider tokens of the executor calls of `plan` steps, per brief | `budget_exhausted` (R29) |
| Budget of a sprint | `budgets.sprint` | None | 1 provider token | Provider tokens of the executor calls of issues of that sprint, and of `reconcile` steps that belong to no milestone while that sprint is active, per sprint identifier (decided by the maintainer on 2026-11-25) | `budget_exhausted` (R29) |
| Budget of a milestone | `budgets.milestone` | None | 1 provider token | Provider tokens of the executor calls of issues of that milestone and of `reconcile` steps that belong to it, per milestone identifier | `budget_exhausted` (R29) |

Every limit and budget is an integer of at least its minimum, and a smaller value is refused with
`limit_range` (R53); every comparison with a limit uses "at least" (decided by the maintainer on
2026-11-25, counter-review item 13). The budget of a project step follows its step kind, not the
phase it runs in: a `council` step charges `budgets.council` and a `plan` step charges
`budgets.planning`, each counted per brief, and a `reconcile` step charges the budget of the
milestone it belongs to; no budget is added, and `budgets.intake` is removed, since no intake
step is defined (decided by the maintainer on 2026-11-25, counter-review item 22). A
reconciliation that belongs to no milestone charges `budgets.sprint` of the active sprint; with
no active sprint, the `reconcile` step is not proposed, and `next_steps` reports the stop reason
`no_active_sprint` naming its subject (decided by the maintainer on 2026-11-25, Q18 and Q22); a
`project_step_requested` for that step is refused with the code `no_active_sprint` and nothing is
recorded (P12, section Errors; decided by the maintainer on 2026-11-25). The provider tokens of
its executor calls are charged to the sprint active when each `executor_call_recorded` is
recorded, as for every call (R29); when no sprint is active at that moment, as when a
`plan_observed` ended the sprint while the dispatch was open, the call is recorded with no budget
scope, its tokens are added to `unassigned_provider_tokens` of the state, no `budget_exhausted`
follows from them, and they are visible in the projection `state.yaml` (SPEC-0003 section
Storage), where that member is written in full (final check, decided by the maintainer on 2026-11-25).

Defaults are listed in `meta.defaults_applied` (ADR 0009 C2) when `wayloop init` writes them, and
recorded by the first `limits_set`; from then on the recorded value applies (R7, R53). Budgets have
no default: every step kind has a token budget (constitution VI), so `wayloop init` writes the
values the person gives and refuses a missing one with `budget_missing` (R53). The scopes of an
issue step are its milestone and, when the issue is in a sprint, that sprint; each sprint
identifier and each milestone identifier has its own budget, and a call is charged to the scopes
of its issue as they are when the call is recorded (decided by the maintainer on 2026-11-25,
counter-review item 59). `budget_exhausted` is recorded once per scope, at the event whose
provider tokens reach the budget, a refused stale result included (R21, R29; decided by the
maintainer on 2026-11-25, counter-review item 58).

Units. Two separate limits bound the work, and this section is the one place that states their
units (Q13). The token budgets of the table above count provider tokens, per budget scope:
before a step starts, the engine checks the budget of every scope of the step, and an exhausted
scope stops the new steps of that scope only, except the dispatches of `review` exempted below,
with the stop reason `budget_exhausted` naming it (R29); other scopes go on. The verification
reserve of SPEC-0006 R9 to R11 counts agent invocations: one complete review pass of an issue
with its retries, derived from the recorded limits and never written as a number of its own:

```text
reserve(small)       = 0
reserve(substantial) = lenses(substantial) x (1 + limits.executor_retries)
reserve(contract)    = lenses(contract) + 1
```

`lenses(tier)` is the number of dispatches of `review` of the tier in the table of section Review
by risk tier: one for `substantial`, each with its retries (R11, I28); three for `contract`, plus
the one repetition of the panel, which replaces the retries (R8, Q12). With the default
`limits.executor_retries` of 2, the reserve is 3 invocations for `substantial` and 4 for
`contract`. Neither limit is converted into the other.

A dispatch of `review` covered by the verification reserve is exempt from an exhausted token
budget (R29, decided by the maintainer on 2026-11-22) and from the turn limit (R28, decided by
the maintainer on 2026-11-25, counter-review item 55): work already built is always verified,
and no new work starts in the exhausted scope. Its provider tokens are still recorded and
counted in the scope, and its turn is counted.

Until the verification reserve enters the state with SPEC-0006 (M2), every dispatch of `review`
of an issue whose `build` has completed counts as covered: work already built is verified even
when its token scope is exhausted or its turns are at the limit, within
`limits.executor_retries` and the repetition of Q12.

Usage and rate limits of a provider are not failures: the runtime
waits or asks (SPEC-0008 R16) and the dispatch stays open.

### Risk tier

The tier of an issue is the highest of the tier of its area and the tiers of the paths of
`changed_paths` at the head that the decision names, as the recorded policy maps them
(SPEC-0021): `verified_head` for the skip of `review` (I10, I48) and the verifiers of `review`
(R49), the recorded head, `pull_request.head_sha`, for the merge waiver (I17, G7). Only a
decision that names no head, the skip of `counter_review`, uses the tier of the area alone (R25;
decided by the maintainer on 2026-11-25, second counter-review S1). The skip of `review` and the
merge waiver both need the changed paths recorded at their head: without them, `review` runs
and the merge gate is opened (decided by the maintainer on 2026-11-25, second counter-review
check N-B1). The enum
`risk_tier` has the values `small`, `substantial` and `contract`, in rising order of risk. The engine computes the tier
at every decision that uses it (R25); it is never reported by an agent. The tier decides which
steps are skipped (R25), the verifiers of `review` (R8, R11, R49) and whether the merge gate is
waived (R17).

These three tiers are the only names of risk in the specifications (Q10). The levels high,
medium and low that #309 first used are `contract`, `substantial` and `small`; R8, R11 and
SPEC-0006 R11 are written with the tier names, and this section is the one place that defines
them.

### Review by risk tier

| Tier | `counter_review` | `review` | Dispatches of `review` |
| --- | --- | --- | --- |
| `small` | As the policy says (R25) | Skipped: the deterministic checks of `verify` decide alone (R11) | None |
| `substantial` | As the policy says (R25) | One verifier (R11) | `proof` |
| `contract` | As the policy says (R25) | A panel of three verifiers (R8) | `presence`, then `behaviour`, then `proof` |

The lenses, the coverage units, the votes (verdicts) and their evidence are defined once, in
SPEC-0003 section Coverage and verification. Each dispatch of `review` names its lens and its
verifier in `step_started`. A verifier is identified by its executor and its holder `(executor,
holder)`; it is not one that ran `build` or `counter_review` of the issue, and the three lenses
of a panel have three distinct verifiers (R49). This identity protects the integrity of the
process against a mistake of the runtime, not against an agent that declares a false holder: it
is not authentication (decided by the maintainer on 2026-11-25, counter-review item 52). Its
result carries one vote per coverage unit of the requirements cited by the task, each with its
citations (R24). The engine records each vote as `coverage_verdict` (SPEC-0003 R14, R15); a vote
without a citation for each claim counts as `uncovered`, and its `coverage_verdict` records
`downgrade` `uncited` (R10). After the last lens, the engine tallies each unit under R9; no model
computes or reports the outcome. A verdict produced on a commit other than the head of the
branch as last observed (`branch_changes_observed`), or on a dirty working tree, is a result that
fails a guard (SPEC-0003 R17): `result_rejected`, one retry (R23). A dispatch of `review` starts
only while the changed paths of the branch are recorded at the head that `verify` verified (I3,
I10, `head_not_observed`), whatever the order of the two observations, so that this comparison
always has a head.

A task whose cited requirements give no coverage unit (no requirement cited, a requirement
without acceptance criteria, or a specification without `coverage_planned`) would pass review
without a vote; the engine holds it with a question of category `needs_validation` instead
(I46; decided by the maintainer on 2026-11-25, counter-review item 54).

The repetition of the panel that R8 allows is one more dispatch of one lens of the same review
step when its verifier fails or its result is rejected (Q12), once per review step; it replaces
`limits.executor_retries` for the dispatches of `review` of the tier `contract`, so that the
panel costs at most four invocations. The review of `substantial` costs at most one dispatch
plus `limits.executor_retries` retries. The reserve of SPEC-0006 R11 covers both, with the
formula of section Limits and budgets, Units. A second failure of any lens
holds the issue with `executor_failure` (I29).

`review` follows the tier for every tier (Q11): the policy may skip `counter_review` for any
tier, but never `review` of `substantial` or `contract`, and never keeps `review` for `small`; a
policy that lists another step in `skips` is refused (R52). A tier that rises after
`counter_review` does not repeat it; it raises the review required at `review`. A merge waiver
needs a `branch_changes_observed` at the recorded head: without one, the merge gate is opened
(R25, section Risk tier; the tier of the area alone never waives it).

### Revisions

A command carries `expected_revision`, the hash of the latest ledger event the sender read
(ADR 0009 C6, SPEC-0004 R5), unless the table Subjects of commands says it carries none. A
revision is stale when it is not the hash of an event of the current segment of the ledger
(SPEC-0003 section Storage), or when an event recorded after it touched the subject of the
command. A revision older than the current segment is therefore stale, whatever happened since;
the state keeps the map from the hash of each event of the current segment to its `seq`, so that
no scan of the ledger is needed and the map is bounded by `snapshot_every` events (decided by the
maintainer on 2026-11-25, counter-review item 62, option (b)). Until snapshots are built, the
current segment is the whole ledger.

Subjects of commands (decided by the maintainer on 2026-11-25, counter-review items 60 and 61;
the content of the table decided by the maintainer on 2026-11-25, with the amendment):

| Command | Subject | An event recorded after the revision touches the subject when |
| --- | --- | --- |
| `claim_requested`, `step_requested` | The issue | Its header names that issue |
| `run_start_requested`, `project_step_requested`, `specification_submitted` | The project | It changes the phase, a gate or the plan: `phase_changed`, `gate_opened`, `gate_resolved`, `gate_withdrawn`, `gate_waived`, `plan_observed`, `artifact_status_changed`, `limits_set`, `policy_set`, `subject_resumed` |
| `session_end_requested`, late hand-over (S5) | The session | It is a `checkout_acquired`, a `checkout_released` or a `session_ended` of that session |
| `session_start_requested` | None | Never: its `expected_revision` is not compared |
| `lease_renewal_requested` | None | It carries no `expected_revision` and applies to the session (S4); it is never a retry of SPEC-0003 R52: every heartbeat extends the lease (decided by the maintainer on 2026-11-25, second counter-review B8) |

A command other than `lease_renewal_requested` whose `input_hash` is already recorded in its
session, or anywhere in the ledger for a command without a session, is a retry: it is answered from the recorded events, found through the
map from its `input_hash` to the `seq` of its first and last event, before its revision is
evaluated (SPEC-0003 R52). A stale command is refused with the current revision in `expected` and
nothing is recorded (R41); the sender reads the state again and decides again. Staleness and
every guard are evaluated by the writer under its lock on the latest state, so that two commands
that both read the same revision cannot both pass a guard that only one of them may pass. This is
the rule of ADR 0009 C6 as amended by #233. This section adds three things to C6: the subjects of
the table above, the bound of the current segment, and the order of the checks, in which a retry
of SPEC-0003 R52 is answered before its revision is evaluated.

Results use their dispatch instead of a revision (R21): a worker in one lane must not be refused
because another lane recorded an event. Observations carry no revision: they report facts that
happened, which the writer applies in order.

### Events

The ledger records only events of the catalogue of SPEC-0003, which lists every kind with the
specification that owns its payload. This section lists the inputs, which are not recorded as
such, and the payloads of the kinds this specification owns. Every name and enum value is
`snake_case`; consumers of outputs accept enum values they do not know (ADR 0009 C5).

Inputs:

| Input | Class | Sent by | Used by |
| --- | --- | --- | --- |
| `run_start_requested` | Command | Runtime: account, mode, effective configuration | R45, R46 |
| `session_start_requested` | Command | Runtime or agent: holder, executor, mode | S1 |
| `claim_requested` | Command | Runtime or agent | I1, I2 |
| `step_requested` | Command | Runtime or agent, the holder; for `review`, the lens and the verifier `(executor, holder)` | I3, I4, I46 |
| `project_step_requested` | Command | Runtime: step `council`, `plan` or `reconcile`, subject | P3, P12 |
| `lease_renewal_requested` | Command, without `expected_revision` | Runtime of the holder, as SPEC-0003 section Clock times says | S4 |
| `session_end_requested` | Command | Agent, the holder, with its hand-over input (SPEC-0001) when it holds a checkout | S2, S3, I30 |
| `handover_submitted` | Command | Agent, the last holder of an issue after its lease ended, with its hand-over input | S5 |
| `specification_submitted` | Command | Agent: the normalised specification (SPEC-0001 R12) | Gate `specification` |
| `step_result` | Result | Runtime: validated executor output, outcome `completed`, `changes_requested` or `question_raised`, with the executor call record; for `claim`, the branch and worktree it prepared; for `pull_request`, the number and the head, required (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability), of the branch of the issue on the tracker after the step: the head it pushed, or, when it pushed nothing, the head already there (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); for `review`, the votes with their evidence (SPEC-0003, Coverage and verification) | I5 to I9, I13, I14, I27 to I29, I38, I44 |
| `verification_result` | Result | Runtime: the head it verified (`head_sha`), check names and outcomes, the failure note | I10 to I12 |
| `executor_failure` | Result | Runtime: `error` or `timeout`, with the executor call record when one exists | I28, I29 |
| `council_report`, `plan_proposal`, `roadmap_change_proposal` | Result | Runtime, for a project dispatch | P4, P6, P12 |
| `plan_observed` | Observation | Plan adapter: the items of the kinds of section Configuration in the state and the active sprint, in parts when larger than the line limit | Readiness, lanes, phase |
| `branch_changes_observed` | Observation | Git adapter: branch, head, changed paths; at least for every head named by a passing `verification_result`, so that `review` never waits for an observation that is not coming (I3); in parts when larger than the line limit (SPEC-0003 R59) | R25, I43, I48, I50 |
| `brief_submitted` | Observation | Tracker: a brief submitted on its gate issue | P1 |
| `approval` | Observation | Tracker: person, gate, decision `approve` or `reject`; for a `roadmap` or `roadmap_change` gate, the content of the proposal | G2, G3, P2, P5, P7, P8, I19 |
| `answer` | Observation | Tracker: person, question gate, text, option when one is named; for a question of a council report, its identifier `Q<k>` | G4, I32 |
| `unblock_requested`, `stop_requested` | Observation | Tracker: person, issue or brief; for `unblock_requested`, the hold reason when one is named | I32, I33, P9 |
| `status_change_requested` | Observation | Tracker: person, a person transition of SPEC-0001 | P10, P11, I34 |
| `pull_request_opened`, `pull_request_synchronized`, `pull_request_checks_completed`, `pull_request_review_submitted`, `pull_request_merged`, `pull_request_closed`, `pull_request_reopened` | Observation | Tracker (SPEC-0003 R9); `pull_request_merged` also carries `changed_paths`, the paths the pull request changes at its merged head relative to its base, relative, NFC, sorted by code point, without duplicates, as `branch_changes_observed` reports them; they are not part of the payload, and the engine records their effect as `coverage_stale` (R51) | I15 to I26, I39, I41 to I43, I47, I49, I51, P13, R51 |
| `issue_closed`, `issue_reopened` | Observation | Tracker; `issue_closed` carries `by_pull_request`, true when the tracker reports that the closing pull request closed the issue (counter-review item 39) | I35, I36, I45 |
| `default_branch_pushed` | Observation | Git adapter, for a push to the default branch whose commit is not the merge commit of a pull request as the tracker reports it; a merge of a pull request is reported only as `pull_request_merged`. It carries the commit, its base and `changed_paths` as for `pull_request_merged` | P13, R51 |
| `tracker_block_invalid` | Observation | Tracker adapter (SPEC-0005 R3) | I37 |

Payloads of the kinds owned by this specification, version 1. The header fields (`issue`,
`session`, `actor` and the cause of R3) are those of SPEC-0003 and are not repeated. A gate is
cited by the hash of its `gate_opened` event, of the type `GateRef`; a dispatch by the hash of
its `step_started` event, of the type `DispatchRef`; a revision has the type `Revision` (decided
by the maintainer on 2026-11-25, counter-review section 4, code pattern 5).

Every payload below is a Rust type of `wayloop-schemas`, and its schema is generated from it
(ADR 0030); this table gives the members and their meaning, and no JSON schema is written by
hand. Each kind is one contract of the registry `contract::CONTRACTS`, in the area and under the
name that SPEC-0003 section Contracts of the ledger defines for every event kind, with the
reading direction, the version rule and the value forms (hashes, handles, issue numbers, paths,
times) stated there once. The same section gives the area and the name of the inputs that cross
the entry point: each command of the table Inputs is a contract of the area `commands` under the
name of its command in SPEC-0004.

| Kind | Fields |
| --- | --- |
| `run_started` | `account` (tracker handle of the runtime), `engine_version`, `mode` (`in_session` or `unattended`), `configuration_sha256` (of the effective configuration, canonical JSON) |
| `limits_set` | `approvers` (handles, sorted by code point, unique, at least one), `limits` (`{turns_per_issue, attempts, same_failure, executor_retries, lease_minutes, waived_roadmap_changes}`, the units of section Limits and budgets; the last added by #372 M3), `budgets` (`{council, planning, sprint, milestone}`, provider tokens), `ledger_budgets` (`{handover, session, issue, milestone}`, size tokens, SPEC-0003), `approved_by` (handle), `gate` (optional, the configuration gate) |
| `policy_set` | `policy_revision` (SHA-256 of the canonical policy), `project_name` (the slug of `project.name`, section Names of a checkout, Q21), `areas` (list of `{name, paths, tier}`, sorted by name, each once), `path_tiers` (list of `{pattern, tier}`), `skips` (list of `{tier, steps}`, sorted by tier, each once; the only step a policy may skip is `counter_review`, R25, Q11), `autonomy_profile` (`supervised`, `critical` or `delegated`, R60; #372), `waived_gates` (list of `{kind, tiers, categories}`, sorted by kind, each once; `tiers` sorted, each once, required for `merge` and absent otherwise; `categories` sorted, each once, required for `question` and absent otherwise (#372); the overrides that remove a gate class; R17, R52 (#356, decided by the maintainer on 2026-11-28)), `kept_gates` (list of the same shape and order; the overrides that add a gate class; #372), `security_sensitive_paths` (path prefixes in M1, sorted by code point, each once, `wayloop.toml` always among them, R52, R66; #372), `required_checks` (names, sorted, each once (#356, decided by the maintainer on 2026-11-28)), `approved_by` (for a revision recorded at once by a tightening, the `approved_by` of the revision it narrows, R45; #372 B5), `gate` (optional); the members marked #372 were decided by the maintainer on 2026-11-28 (Q24 and M4) and are not yet in the contract of main (tasks.md, T2c) |
| `plan_observed` | `previous_plan_sha256` (of the plan observed before, absent for the baseline), `plan_sha256` (of the whole observed plan), `part`, `parts`, `items` (list of `{id, type, status, issue, brief, council_report, subject, epic, milestone, story, specification, depends_on, area, units}`, the members that apply to the type, the others left out and refused when given; `specification` is the list `{spec, requirements}` of the task artifact of SPEC-0001; `specification` and `depends_on` are required for a task and `units` (sorted, each once) for a specification, `[]` when there is none (#356, decided by the maintainer on 2026-11-28)), `sprint` (optional `{id, lanes: [{name, paths, issues}]}`); a plan larger than the line limit is split into parts |
| `branch_changes_observed` | `branch`, `head_sha`, `part`, `parts` (from 1; `parts` 1 when the paths fit one line), `paths` (relative, NFC, sorted by code point, without duplicates; the paths of this part: every path added, modified or deleted relative to the base of the branch, and both the old and the new path of a renamed file, #372 B3); the paths of a head are applied when its last part arrives (SPEC-0003 R59, decided by the maintainer on 2026-11-25, SPEC-0003 Q15) |
| `phase_changed` | `from`, `to` |
| `gate_opened` | `kind`, `subject` (artifact identifier or `configuration`, the latter exactly for kind `configuration`; an issue is named by the header `issue`, so `subject` is required for every kind but `merge` and `question`, absent for `merge`, required for a question about an artifact, and absent only when the subject is the issue of the header, which is then given (#356, decided by the maintainer on 2026-11-28)), `question` (for kind `question` only: `{category, text, options, recommendation}`, `options` empty for free-text answers, each option a text that states its cost, `recommendation` one of `options`, absent when the engine asks with fixed options (#356, decided by the maintainer on 2026-11-28)), `proposal` (optional: for a report, a plan or a change, `{file, sha256}`), `configuration` (for kind `configuration` only: the loosening keys with their proposed values, in the shape of `limits_set` and `policy_set`, members not proposed left out) |
| `gate_resolved` | `gate`, `resolution`, `by` (handle) |
| `gate_withdrawn` | `gate`, `reason` (`subject_superseded`, `head_changed`, `checks_failed`, `pull_request_closed`, `bypassed`, `block_valid`, `configuration_replaced`, `review_left`: the issue left `review` while the question of I46 was pending (final check, decided by the maintainer on 2026-11-25)) |
| `gate_waived` | `kind` (a gate kind that a profile may waive, R60; `merge` only while the constant of R65 enables only `supervised`, R52), `subject` (optional, as in `gate_opened`: required for a kind that names its subject, absent for `merge`, and absent only when the subject is the issue of the header, which is then given, as for a question about that issue), `tier` (required for `merge`, absent otherwise), `policy_revision`, `policy_approved_by` (#356, decided by the maintainer on 2026-11-28); and, added by #372 (decided by the maintainer on 2026-11-28, ADR 0032 D4) and not yet in the contract of main (tasks.md, T2c): `profile`, `critical` (boolean, R63), `question` (required for `question`, absent otherwise, as in `gate_opened`: its `category` is the category of the gate class, and its `recommendation` the option that `recommendation_taken` takes, so that neither is repeated in a member of its own; #372 point 3), `resolution` (required for `question`, absent otherwise: `recommendation_taken`, `stop`, `uncovered` or `no_answer`, R62), `proposal` (for `roadmap` and `roadmap_change` only, as in `gate_opened`, the proposal of the validated result of the same decision; Q33) |
| `gate_bypassed` | `gate` (optional), `merge_commit` |
| `approval_recorded` | `gate`, `decision` (`approve` or `reject`), `by`, `proposal_sha256` (for a `roadmap` or `roadmap_change` gate, of the content carried) |
| `question_answered` | `gate`, `text`, `option` (optional), `question_id` (optional, `Q<k>` of a council report), `by` |
| `input_ignored` | `input` (input name, a value of the enum `input_name`, the inputs of the table Inputs (#356, decided by the maintainer on 2026-11-28)), `code`, `pointer` (optional), `expected` (optional, the values accepted at `pointer`, with the meaning of `expected` of an error (#356, decided by the maintainer on 2026-11-28)) |
| `step_started` | `step`, `subject` (for a project step, the brief or report), `executor` (optional), `turn` (boolean), `attempt`, `lens` (for `review`), `verifier` (for `review`, `{executor, holder}` of the agent that runs the lens) |
| `step_completed` | `step`, `outcome` (`completed`, `changes_requested`, `question_raised`), `skipped` (steps skipped after it), `output` (optional `{file, sha256}`), `head_sha` (for `verify`, the head it verified, I10; for `pull_request`, the head the result names, the head of the branch of the issue on the tracker after the step (I44) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability)) |
| `step_retried` | `step`, `error` (`error` or `timeout`), `retries` (from 1, this retry included) |
| `step_failed` | `step`, `cause` (`result_rejected`, `error` or `timeout`), `retries` |
| `attempt_failed` | `attempt`, `source` (`verification`, `pull_request_checks`, `review` or `merge_rejected`), `failing_checks` (check names, sorted, each once; `[]` when no check failed), `uncovered_units` (coverage units, sorted, each once, at least one; required when `source` is `review`, absent otherwise (#356, decided by the maintainer on 2026-11-28)), `note` (`{tried, failed, first_error, next}`) |
| `issue_blocked` | `reason`, `gate` (optional); no target, since the target is computed at the removal (decided by the maintainer on 2026-11-25, final check 2; criterion: stability and maintainability) |
| `issue_unblocked` | `removed` (reason), `resumed_at` (issue state) |
| `subject_resumed` | `subject` (the brief of P9), `by` |
| `issue_done` | `pull_request`, `merge_commit` |
| `issue_superseded` | `superseded_by` (task identifiers) |
| `artifact_status_changed` | `artifact`, `from`, `to`, `by` (optional, the person), `waiver` (optional, the hash of the `gate_waived` event that lets the engine take a person transition, present exactly when the header actor is the engine and the transition is a person transition of SPEC-0001; #372, ADR 0032 D6, decided by the maintainer on 2026-11-28) |
| `budget_exhausted`, `budget_restored` | `scope` (`{kind, id}`, kind `council`, `planning`, `sprint` or `milestone`; `id` the brief, sprint or milestone), `budget` (provider tokens), `provider_tokens` |
| `reconciliation_required` | `subject` (an artifact identifier; absent only when the subject is the issue of the header, which is then given (#356, decided by the maintainer on 2026-11-28)), `code` (a value of the enum `reconciliation_code` of the table Reconciliation codes; it names the inconsistency found, it is not a refusal and not a constant of `Code`), `detail` (optional) |

`checkout_acquired`, `lease_renewed`, `checkout_released`, `session_started`, `session_ended`,
`handover_recorded`, `executor_call_recorded`, `result_rejected`, `summary_recorded`, the pull
request events and the kinds `coverage_planned`, `coverage_verdict` and `coverage_stale` are
owned by SPEC-0003; this machine emits them with the fields that specification defines.

Reconciliation codes (decided by the maintainer on 2026-11-25, counter-review item 64):

| `reconciliation_code` | Recorded by | Inconsistency |
| --- | --- | --- |
| `issue_closed_without_merge` | I35 | The issue was closed, not by its closing pull request |
| `issue_reopened` | I36 | A `done` or `superseded` issue was reopened |
| `merged_without_approval` | I24 | The closing pull request merged without an approved or waived merge gate, or at a head other than the recorded head, which no gate approved (decided by the maintainer on 2026-11-25, final check 3; criterion: stability and maintainability) |
| `merged_after_end` | P13, I36 | A pull request of a `done` or `superseded` issue merged |
| `status_conflict` | Later `plan_observed` | The tracker shows a status that is neither the current nor the previous status of the ledger |
| `pull_request_unlinked` | I15 | The pull request of the branch of the issue does not close the issue (SPEC-0001 R10) |
| `issue_in_two_lanes` | `plan_observed` | An issue is listed in two lanes of the sprint |
| `observation_inconsistent` | R32, I36 | Any other observation without a fact transition |

### Artifact transitions taken by the engine

The engine transitions of SPEC-0001 and their triggers (R43). Person transitions arrive as
`approval` or `status_change_requested` and pass G2 or the approver guard, or are taken by the
engine under a waiver through G7, recorded with the engine as actor and the reference of the
`gate_waived` (SPEC-0001, actor rule, third case; #372, ADR 0032 D6, decided by the maintainer on
2026-11-28). At a claim, the
transitions are recorded in this order: the task, its story, its cited specifications by
identifier in code point order, its epic, its milestone (decided by the maintainer on
2026-11-25, counter-review item 7). At a merge: the task, then its story and its epic.

| Artifact | Transition | Trigger |
| --- | --- | --- |
| Task | `approved` to `implementing` | I1, I2 |
| Task | `implementing` to `approved` | I31 (lease expired), only while `pull_request_step_completed` is false for the issue (decided by the maintainer on 2026-11-25, second counter-review B1 and check N-S2) |
| Task | `implementing` to `done` | I18, I24 |
| Task | `approved` to `done` | I24, when the closing pull request merges while the task is `approved` (SPEC-0001 as amended; decided by the maintainer on 2026-11-25, counter-review item 27) |
| Milestone, epic | `approved` to `implementing` | First claim of a task of it |
| Story | `approved` to `implementing` | First claim of a task that names it |
| Specification | `approved` to `implementing` | First claim of a task that cites it |
| Story, epic | `implementing` to `done` | A task of it reaches `done` or `superseded` and every task of it is `done` or `superseded`, at least one `done` |
| Gate issue | `draft` to `done`; `draft` to `superseded` | G2 on its gate; G3 or G5 on its gate |
| Change delta | `approved` to `implementing`; `implementing` to `done` | Owned by SPEC-0009 (R3), not taken by this machine |

### Stop reasons

`stop_reason` (R42) holds each value of `question_category`, for a pending question, and each
value of `hold_reason` other than `question`, for a held issue (table Holds), by reference to
those enums, without repeating their values; and its own values `approval_required` (a pending
gate other than a question), `budget_exhausted` (a token budget of a scope, R29),
`verification_reserve_exhausted` (the verification reserve in invocations, SPEC-0006 R10),
`rejected_awaiting_input`, `engine_account_is_approver`, `run_not_started` (R46),
`awaiting_checks` (R38), `no_active_sprint` (a reconciliation that belongs to no milestone while
no sprint is active, section Limits and budgets; no existing value fits, since no budget is
exhausted and no person is awaited: the plan lacks a sprint; decided by the maintainer on
2026-11-25; the value and its description are in the slice, task T8, and the behaviour of AC83
is outside it, decided by the maintainer on 2026-11-25) and `ledger_broken`. Each stop names its gate, question, issue, scope or subject (final check, decided by the maintainer on 2026-11-25).
A waived gate reports no stop reason, and its mark `critical` is a notification, never a stop
(R63); a hold that a waived question leaves reports the stop reason of its hold reason, as every
hold does; `rejected_awaiting_input` is reported under every profile (R12). A stop names one
subject and stops only it and the work that depends on it (R64); `engine_account_is_approver`,
`run_not_started` and `ledger_broken` are the stops of the whole loop (R42, R46) (#372, ADR 0032
D4 and D5, decided by the maintainer on 2026-11-28).
`wayloop next` and `wayloop status` return them (SPEC-0004).

### Errors

Refusals use the error report of ADR 0009 C3 as amended, built from the types of
`wayloop-schemas`: every code is a constant of `Code`, every reason a value of `Reason`, and no
code or reason is spelt anywhere else (ADR 0030 G1). Pointers follow RFC 6901 from the root of
the input sent, or of the document given by `document` when the input holds a list `documents`
(SPEC-0004 R2); the field that names the subject (`/issue`, `/dispatch`, `/expected_revision`)
carries the error. The optional member `found` of the error holds the values that the refused
condition found, in the input or in the state; its one definition is in SPEC-0003 section
Contracts of the ledger, and the shape it takes for each code is given in the row of that code
below (decided by the maintainer on 2026-11-25, counter-review item 65; one definition and a shape
per code, second counter-review S5). A code whose row gives no shape of `found` never carries
it. A new meaning gets a new code (ADR 0009 C8). A code used here and
defined by SPEC-0001 or SPEC-0003 is listed with a reference, not defined again.

Severity: `refusal`, the command or input is refused and nothing is recorded; `recorded`, the
code is carried by an event (`input_ignored`, `result_rejected`) because a result or an
observation is not refused; `readiness`, the code is reported for an issue that is not ready
(R19) and refuses a claim.

| Requirement or row | Code | Reason | Severity | `expected` |
| --- | --- | --- | --- | --- |
| R4 | `input_class` | `missing`, `unknown_field` | refusal | The field the class requires (`dispatch` or `external_id`); none for `unknown_field`. A command without `expected_revision` gets `command_input` of SPEC-0004 |
| R45, R53 | `approvers_empty` | `missing` | refusal | None |
| R44, R53 | `approver_duplicate` | `duplicate` | refusal | None; the repeated handle in `pointers` |
| R53 | `limit_range` | `range` | refusal | None; the minimum in `message`; `found`: the value given, an integer |
| R18 | `transition_not_allowed` | `state` | refusal, readiness | The states from which the transition is allowed |
| R18 | `step_mismatch` | `state` | refusal | The current state |
| R18, R23 | `result_kind_mismatch` | `enum` | recorded (`result_rejected`) | The result kinds and outcomes the step of the dispatch accepts |
| R23, I6 to I9, I13, I27, I44; SPEC-0003 R21 | `result_schema` | The reasons the schema interpreter gives: `missing`, `unknown_field`, `type`, `enum`, `length`, `range`, `syntax`, `requires` | recorded (`result_rejected`) | As the schema interpreter gives them (decided by the maintainer on 2026-11-25, second counter-review B7) |
| I1, I2 | `session_not_open` | `state` | refusal | None |
| I3, P3 | `dispatch_open` | `state` | refusal | None; `found`: the open dispatch, a `DispatchRef` |
| P3 | `project_step_not_applicable` | `state` | refusal | None |
| P12, section Limits and budgets | `no_active_sprint` | `state` | refusal | None; a `reconcile` step of a reconciliation that belongs to no milestone has no budget scope to charge while no sprint is active, so the request is refused and nothing is recorded; the same value is the stop reason of section Stop reasons (decided by the maintainer on 2026-11-25) |
| R19 | `task_not_approved`, `plan_not_approved`, `specification_not_approved` | `state` | readiness | The accepted statuses |
| R19 | `dependency_not_done` | `state` | readiness | `done` |
| R19, I3 | `issue_on_hold` | `state` | readiness, refusal | None |
| R19 | `lane_busy` | `conflict` | readiness | None; `found`: the issue that occupies the lane, an issue number |
| R19 | `checkout_held` | Defined by SPEC-0003 (R10) | readiness | |
| R19 | `not_in_lane` | `missing` | readiness | None |
| R19 | `awaiting_external` | `state` | readiness | None |
| R19 | `area_paths_overlap` | `conflict` | refusal | None; the overlapping areas in `pointers` |
| R19, R29, I3, P3 | `budget_exhausted` | `range` | readiness, refusal | None |
| R21 | `dispatch_stale` | `stale` | refusal | The open dispatch, when one exists |
| I3, S2 to S5 | `checkout_not_held` | Defined by SPEC-0003 (R48) | refusal | |
| S2, S5 | `handover_input` | Defined by SPEC-0001 (R22) | refusal | |
| S2, S5 | `handover_budget` | Defined by SPEC-0003 (R12) | refusal | |
| I3, R49 | `verifier_not_independent` | `conflict` | refusal | None; the step that the verifier ran in `pointers` |
| I3, R49 | `lens_not_expected` | `state` | refusal | The lens R49 expects next |
| I3, R49 | `head_not_observed` | `state` | refusal | `verified_head`, the head whose changed paths are not yet recorded |
| I5, R20 | `checkout_mismatch` | `conflict` | recorded (`result_rejected`) | The branch and worktree names of the checkout |
| R52 | `policy_skip_not_allowed` | `enum` | refusal | `counter_review` |
| R52, R65 | `policy_waiver_not_allowed` | `enum` | refusal | While the constant of R65 enables only `supervised`: `small` for a tier of `merge`, `merge` for another kind; for a profile, the profiles the constant enables (ADR 0032 D7; #372, Q30, decided by the maintainer on 2026-11-28) |
| R52, R61 | `policy_floor_not_waivable` | `enum`, `missing` | refusal | One meaning: the policy removes a protection of the floor. For an entry of `waived_gates` (`enum`), at the pointer of its `kind`, or of the category for a `question`: the kinds, or the categories of `question`, that are waivable and that the constant of R65 enables at that moment, a list that may be empty (#372, decided by the maintainer on 2026-11-29, review of #375, item 6); for `security_sensitive_paths` without the project file (`missing`): `wayloop.toml` (#372, ADR 0032 D1, Q24, B3 and point 9, decided by the maintainer on 2026-11-28) |
| R52 | `policy_override_conflict` | `conflict` | refusal | None; the two entries in `pointers` (#372, Q24, decided by the maintainer on 2026-11-28) |
| R52 | `policy_merge_gates_unordered` | `conflict` | refusal | None; the entries of `waived_gates` and `kept_gates` that name a tier of `merge`, in `pointers`; the merge of a tier is a person gate while the merge of a higher tier is waived (#372, B4, decided by the maintainer on 2026-11-28; the name, #372, decided by the maintainer on 2026-11-28) |
| R53 | `budget_missing` | `missing` | refusal | The budget keys not given |
| R53, Names of a checkout | `project_name_invalid` | `missing`, `syntax` | refusal | None; for `syntax`, the slug that the producer gives for the name in `fix`, left out when it is the fallback `work` (N4) |
| R14, G6 | `actor_not_authorised` | `requires` | recorded (`input_ignored`) | None |
| R15 | `question_unanswered`, `checks_not_green`, `plan_changed` | `requires` | recorded (`input_ignored`) | None; `checks_not_green` is the approval of a merge gate while `required_checks_green` does not hold (section Named conditions) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability) |
| R15, P1, P4, P6 | `subject_invalid` | `requires` | recorded (`input_ignored`, or `result_rejected` for P4 and P6) | None; the first error of the subject in `message` |
| R15 | `configuration_unchanged` | `requires` | recorded (`input_ignored`) | None |
| P7 | `proposal_hash_mismatch` | `conflict` | recorded (`input_ignored`) | The SHA-256 of the proposal of the gate |
| P10, P11, I34 | `transition_refused` | Defined by SPEC-0001 (R13) | recorded (`input_ignored`) | |
| R23, R24 | `checklist_incomplete`, `objection_unruled`, `vote_missing` | `missing` | recorded (`result_rejected`) | The missing requirements, objections or coverage units |
| I27 | `question_invalid` | `missing` | recorded (`result_rejected`) | The missing members of the question |
| R23, I13 | `verdict_commit_stale`, `verdict_tree_dirty` | Defined by SPEC-0003 (R17) | recorded (`result_rejected`) | |
| G4 | `option_unknown` | `enum` | recorded (`input_ignored`) | `retry`, `stop` |
| R37, I23 | `head_stale` | `stale` | recorded (`input_ignored`) | The recorded head. One meaning: a check run or a review names a head `h` for which `stale_head(h)` holds (section Named conditions) (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning); it does not affect the issue, and the conclusions of a check run are kept in `seen_checks` at that head (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability) |
| R37, I21, I22, I39, I41, I43 | `head_unchanged` | `state` | recorded (`input_ignored`) | The recorded head. One meaning: a `pull_request_synchronized` names a head `h` for which `new_head(h)` does not hold, the recorded head; nothing else changes (decided by the maintainer on 2026-11-28, final check 5; criterion: one code, one meaning) |
| R37, I10, I44, Q23 | `result_head_mismatch` | `state` | recorded (`result_rejected`, under I28 or I29) | None for I10; `verified_head` for I44; `found`: the head the result named, a commit SHA. One meaning: a result names a head that is not the one its step must check (I10: `stale_head(h)` holds for the head `h` it verified, or `h` is the recorded head while `head_pending` is true, Q23 (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability)) or produce (I44: the head is not `verified_head` while `moved_after_verify` does not hold) (conditions named (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability)) (decided by the maintainer on 2026-11-28, final check 5; criterion: stability and maintainability) |
| Input classes, G2, I45 | `no_effect` | `state` | recorded (`input_ignored`) | None |
| R41 | `revision_stale` | `stale` | refusal | The current revision |

### Examples

`examples/` holds scenarios used by AC43, in the trace format below (R58). Each scenario is a
YAML document validated by the trace schema `specs/0002-state-machine/examples/trace.schema.json`,
which the runner of task T11 of `tasks.md` reads; the schema is a test fixture of this
specification, not a contract of the engine.

- `scenario`: identifier, `snake_case`.
- `configuration`: the approvers, limits, budgets and policy recorded by the first `limits_set`
  and `policy_set`, in their payload shapes. The policy states every member of the autonomy,
  `autonomy_profile` included, and never relies on a default of `genesis`; the scenarios of the
  slice state `autonomy_profile: supervised` (#372 point 11, decided by the maintainer on 2026-11-28).
- `initial`: the state before the first input, given as a list of events of the catalogue to
  apply from `ledger_created`, never as a state shape, so that the initial state is reached by
  `apply` and checked by the invariants.
- `steps`: a list; each entry is one of `input` (the input, its class and its fields, every field
  its schema requires, `expected_revision` and the time `at` included), `due_events` (`now`) or
  `next_steps` (`integrity`, `free_workers`), with `expect`: the expected `issue_state`, holds,
  checkout, refusal codes in order, recorded event kinds in order, and any payload member.
- Symbols: a value written `$<name>`, such as `$D1` for a dispatch, `$G1` for a gate, `$rev12`
  for a revision or `$H1` for a head, is bound by the runner to the value the engine produced at
  its first appearance in an `expect`, and compared at every later appearance. A symbol used in an
  input before it is bound fails the scenario. Heads are given as symbols bound by the first
  input that names them.

The four scenarios were written before the amendments of 2026-11-25. Task T11 rewrites them in
this format and to these amendments (expected revisions, the names of the checkout, the release
at the end of the `pull_request` step, the absence of `summary_recorded`); until then they are
not normative.

- `issue-cycle.happy-path.yaml`: claim to `done` for an issue of tier `substantial`.
- `issue-cycle.repeated-failure.yaml`: two failures of one check, the question, the answer `retry`.
- `issue-cycle.release-and-stale.yaml`: a scoped revision accepted, a stale command, a lease
  expiry, a stale result whose cost is kept, a new claim that resumes.
- `issue-cycle.small-tier-waiver.yaml`: an issue of tier `small` merged under the policy waiver,
  the profile `supervised` with `waived_gates` holding `{kind: merge, tiers: [small]}`; the other
  three state `supervised` with `waived_gates` empty.

## Interfaces
- Core: `decide`, `apply`, `due_events` and `next_steps` of section The functions of the core, and `genesis`, the decision of `wayloop init` in the same section (second counter-review S2), in `crates/wayloop-core`; the constant transition table of R54; enums `issue_state` (from `IssueStep`), `gate_kind`, `gate_state`, `resolution`, `hold_reason`, `question_category`, `stop_reason`, `action_kind`, `phase`, `reconciliation_code`, `integrity`, `autonomy_profile` and `waived_resolution` (section Autonomy profiles; #372); the constant `ENABLED_AUTONOMY_PROFILES` (R65), and `risk_tier`, the enum of section Risk tier, which the policy of SPEC-0021 uses. The lens is the enum of SPEC-0003 section Coverage and verification, imported, not defined here. Enums that reach a contract are types of `wayloop-schemas` (ADR 0030 G1). Value types `Timestamp`, `Revision`, `DispatchRef`, `GateRef`, `ProviderTokens` and `SizeTokens` (SPEC-0003 section Contracts of the ledger). All new.
- `wayloop next` returns `actions`, `ready` (issues, then stale coverage units) and `stops`; `wayloop status` returns the phase, the gates, and the state, holds and stop reasons of every issue (SPEC-0004). Both report `meta.revision`. Their data types are output contracts of the area `commands`, generated, in the envelope `Envelope<D>` (ADR 0030 G1, G5); new output members are additive.
- Commands that change state (`claim`, step requests, session end, run start) take `expected_revision` (SPEC-0004 R5) and refuse with `revision_stale`; lease renewal takes none (table Subjects of commands).
- Events: the payloads of section Events for the kinds owned here, as types of `wayloop-schemas` registered in `contract::CONTRACTS` with the area, names and rules of SPEC-0003 section Contracts of the ledger; snapshots and their history are generated (ADR 0030 G5, G6). New, with the new kind `subject_resumed`.
- Configuration: the keys of section Limits and budgets and the list `approvers`, in the project file of ADR 0010, written by `wayloop init`; changes reach the state only under R45. New.
- Error codes of section Errors, as constants of `Code`; reasons from `Reason` (`wayloop-schemas`). New.
- Test fixtures: the trace schema of section Examples. New; not a contract.

## Dependencies
- SPEC-0001 (Approved): statuses, allowed transitions, hand-over `step` values; amended on 2026-11-25 for the task transition `approved` to `done`, the gate issue of a rejected gate, the condition of the task transition `implementing` to `approved` (second counter-review B1) and the task member `branch_type` (B10).
- ADR 0009, amended on 2026-11-25 for the member `found` of the error and for the segment bound and the order of the checks of C6 (second counter-review S5).
- SPEC-0003: the event catalogue, the envelope of events, the payloads of checkout, session, hand-over, cost, rejected results, pull request and coverage events, `due_events` timing, the lease (section Clock times), the rule of a stale unit (R16) that R51 applies, and the member `found` of an error.
- ADR 0029 amended constitution IV for the merge waiver of the tier `small`; it is superseded by ADR 0032 (Accepted on 2026-11-28, #369), which amends constitution IV again for the autonomy profiles (R17, R60 to R66). The waiver of ADR 0029 holds as the profile `supervised` with one override.
- #370 (rollback of the work of an agent, planned, SPEC-0023): the profiles `critical` and `delegated`, and every waiver beyond `merge` of the tier `small`, are enabled only by the pull request that delivers it, which widens the constant of R65 together with the notifications of SPEC-0007 R10.
- SPEC-0021 R7: the record of each waiver of a rule with the person who gave it, which R66 reads (Q34).
- #356 (PR #368, open at the time of this amendment): the flat policy, `waived_gates` as `{kind, tiers}` and the optional `subject` of `gate_waived`, on which section Configuration in the state and the payloads above build.
- ADR 0009 C6, as amended by #233, is the scoped staleness rule applied by section Revisions (R41).
- ADR 0030 (Accepted): payloads, inputs and outputs are generated contracts.
- SPEC-0004 R2, R14 and R18 as amended: error report with `document`, entry point, `error` without `data`.
- #228 is done: the `IssueStep` identifiers are the `snake_case` values used here.
- #347: the allowed status transitions of SPEC-0001 as data in the core, which the guards "SPEC-0001 transition allowed" of P10, P11 and I34 and the transitions of R43 use.
- SPEC-0003 section Coverage and verification (#309): lenses, coverage units, votes and their events; SPEC-0006 R11 sizes the reserve of the verifiers of R8 and R11; SPEC-0009 R10 and R11 own the question of a `needs_validation` verdict and the convergence run.
- ADR 0011, ADR 0012 and ADR 0013 are Proposed; executors, gates on the tracker and lanes depend on them.
- Draft specifications this one cites: SPEC-0004 (R5, R11, R14, R18), SPEC-0021 (path patterns, prefixes in M1), SPEC-0006 (reserve), SPEC-0005 and SPEC-0007 (mapping of approvals and handles). The slice of `plan.md` uses none of their unbuilt parts.
- Follow-up changes in other specifications are listed in the report of the pull request that proposes this specification for approval.

## Plan and tasks
`plan.md` and `tasks.md` hold the smallest vertical slice of the issue cycle, decided by the
maintainer on 2026-11-25 (counter-review section 4). Tasks #48 (transition table and guards),
#49 (next step and ready work) and #58 (dry run on local fixtures) implement it, with #347 and
the minimal parts of #161 and #162 that the slice needs.

## Open questions
- [x] **Q1. Which steps does the tier `small` skip?** Decided by the maintainer on 2026-11-17: (b), `small` skips both `counter_review` and `review`, set per tier in the policy, with the tier computed by the engine from the area and the observed diff (R25, section Risk tier). The skip of `review` by the policy was replaced on 2026-11-22 by Q11: `review` follows the tier.
- [x] **Q2. May the loop merge an issue of tier `small` without a person at the gate?** Decided by the maintainer on 2026-11-17: the project policy may waive the merge gate for `small`; ADR 0029 amends constitution IV. The engine records `gate_waived` with the policy revision and the person who approved it, never `gate_resolved`; a policy change that widens `small` or adds a waiver passes the `configuration` gate (R45, R17). Generalised on 2026-11-28 by ADR 0032, which supersedes ADR 0029 (#372, section Autonomy profiles).
- [x] **Q3. When is an expected revision stale?** Decided by the maintainer on 2026-11-17: (b), scoped to the issue of the command, or to the phase, gates and plan for a project command; guards are evaluated again under the writer lock; ADR 0009 C6 is amended (R41, section Revisions). Completed by the maintainer on 2026-11-25 (counter-review items 60 to 62): the table Subjects of commands, and a revision older than the current segment is stale.
- [x] **Q4. Where does a new claim resume after a release?** Decided by the maintainer on 2026-11-17: (a), at the state reached.
- [x] **Q5. Which issues are ready without an active sprint?** Decided by the maintainer on 2026-11-17: (b), each area of the policy is a lane; a policy with overlapping area paths is refused, and an issue without area is not in a lane (`not_in_lane`).
- [x] **Q6. Default limits.** Decided by the maintainer on 2026-11-17: (a), turns 20, attempts 3, same failure 2, executor retries 2, lease 120 minutes under the single key `limits.lease_minutes`, recorded in `limits_set`, with a heartbeat every quarter of the lease (R22).
- [x] **Q7. What happens when the pull request of an issue is closed without merge?** Decided by the maintainer on 2026-11-17: (a), hold with `pull_request_closed`; the pull request is cleared, and `pull_request_reopened` restores it (R36).
- [x] **Q8. What is a budget scope?** Decided by the maintainer on 2026-11-17: phase budgets for `intake`, `council` and `planning`, a budget per sprint, and a budget per milestone in `delivery` (section Limits and budgets). Amended by the maintainer on 2026-11-25 (counter-review item 22): the budget follows the step kind, counted per brief; a reconciliation step charges its milestone; `budgets.intake` is removed.
- [x] **Q9. Who is an authorised approver?** Decided by the maintainer on 2026-11-17: an explicit list written by `wayloop init`, run by a person. Adding an approver or raising a limit or a budget opens a gate of kind `configuration` that only an already recorded approver resolves; decreases apply at once. The runtime reports its account in `run_started`, and the engine proposes nothing while that account is an approver (R45, R46, R44).
- [x] **Q10. Which tier is each risk level of R8, R11 and SPEC-0006 R11?** Decided by the maintainer on 2026-11-22: (a), one set of names: high is `contract`, medium is `substantial`, low is `small`, defined once in section Risk tier. R8, R11, AC4 and AC7 are written with the tier names, and SPEC-0006 R11 is amended in this pull request to use them.
- [x] **Q11. May the policy keep `review` for `small`, or skip it for another tier?** Decided by the maintainer on 2026-11-22: (a), `review` follows the risk tier for every tier (R8, R11); the policy may skip only `counter_review` (R25, section Review by risk tier). This replaces the part of Q1 that let the policy skip `review`.
- [x] **Q12. What is the one repetition of the panel that R8 allows?** Decided by the maintainer on 2026-11-22: (a), one more dispatch of one lens of the same review step when its verifier fails or its result is rejected, in place of `limits.executor_retries` for the review of `contract`, so that the panel costs at most four invocations, as SPEC-0006 R11 reserves (R8, AC4).
- [x] **Q13. Does the review budget match the reserve of SPEC-0006 R11?** Decided by the maintainer on 2026-11-22: the reserve covers one complete review pass with its retries: three invocations for `substantial` (one verifier and two retries) and four for `contract` (three verifiers and one repetition), none for `small`, with the default limits; the reserve is derived from the recorded `limits.executor_retries` by the formula of section Limits and budgets, Units, and SPEC-0006 R9 to R11, AC5 to AC7 refer to it. Completed by the maintainer on 2026-11-22: a dispatch of `review` covered by the reserve is exempt from an exhausted token budget, so that work already built is always verified (R29, section Limits and budgets, Units, SPEC-0006 R12); an exhausted reserve has its own stop reason, `verification_reserve_exhausted`. The reserve counts invocations and the token budgets are a separate limit, both stated once in section Limits and budgets; SPEC-0006 R12 is aligned with R29: an exhausted token budget stops the steps of its scope, not the whole loop.
- [x] **Q14. How is a specification approved?** (Counter-review item 26; outside the slice.) Decided by the maintainer on 2026-11-25: (b), the observed merge, by a recorded approver, of the pull request that sets the specification to `Approved`, recorded as `approval_recorded` on the gate opened by `specification_submitted`, with no change of the gate issue (section Gates and approval states).
- [x] **Q15. When is the checkout released after the pull request, and with which reason?** (Found while applying counter-review items 27 and 35.) Decided by the maintainer on 2026-11-25: (a), at the result of the `pull_request` step (I44), for an open and an update alike, with the new reason `awaiting_checks`; `awaiting_merge` is removed from the reasons, since no released version holds it (R35, I44, SPEC-0003 Payloads).
- [x] **Q16. How are the branch and the worktree of a checkout named?** (Found while applying counter-review item 28.) Decided by the maintainer on 2026-11-25: (b) for the type, a new optional member of the task artifact (SPEC-0001, Task, as amended), with `feat` until it is built; the member is named `branch_type`, since `type` already names the artifact type of an item of `plan_observed` (decided by the maintainer on 2026-11-25, second counter-review B10); (a) for the worktree, `<project>-<issue>` (section Names of a checkout). The source of the name of the project is Q21.
- [x] **Q17. What happens when the changed paths at `verified_head` reach an issue of tier `small` waiting at `review`?** (Found while applying counter-review item 33.) Decided by the maintainer on 2026-11-25: (a), the row I48.
- [x] **Q18. Which milestone does a reconciliation step charge when its subject has none?** (Found while applying counter-review item 22; outside the slice.) Options: (a) the milestone of the item whose inconsistency started the reconciliation, and a project-level reconciliation, such as a broken plan, is not proposed without one; (b) project-level reconciliations charge `budgets.planning` of the brief of the latest approved milestone; (c) a new budget `budgets.reconcile`, against the decision of item 22. Decided by the maintainer on 2026-11-25 (second counter-review check), corrected the same day with Q22: none of the three; a reconciliation that belongs to no milestone charges `budgets.sprint` of the active sprint, and with no active sprint it is not proposed (stop reason `no_active_sprint`; section Limits and budgets, section Stop reasons).
- [x] **Q19. Does a new head pushed outside a step, at `pull_request` without dispatch or at `merge`, return the issue to `verify`?** (Found while applying counter-review item 34.) Decided by the maintainer on 2026-11-25: (a), I22 applies only at the head `verified_head`, and any other head follows I39, back to `verify`.
- [x] **Q20. What happens to a run of the required checks at the recorded head that arrives while the dispatch of `pull_request` is still open?** (Found while applying counter-review item 35.) Decided by the maintainer on 2026-11-25: (a), the run is recorded and kept in `checks` (I49), and I44 applies the row it selects when it closes the dispatch.
- [x] **Q21. Where does the name of the project in the worktree name come from, and how does it reach the state?** (Found while applying Q16.) Decided by the maintainer on 2026-11-25: (a), a key `project.name` of `wayloop.toml`, given to `wayloop init`, checked as a slug of SPEC-0001 R11 (`project_name_invalid`) and recorded as `project_name` in the first `policy_set` (section Names of a checkout, AC64).
- [x] **Q22. What is the budget of the run in progress that Q18 charges?** (Found while recording Q18; outside the slice.) The table of section Limits and budgets has no run scope: its scopes are the brief (`budgets.council`, `budgets.planning`), the sprint and the milestone, and item 22 added no budget. Open when found: the key of the budget (a new key such as `budgets.run`, or an existing key counted per run), the identifier of a run (for example the `seq` of its `run_started`), its default and minimum, and what is charged when no `run_started` is recorded (R46 proposes no action then, so a reconciliation may never be dispatched without a run). Decided by the maintainer on 2026-11-25: the budget meant is `budgets.sprint` of the active sprint, not a budget of the run; no key, identifier or default is added, and with no active sprint the reconciliation is not proposed and `next_steps` reports `no_active_sprint` (AC83). This corrects the wording of Q18.
- [x] **Q23. What happens when the `pull_request` step pushes nothing after a failed required check?** (Found on 2026-11-28 while applying final check 6, S1.) A required check fails at H1 (I20: `head_pending` true, issue to `build`); `build` adds no commit, `verify` passes at H1, which is the recorded head, so I10 accepts it; the `pull_request` step pushes nothing and names H1, which equals `verified_head`, so I44 accepts it. While `head_pending` is true, I44 applies no row of the checks and waits for a new head that no actor will push, and the table Ready work and lanes makes the issue ready again for the `pull_request` step; engine steps count no turn and `retries` reset at each `step_completed`, so the cycle grows no counter (AC86 E4 and E5 would report it). Options: (a) I10 rejects a pass at the recorded head while `head_pending` is true, with `result_head_mismatch` (the step must check a new head), bounded by I28, I29; (b) I44 rejects a result naming the recorded head while `head_pending` is true, with `result_head_mismatch`, bounded the same way; (c) such a result ends the attempt as a failure of R26, counted by R27. Each keeps one code with one meaning; (a) stops earliest, before a `pull_request` dispatch. Decided by the maintainer on 2026-11-28, final check 6 (criterion: stability and maintainability): (a). I10 rejects a pass at the recorded head while `head_pending` is true with `result_head_mismatch`, whose meaning is unchanged (the result names a head that is not the one the step must check, since a failed required check asks for a new head); the retries are bounded by I28 and I29 and end in the hold `executor_failure` that a person sees (I10, R37, section Errors, AC84).
- [x] **Q24. What is the shape of the autonomy in the policy contract, and which codes refuse it?** (Left open by ADR 0032, which named `autonomy` with `profile` and an ordered list `overrides`.) Decided by the maintainer on 2026-11-28 (#372, M4): (a), flat members at the root: `autonomy_profile`, `waived_gates` (the entries of #356 extended with `categories`, which remove a gate class) and `kept_gates` (which add one); a gate class in both is refused with `policy_override_conflict` rather than resolved by order, and an override of the floor with `policy_floor_not_waivable`, because a nested `autonomy` puts an override at a fifth level of objects in `gate_opened` of kind `configuration`, beyond ADR 0009 C4, and an ordered list breaks the sorted lists of #356. ADR 0032 D1 carries a dated amendment line (R52, R60, sections Configuration in the state, Events, Errors).
- [x] **Q25. Which hold does a waived `repeated_failure` leave?** Decided by the maintainer on 2026-11-28 (#372, with point 6): (a), the hold `stopped_by_policy`, entered by G7, removed by an approver with `unblock_requested`, with the effect of the answer `retry`. The hold `stopped_by_person` would record a person's act that no person took, against constitution IV (a waiver is never recorded as a person's act) and the rule of AGENTS.md that each field keeps one meaning (R62, table Holds).
- [x] **Q26. How is a waived `invalid_tracker_block` recorded?** Decided by the maintainer on 2026-11-28 (#372, with point 5): (a), `gate_waived` with the resolution `no_answer` and the hold `awaiting_valid_block`, a name distinct from the category and from the observation `tracker_block_invalid`, removed by a valid `plan_observed` of the item or by an approver with `unblock_requested`; a block that names no issue records no hold, and the approvers are informed by the notification of the critical waiver only (R62, R63, table Holds).
- [x] **Q27. Which profile does `wayloop init` record by default before rollback is delivered?** Decided by the maintainer on 2026-11-28 (#372, M2 and B10): (a), `supervised` with the merge of tier `small` waived, the behaviour of version 1, while the constant of R65 enables only `supervised`; `delegated` once it enables the three profiles. The default applies only at `genesis`: an absent member in a later run is unchanged, and a new version of the engine never changes a recorded profile (R45, R53, AC93).
- [x] **Q28. Does the floor of the security-sensitive paths apply before rollback, to the waiver of `merge` of the tier `small`?** Decided by the maintainer on 2026-11-28 (#372): (a), yes, from the version that introduces `security_sensitive_paths` (R66).
- [x] **Q29. Must the engine detect actions that touch secrets or permissions, or that are destructive or irreversible, other than through the two question categories and the marked paths?** Decided by the maintainer on 2026-11-28 (#372): (a), no; in M1 the engine knows them only through the questions `security_sensitive_action` and `irreversible_action` and the security-sensitive paths, with the default paths of `genesis` (B3). The guarantee against an action an agent does not declare is the confinement of the executor (SPEC-0006), which no waiver widens; the guide of the profiles states the limit, and any other detection is a later rule of SPEC-0021 (section Autonomy profiles).
- [x] **Q30. How does the engine know that rollback is delivered?** Decided by the maintainer on 2026-11-28 (#372, M2 and B9): neither option as written: a constant `ENABLED_AUTONOMY_PROFILES` of `wayloop-core` lists the enabled profiles; it lists only `supervised` until the pull request that delivers rollback (#370, SPEC-0023) widens it, together with the notifications of SPEC-0007 R10. No configuration or flag changes it (R65).
- [x] **Q31. How does the explorer check that a hold on one issue never stops a ready issue of another lane?** Decided by the maintainer on 2026-11-28 (#372): (b), the explorer keeps one issue; E7 is checked by AC91 on the real code, with its property test, and by a structural test that the readiness of an issue X reads only X, the occupant of its lane, its `depends_on` and its budget scopes (AC91, AC92).
- [x] **Q32. What happens to a waivable gate whose subject guards do not hold, and to the gate issue of a waived gate?** Decided by the maintainer on 2026-11-28 (#372, with point 10): (a) the gate is opened as a person gate (G1); (a) the gate issue moves to `done` with the engine as actor, no `approved_by` and the member `waiver` (SPEC-0001 Q7); for a specification, G7 applies at the merge of the pull request that sets it to `Approved`, and only while it has no open question (section Gates and approval states, AC94, AC96).
- [x] **Q33. Does a waived `roadmap` or `roadmap_change` gate apply the proposal of the gate without the carried content?** Decided by the maintainer on 2026-11-28 (#372): (a), `gate_waived` carries the `proposal` `{file, sha256}`, and the content applied is the validated `plan_proposal` or `roadmap_change_proposal` of the result decided in the same `decide`, so that no content is read by the runtime afterwards (section Gates and approval states; SPEC-0007 R4).
- [x] **Q34. How does the engine know, before SPEC-0021 is built, that a pull request uses a waiver of a rule that no recorded approver gave (R66)?** (#372, found while applying B2 on 2026-11-28.) R66 reads the waivers that SPEC-0021 R7 records with the person who gave each one; until SPEC-0021 is built no rule waiver is recorded, and under version 1 a pull request of tier `small` whose rule waiver an agent gave still merges without a person, as it does today. Decided by the maintainer on 2026-11-28 (#372): (a), SPEC-0021 R7 recording each rule waiver with its giver is a precondition of the widening of the constant of R65; until then the limit is written in the guide of the profiles (R65, SPEC-0021 R7).
- [x] **Q35. Does a merge waiver silence a review that requests changes?** Decided by the maintainer on 2026-11-29 (#372, review of #375, Q-A): no. A `changes_requested` by a recorded approver at the recorded head, after `gate_waived` of kind `merge` and before the merge, applies I19 with no `approval_recorded` and no `gate_resolved`, and the issue returns to `build` (section Gates and approval states, AC97).
- [x] **Q36. How does `genesis` derive the default security-sensitive paths?** Decided by the maintainer on 2026-11-29 (#372, review of #375, Q-B): from the constant `DEFAULT_SECURITY_SENSITIVE_PATHS`: `.github/`, the project file, the files that define and run the required checks (task runner files, `scripts/`, build manifests, lint configuration) and the instructions of the agents (`.agents/`, `AGENTS.md`, `CLAUDE.md`), listed once in `meta.defaults_applied`; removal follows the floor (section Autonomy profiles, R53, AC93).
- [x] **Q37. Does a new sprint reset the count of waived roadmap changes?** Decided by the maintainer on 2026-11-29 (#372, review of #375, Q-C): not when the sprint was opened or activated by a change applied under a waiver; it continues the count of the sprint active when that change was waived (R67, AC95).
- [x] **Q38. What happens when a rule waiver by a non-approver appears after a merge waiver?** Decided by the maintainer on 2026-11-29 (#372, review of #375, Q-D): a `waiver_used` by an actor who is not a recorded approver, observed after `gate_waived` of kind `merge` and before the merge, withdraws the waiver: `gate_opened` of kind `merge` is recorded and the merge waits for a person (section Gates and approval states, AC97).
