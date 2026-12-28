# Plan to deliver T7b of SPEC-0002 (gates, merge, holds)

Prepared by the planner on 2026-12-28 from the main checkout (`main` at 52072b1) and the branch
of #515 in `/home/claude/wayloop-t7a` (`feat/515-reopen-after-review`, I26 and R87, not merged).
Nothing in the repository was changed. This is a proposal for the maintainer: the split into
issues is a roadmap change, applied only after approval with `scripts/roadmap.py new`.

## 1. Starting point

Facts read in the code and the specification, which shape the plan.

- `decide` builds the issue rows of `BUILT` (`crates/wayloop-core/src/state/decide.rs`). Not
  built: I13, I14, I38 (wait for SPEC-0008 Q73, T6b), I18, I19, I24, I30, I31 (T7c), I32 to
  I37, I45. Every input that names no issue is refused as an internal error, so no project row
  is decided yet: not P13, and not `plan_observed`, not even the baseline plan.
- The gate machine of an issue is decided only through I16 (open) and I17 (waive) of the merge
  gate and the question gates that rows open. No `approval` or `answer` is decided yet (G2, G3,
  G4, G6), and no question is ever waived by `decide` (G7 for questions), since R65 enables only
  `supervised`.
- Provisional refusals that T7b replaces: `pull_request::changes_awaited` (parts of a
  `branch_changes_observed`, (u); status changes R79 cannot compare, (x)),
  `decide::awaiting_changes` (waived `lane_overlap`, (z)), and on the branch of #515 the reopen
  that I26 does not take (R32).
- The state contract (`crates/wayloop-schemas/src/state/document.rs`) has no member for the
  subject of a gate, the revision of a dropped item, the parts kept of a plan or of a head, the
  accepted status changes, or the previous status of a plan item. `HoldReason` has no
  `issue_of_several_tasks` and `task_left_plan`. The kind `issue_base_moved` is not registered.
  The code `plan_part_mismatch` does not exist.
- `apply` already handles `lane_yielded` (R89) and the lane occupancy helpers exist
  (`view::lane_occupied`, `occupies_lane`); `checkout_released` has the reason `held`.
- No version is released (`Cargo.toml` 0.0.0): every contract of T7b is an amendment of an
  unreleased version 1, and `issue_base_moved` is registered from 0.1.0 with no ledger that
  needs `min_engine_version_raised`.
- `plan.md` still says that later plan observations and P1 to P13 are outside the slice; the
  maintainer moved the project row of `plan_observed` into T7b on 2026-12-27 (#528). The slice
  table is amended in the first pull request that builds it.

Preconditions before the first pull request of T7b:

1. The pull request of I26 and R87 on #515 is reviewed and merged, and #515 closes. Its open
   question (dd) is moved to T7b (question Q1 below); the reading of the `step_completed` of the
   move of R49 is confirmed (confirmation C1).
2. The answers to the questions of section 5 that the first slices need (Q1 to Q6 for the
   contracts) are given; the others can be answered while the first slices are built.

## 2. Sequence of pull requests

Each pull request closes one issue and one part of T7b in `tasks.md` (T7b-1 to T7b-14, as T10
was split), marks its roadmap task `done`, adds its fragment in `changes/`, writes its readings
into the specification at their place, and keeps the conformance test and the full search of the
explorer green. All parts touch the pure crates, so each gets a separate `simplifier` pass; all
change `crates/`, so each merges only after the maintainer confirms (AGENTS.md, Merging).

Tier legend: Substantial = one review pass on the whole branch plus the `simplifier` pass.
Contract = review, `contract-auditor`, `simplifier`, and maintainer approval.

### T7b-1. Release a held issue that has no pull request (R88)

- Scope: R88 as one step of `decide` after the events of every row that leaves an issue checked
  out, with no open dispatch and no pull request, under a cause of R88: `checkout_released`
  (`held`) and the task from `implementing` to `approved` (the transition of I31), state, holds,
  counters and checklist kept, lane freed. Applied to the rows already built that enter a hold
  (I4, I12, I27, I29, I46, I53, I54) and, from then on, to every row of T7b. The release after a
  hold of I53 (noted in the review of pull request 3d of #515). The release after the result of
  an open dispatch, not before (AC122, clause of the open `build` dispatch); no release after
  `pull_request_step_completed` or with a `closed_pull_request` (AC122).
- Requirements and criteria: R88, R30 (release beside the hold), AC122 (its release clauses).
- Files: `crates/wayloop-core/src/state/decide.rs`, `decide/release.rs` (new),
  `decide/tests/release.rs` (new), `crates/wayloop-core/src/state/explore/{step,model,conformance}.rs`,
  `specs/0002-state-machine/{spec,tasks}.md`, `changes/`.
- Contract change: no. Tier: Substantial. Size: S to M.
- Depends on: #515 closed. Needs no answer.

### T7b-2. Contract of the state for T7b

- Scope: the members of the state contract (`ledger/state`, `ledger/projection`) that T7b
  reads, written once with one audit: the `subject` of a gate ((x)); the policy revision of a
  dropped item ((dd), Q1); the parts kept of a `branch_changes_observed` for a head ((u)) and of
  a plan (#528 question 10), one generic type for both (Q5); the accepted status changes (Q2);
  the previous status of a plan item (Q3). The core folds each member in `apply` (the subject
  from `gate_opened`, the revision from the `policy_set` that drops, the parts from the
  observations, replacing the joining in `apply::branch_changes_observed`), converts it both
  ways in `state/document` and checks in the reader the rules the schema cannot state (for
  example: the revision present exactly when the item is `dropped`). No new decision in
  `decide`: the refusals of (u) and (x) stay until T7b-4 and T7b-7.
- Requirements: R79 (subject), R87 (revision), section Configuration in the state (parts),
  section Machines and state (fields written), SPEC-0003 section Storage.
- Files: `crates/wayloop-schemas/src/state/document.rs`, `crates/wayloop-schemas/src/state.rs`,
  their snapshots, `schemas/ledger/state/`, `schemas/ledger/projection/`, contract cases under
  `tests/contract/`, `crates/wayloop-core/src/state/{model,apply,document}.rs`,
  `crates/wayloop-core/src/state/document/read.rs`, `specs/0002-state-machine/{spec,plan,tasks}.md`,
  `changes/`.
- Contract change: yes (state contract). Tier: Contract. Size: M.
- Depends on: #515 closed; answers Q1, Q2, Q3, Q5.

### T7b-3. Contracts of the plan holds, of `issue_base_moved` and of `plan_part_mismatch`

- Scope: the values `issue_of_several_tasks` and `task_left_plan` of `hold_reason` (state and
  the events that carry a hold reason), with their rows of the table Holds and their lines in
  `crates/wayloop-core/tests/state_table.txt`; the kind `issue_base_moved` (`commit`, `paths`,
  header `issue`), registered from 0.1.0; the code `plan_part_mismatch` (and the code of Q6 if
  a new one is chosen) in the core, in `docs/en/reference/errors.md` and its Italian edition,
  and its row in the table of the codes and its copy. The holds are entered and removed by no
  row until T7b-13, and the event by no row until T7b-14, as the decision of #528 places them.
- Files: `crates/wayloop-schemas/src/state.rs`, `crates/wayloop-schemas/src/event/{machine,kinds}.rs`,
  `crates/wayloop-schemas/src/contract/events.rs`, snapshots under
  `crates/wayloop-schemas/snapshots/` and `schemas/events/`, `tests/process/test_event_kinds.py`,
  `crates/wayloop-core/src/state/{holds,codes,apply}.rs`, `crates/wayloop-core/tests/state_table.txt`,
  `docs/en/reference/errors.md`, `docs/it/reference/errors.md`, `specs/0002-state-machine/{spec,tasks}.md`,
  `changes/`.
- Contract change: yes (enum `hold_reason`, a new event kind, a new code). Tier: Contract.
  Size: S. May be merged into T7b-2 if the two together stay within size M; the
  `contract-auditor` reviews them in one pass either way.
- Depends on: T7b-2 (same files of `wayloop-schemas`); answer Q6.

### T7b-4. Decide a `branch_changes_observed` delivered in parts ((u))

- Scope: a part other than the last taken by I50 with no other effect (no hold removed, no
  I43, I48 or I53); the last part to arrive, in any order, selected with the paths of every
  part, so that I43, I48, I50 and I53 read the whole head; the tier of I48 on every part; the
  refusal of `changes_awaited` for parts removed.
- Criteria: the tests of the Also list of #515 (u) in T7b: delivered in order and out of order,
  paths equal in every order, the conformance with an observation in two parts and the planted
  defect that applies the paths of the first part.
- Files: `crates/wayloop-core/src/state/{decide,pull_request}.rs`, `decide/tests/branch_changes.rs`,
  `crates/wayloop-core/src/state/explore/{conformance,environment}.rs`,
  `specs/0002-state-machine/tasks.md`, `changes/`.
- Contract change: no. Tier: Substantial. Size: S.
- Depends on: T7b-2.

### T7b-5. Decide the approval of the merge gate and the answers of questions

- Scope: G2, G3 and G6 on the merge gate of an issue (the approved merge gate of (p)); R14
  (`actor_not_authorised`), R15 (the code of an unmet subject guard); I19 for the rejection
  and for a `changes_requested` review at the recorded head, also after a merge waiver (Q35,
  AC97), and I12 in its place at the limits of R27 (AC73, second clause); AC76 (an approving
  review is `no_effect`). G4 and I32 for an answer that resolves a question gate: `retry` and
  `stop` of `repeated_failure` (AC30), a free-text answer (AC33), the answer of the question of
  I46 (`no_unit_acknowledged`, the move of R49 at the last hold, AC78); the answer that resolves
  one of two questions held records no `hold_removed` for the other (invariant 8, Also of #514).
  The answers of `lane_overlap` are T7b-8. The conformance realises approvals and answers by a
  recorded approver and by another actor, which it excludes today (`conformance.rs`, comments of
  G2, G3, I19).
- Requirements and criteria: R13 to R16 (merge and question gates), R31, R49 (answer of I46);
  rows G1 to G6, I19, I32 (answers); AC14, AC30, AC33, AC73, AC76, AC78 (answer and
  `review_left` clauses), AC97 (review clause).
- Files: `crates/wayloop-core/src/state/{decide,holds,selectors}.rs`, `decide/gates.rs` (new),
  `decide/tests/gates.rs` (new), `crates/wayloop-core/src/state/explore/{gates,step,conformance}.rs`,
  `specs/0002-state-machine/{spec,tasks}.md`, `changes/`.
- Contract change: no. Tier: Substantial. Size: M.
- Depends on: T7b-1 (the release after the hold of I12 that an answer follows).

### T7b-6. Decide the unblock and the stop of an issue

- Scope: I32 for `unblock_requested` naming a reason or none (R31): `executor_failure` with
  the retries reset (AC72); `pull_request_closed` to `build` (or the step restarted), the open
  dispatch closed and kept in `cancelled_dispatches` (R75), `closed_pull_request` dropped
  (AC37, unblock clause); `stopped_by_person`; `stopped_by_policy` with the effect of the answer
  `retry`; `awaiting_valid_block`; `reconciliation_required` of every code except
  `status_change_unapproved` (T7b-7), `lane_occupied` leaving `lane_yielded` set (R89). Several
  holds (AC69), the target of each removal computed from the state at that moment,
  `issue_unblocked` last. I33 (`stop_requested`): hold `stopped_by_person`, dispatch closed and
  kept (R75), the release of T7b-1 after it (AC122, first clause). R30 with an open dispatch
  (AC70, first clause).
- Requirements and criteria: R30, R31, R36 (unblock), R75 (I33 and the unblock of R36); rows
  I32 (unblock), I33; AC37, AC69, AC70, AC72, AC122 (stop clause).
- Files: `crates/wayloop-core/src/state/{decide,holds}.rs`, `decide/unblock.rs` (new),
  `decide/tests/unblock.rs` (new), `crates/wayloop-core/src/state/explore/{step,conformance}.rs`,
  `specs/0002-state-machine/{spec,tasks}.md`, `changes/`.
- Contract change: no. Tier: Substantial. Size: M.
- Depends on: T7b-5 (I32 and its shared removal of holds).

### T7b-7. Accept a status change of an artifact carried by a branch (R79, (x))

- Scope: the removal by an approver of the hold `reconciliation_required`
  (`status_change_unapproved`), which records `approval_recorded` with the `status_change` of
  each change it names and no gate (AC120, first clause), kept as an accepted status change
  (Q2); R79 read on the approvals and waivers of the ledger in place of the status held (the
  known limit of R79 removed); the exception of a specification whose gate of kind
  `specification` is pending, read through the `subject` of the gate; an artifact that the plan
  does not hold counted as unapproved; the refusals of `changes_awaited` for (x) removed.
- Requirements and criteria: R79, I32 (that code), I53; AC109 (its remaining clauses), AC120
  (first clause).
- Files: `crates/wayloop-core/src/state/{conflicts,pull_request,holds}.rs`,
  `decide/conflicts.rs`, `decide/tests/conflicts.rs`, `crates/wayloop-core/src/state/explore/conformance.rs`,
  `specs/0002-state-machine/{spec,tasks}.md`, `changes/`.
- Contract change: no. Tier: Substantial. Size: S to M.
- Depends on: T7b-2, T7b-6.

### T7b-8. Decide the answers and the waiver of the question `lane_overlap` ((z))

- Scope: the fixed options of G4 (`option_unknown`, `wait` offered only without a pull request,
  `rebuild` only at `build` or later); `rebuild` (`attempt_failed` with the source
  `lane_overlap`, or I12 at the limits of R27), `proceed` (`accepted_overlaps`), `wait`
  (`awaited_lane` and the release of T7b-1); the waiver in I53 (R62, G7): the clauses
  `overlap_rebuilt` and `overlap_awaited` with their effects in the table, so that `decide`,
  `apply` and the explorer read one rule; the regression test of `explore/regressions.rs`
  replaced by the property; the explorer run again under the effective set of `delegated`; the
  refusal of `decide::awaiting_changes` removed.
- Requirements and criteria: R62 (`lane_overlap`), R85, I32 (answers of `lane_overlap`), I53;
  AC115 (waiver clause under `delegated`), AC119 (answers and release of `wait`).
- Files: `crates/wayloop-core/src/state/{decide,transitions,selectors,holds}.rs`,
  `decide/conflicts.rs`, `decide/tests/conflicts.rs`, `crates/wayloop-core/tests/state_table.txt`,
  `crates/wayloop-core/src/state/explore/{step,model,regressions,conformance}.rs`,
  `specs/0002-state-machine/{spec,tasks}.md`, `changes/`.
- Contract change: no (the resolution `wait` of `gate_waived` was added by pull request 3a of
  #515). Tier: Substantial. Size: M.
- Depends on: T7b-1, T7b-5.

### T7b-9. Decide the waived resolutions of the other questions under each profile

- Scope: G7 for the questions of the rows built: `recommendation_taken` for `decision`,
  `methodology_choice`, `broken_plan`, `outside_worktree` (I27; the recommendation reaches the
  next brief, no hold); `stop` for `repeated_failure` (I12) with the hold `stopped_by_policy`;
  `no_answer` for `invalid_tracker_block` with the hold `awaiting_valid_block`; I37 itself; the
  floor never waived (`security_sensitive_action`, `irreversible_action`, the question of I46);
  the mark `critical` of R63; AC13 as a property test over decided sequences in which no recorded
  approver acts. Profiles other than `supervised` tested on the core with fixtures, since R65
  refuses them at the entry. The resolution `uncovered` of I38 stays with I38 (Q10).
- Requirements and criteria: R17, R61, R62, R63, row G7 (questions), I37; AC13, AC88 (question
  clauses), AC89 (except its I38 clause), AC90.
- Files: `crates/wayloop-core/src/state/{decide,profiles,selection}.rs`, `decide/gates.rs`,
  `decide/tests/gates.rs`, `crates/wayloop-core/src/state/explore/{gates,conformance,properties}.rs`,
  `specs/0002-state-machine/{spec,tasks}.md`, `changes/`.
- Contract change: no. Tier: Substantial. Size: M.
- Depends on: T7b-5, T7b-6.

### T7b-10. Decide the merge of the closing pull request (closes #161)

- Scope: I18 (merge gate approved or waived at the recorded head: `done`, holds cleared,
  `closed_pull_request` deleted, task to `done` and the transitions of R43, one
  `artifact_status_changed` for each accepted status change with `by` its approver); I24 (a
  merge without an approved or waived gate, or at another head: `gate_bypassed`, `gate_withdrawn`
  for pending gates, dispatch closed and kept, `checkout_released` (`merged`),
  `reconciliation_required` (`merged_without_approval`)); I45; R34; the last clause of AC68 (task
  `approved` with issue `open` to `done`); the third clause of AC70. `coverage_stale` and
  `issue_base_moved` as Q8 decides (the event itself in T7b-14).
- Requirements and criteria: R34, R43 (`done`), rows I18, I24, I45; AC34 (first clause), AC36,
  AC68 (last clause), AC70 (third clause), AC120 (second clause).
- Files: `crates/wayloop-core/src/state/{decide,apply}.rs`, `decide/merge.rs`,
  `decide/tests/merge.rs` (new), `crates/wayloop-core/src/state/explore/{step,conformance}.rs`,
  `specs/0002-state-machine/{spec,tasks}.md`, `changes/`.
- Contract change: no. Tier: Substantial. Size: M.
- Depends on: T7b-5 (approved merge gate), T7b-7 (accepted status changes).

### T7b-11. Decide the end of an issue without a merge and the reconciliation of observations

- Scope: I34 (task to `superseded` or expanded: dispatch closed and kept, holds cleared,
  `gate_withdrawn` for each pending gate, `checkout_released` (`superseded`)); I35; I36; R32 as
  Q9 decides, with the reopen that I26 does not take, whose provisional refusal is removed;
  AC70 (second clause), AC34 (remaining clauses).
- Requirements and criteria: R32, R40 (dispatch of a superseded task), rows I34 to I36; AC34,
  AC70.
- Files: `crates/wayloop-core/src/state/{decide,pull_request}.rs`, `decide/reopen.rs`,
  `decide/reconcile.rs` (new), `decide/tests/reconcile.rs` (new),
  `crates/wayloop-core/src/state/explore/conformance.rs`, `specs/0002-state-machine/{spec,tasks}.md`,
  `changes/`.
- Contract change: no. Tier: Substantial. Size: S to M.
- Depends on: T7b-6.

### T7b-12. Decide a plan observation and its parts (the project row)

- Scope: the first project row of `decide` (an input that names no issue), written once for
  every project row that follows; the baseline plan as Q4 decides (`coverage_planned`); the
  assembly of the parts of a plan (another plan replaces the parts kept, a repeated part is a
  duplicate, `parts` or `previous_plan_sha256` that differ give `plan_part_mismatch`, Q6 for a
  repeated item); the replacement of the plan held (an item the plan no longer holds leaves
  it); `status_conflict` (Q3, Q11) and `issue_in_two_lanes`; a `tracker_block_invalid` that names
  no issue (Q12); the events issue by issue in ascending number; the explorer given a plan input.
- Requirements and criteria: section Configuration in the state, the table of the inputs
  (`plan_observed`), Reconciliation codes (`status_conflict`, `issue_in_two_lanes`); the
  outcomes of a part (#528 question 10) as tests first.
- Files: `crates/wayloop-core/src/state/{decide,apply,view}.rs`, `decide/plan.rs` (new),
  `decide/tests/plan.rs` (new), `crates/wayloop-core/src/state/explore/{environment,step,conformance}.rs`,
  `specs/0002-state-machine/{spec,plan,tasks}.md`, `changes/`.
- Contract change: no (the members and the code come from T7b-2 and T7b-3). Tier: Substantial.
  Size: M.
- Depends on: T7b-2, T7b-3; answers Q3, Q4, Q6, Q11, Q12.

### T7b-13. Hold and release issues on a change of the plan or of the configuration

- Scope: the hold `issue_of_several_tasks` (entered when two or more tasks of one observation
  name an issue that no task holds, removed by a later plan that names it from one task, no
  person, no target); the hold `task_left_plan` (removed by a person or by the plan in which the
  task returns; Q13 for an issue whose task never returns); the removal of
  `branch_type_outside_policy` by a plan in which the type of the branch is in the policy
  (AC64, its clause of #529); the removal of `awaiting_valid_block` and the withdrawal of the
  gate `invalid_tracker_block` by a valid plan of the item; the removals by `limits_set`
  (`turn_limit`) and `policy_set` (`branch_type_outside_policy`) as Q7 decides; every removal
  with `hold_removed`; a planted defect of each hold found by the conformance search.
- Requirements and criteria: R31, table Holds (the two new rows, `branch_type_outside_policy`,
  `awaiting_valid_block`, `turn_limit`); AC64 (clause of the removal).
- Files: `crates/wayloop-core/src/state/{decide,holds}.rs`, `decide/plan.rs`,
  `decide/tests/plan.rs`, `crates/wayloop-core/src/state/explore/{step,model,conformance}.rs`,
  `specs/0002-state-machine/{spec,tasks}.md`, `changes/`.
- Contract change: no. Tier: Substantial. Size: M.
- Depends on: T7b-12, T7b-9 (I37 and `awaiting_valid_block`); answers Q7, Q13. This part ends the
  release blocker of #529 (milestone release).

### T7b-14. Yield a lane and resume an issue whose base moved (R89, R91)

- Scope: R89 at every row that records a pull request for an issue not checked out while another
  issue occupies its lane (I15, I26, I39): `lane_yielded`, `reconciliation_required`
  (`lane_occupied`) after the events of the row (AC123); R91: `issue_base_moved` at I18, I24
  and P13 (Q8) for each released issue without a pull request whose lane the merge or push
  touched, `base_moved` set by `apply`, and the resumption at I2 (branch restarted, `attempt`
  and the counts of R27 unchanged, `verified_head` cleared, items of `development` and `review`
  reopened); AC122 (resumption clauses; the resume pack of SPEC-0003 R44 stays with #162, T7c).
  Closes T7b: the mutation floor of D3 on T7b (T12) and the full search in CI.
- Requirements and criteria: R89, R91, P13 (Q8); AC122, AC123.
- Files: `crates/wayloop-core/src/state/{decide,apply}.rs`, `decide/lanes.rs` (new),
  `decide/plan.rs` (the project row path, for P13), `decide/tests/lanes.rs` (new),
  `crates/wayloop-core/src/state/explore/{step,conformance}.rs`, `specs/0002-state-machine/{spec,plan,tasks}.md`,
  `changes/`.
- Contract change: no (the kind comes from T7b-3). Tier: Substantial. Size: M.
- Depends on: T7b-1, T7b-3, T7b-10, T7b-12.

### Dependency graph

```
#515 closed
  T7b-1 (R88) ---------------------------+------------------+
  T7b-2 (state contract) -> T7b-3 (enums, kind, code)       |
     |                         |                            |
     +-> T7b-4 (parts of a head)                            |
  T7b-1 -> T7b-5 (approvals, answers) -> T7b-6 (unblock, stop)
                 |                          |-> T7b-7 (R79 acceptance) [needs T7b-2]
                 |                          |-> T7b-11 (end without merge, R32)
                 |-> T7b-8 (lane_overlap)   [needs T7b-1]
                 |-> T7b-9 (question waivers) [needs T7b-6]
  T7b-5 + T7b-7 -> T7b-10 (merge, closes #161)
  T7b-2 + T7b-3 -> T7b-12 (plan row) -> T7b-13 (plan holds) [needs T7b-9]
  T7b-1 + T7b-3 + T7b-10 + T7b-12 -> T7b-14 (R89, R91, P13)
```

Recommended order of merge: T7b-1, T7b-2, T7b-3, T7b-4, T7b-5, T7b-6, T7b-7, T7b-8, T7b-9,
T7b-10, T7b-11, T7b-12, T7b-13, T7b-14. T7b-1 can start at once, while the maintainer answers
the questions of the contracts.

## 3. Lanes

Every part changes `crates/wayloop-core/src/state/decide.rs` (the list `BUILT` and the dispatch
of the rows), `explore/conformance.rs`, and `specs/0002-state-machine/tasks.md`; the contract
parts also change `state/model.rs` and `state/apply.rs`, because the core converts the state
without `..` and matches every hold reason and event kind exhaustively. No two parts of T7b have
disjoint paths, so `scripts/sprint.py` would refuse them in two lanes, and they should not be
forced apart: two branches that change one table of transitions and one conformance search
break each other's contract cases (AGENTS.md, Merging, after every rebase).

Proposal:

| Lane | Issues | Paths | Note |
| --- | --- | --- | --- |
| `core-gates` | T7b-1 to T7b-14, in the order of section 2 | `crates/`, `schemas/`, `tests/contract/`, `tests/process/`, `specs/0002-state-machine/spec.md`, `specs/0002-state-machine/plan.md`, `specs/0002-state-machine/tasks.md`, `docs/en/reference/errors.md`, `docs/it/reference/errors.md` | One branch at a time, stacked only when the next part is ready before the previous merges |
| `dry-run` (optional) | T11 (#58): trace schema, runner, fake executor and tracker | `crates/wayloop-runtime/tests/`, `specs/0002-state-machine/examples/` | Disjoint from `core-gates` only if `crates/` in that lane is narrowed to `crates/wayloop-core/`, `crates/wayloop-schemas/`; T11 depends only on T10b-3 (done), and its scenarios that reach `done` wait for T7b-10 |
| third lane | none from T7b | outside `crates/` and `specs/0002-state-machine/` | Free for an issue of M1 outside the core, chosen when the sprint is planned |

The three agents of the rotation inside `core-gates` work on different parts at once, which is
the useful parallelism here: the implementer on part n; the reviewer (and the
`contract-auditor` for T7b-2 and T7b-3) on part n-1; the test-engineer writing the failing tests
of part n+1 from its acceptance criteria in its new test module (`decide/tests/<part>.rs`), which
the orchestrator wires into `decide/tests.rs` when part n+1 starts.

## 4. Roadmap proposal

One pull request closes exactly one issue, so T7b becomes fourteen issues (thirteen if T7b-2
and T7b-3 are merged). Proposed titles, milestone M1, epic State machine (#21), spec 0002,
label `area:core`, except T7b-10, which keeps the existing #161 under the epic Ledger (#22):

| Part | Issue | Title |
| --- | --- | --- |
| T7b-1 | new | Release a held issue that has no pull request |
| T7b-2 | new | Add the members of the state contract that the holds and the merge read |
| T7b-3 | new | Add the plan hold reasons, the event issue_base_moved and the code plan_part_mismatch |
| T7b-4 | new | Decide a branch_changes_observed delivered in parts |
| T7b-5 | new | Decide the approval of the merge gate and the answers of questions |
| T7b-6 | new | Decide the unblock and the stop of an issue |
| T7b-7 | new | Accept a status change of an artifact carried by a branch |
| T7b-8 | new | Decide the answers and the waiver of the question lane_overlap |
| T7b-9 | new | Decide the waived resolutions of questions under each profile |
| T7b-10 | #161 | Pull request events recorded in the ledger (the merge of the closing pull request) |
| T7b-11 | new | Decide the end of an issue without a merge and the reconciliation of observations |
| T7b-12 | new | Decide a plan observation and its parts |
| T7b-13 | new | Hold and release issues on a change of the plan |
| T7b-14 | new | Yield a lane and resume an issue whose base moved |

Also in the roadmap change: the entry of T7b in `tasks.md` gets its parts T7b-1 to T7b-14 with
their issues, as T10 has; the slice table of `plan.md` is amended for the later plan
observations (#528) and for P13 (Q8); and the issues that the answers create (an issue for R50
and R51 under Q8, an issue for R45 and the configuration gate under Q7 if none exists).
Optionally, the title of #161 is changed with `scripts/roadmap.py edit` to name the merge, since
the other pull request events are closed by #515.

## 5. Questions for the maintainer

Criterion of each recommendation: the most stable and maintainable rule for one person; the
loop never stops, only an issue may stop.

**Q1. The revision of a dropped item ((dd) of #515).** R87, AC121 and the field `checklist`
show a dropped item with the policy revision that removed its check; no member holds it.
(1) A member `dropped_by` of an item, present exactly when it is `dropped`, in T7b-2 with the
other members of the state. (2) The same in a pull request of its own on #515 before T7a closes.
(3) No member: the revision is read from the ledger, and R87, AC121 and the field are amended.
Consequences: (1) one audit for every member; #515 closes now. (2) a second audit, #515 waits.
(3) the projection no longer shows why an item is dropped. Recommendation: (1).

**Q2. Where the state keeps an accepted status change (R79, I32, I18).** The removal of the hold
of R79 records `approval_recorded` with a `status_change`, and I18 records the change at the
merge "with `by` the approver of its acceptance"; the state has no member for it, and the known
limit of R79 rests on it. (1) A member of the issue, `accepted_status_changes`
(`{artifact, from, to, by}`), set by that event, read by R79 for that issue and by I18, dropped
when a later head no longer carries the change and at `done` or `superseded`. (2) A member of the
project keyed by artifact and status, read by R79 for every issue, as its text "of the ledger"
says. (3) No member: I32 records `artifact_status_changed` at once. Consequences: (1) an
acceptance covers only the pull request a person looked at; R79 is amended to "for that issue".
(2) an acceptance on one issue lets another issue carry the same change unasked, an effect of one
subject on another. (3) the status changes before the files are merged, against critic finding
14. Recommendation: (1).

**Q3. The previous status of a plan item (`status_conflict`).** `decide` records
`status_conflict` only when the observed status is neither the current nor the previous status
that the ledger recorded; the state keeps only the current one. (1) A member `previous_status` of
a plan item in the state (T7b-2), set by `artifact_status_changed`. (2) Compare with the current
status only. (3) Leave `status_conflict` out of T7b, with an issue. Consequences: (1) exact rule,
one more member. (2) a reconciliation after every engine transition, since the tracker adapter
writes a status after the engine records it. (3) a tracker that shows a wrong status goes unseen.
Recommendation: (1).

**Q4. The baseline plan.** No task decides the first `plan_observed` (taken as it is,
`coverage_planned` for each approved specification), and `decide` refuses it today. (1) The
project row of T7b-12 decides the baseline and the later plans. (2) The scenarios of T11 write the
baseline as a fixture. (3) A task of its own. Consequences: (1) one row for one input; the dry run
decides its own first plan. (2) M1 would never decide its first plan. (3) one more issue for a few
lines. Recommendation: (1).

**Q5. The form of the parts kept.** The answer to (u) fixed `{head_sha, parts, received, paths}`
for a head; the parts of a plan are kept too. (1) One generic type of the parts for both, keyed by
the head or the `plan_sha256`, with the numbers received and the content joined so far (the paths,
or the items by identifier and the sprint). (2) For a plan, each part kept whole by its number,
joined at the last. Consequences: (1) one pattern, one type (AGENTS.md, one source), a state of
the size of the plan. (2) two forms of one rule. Recommendation: (1).

**Q6. An item identifier repeated in two parts of one plan.** The outcomes decided for a part do
not cover it. (1) `input_ignored` with a new code `plan_item_duplicate`, naming the identifier and
the part that holds it. (2) `input_ignored` with `plan_part_mismatch`, its meaning widened to
"a part that does not fit the parts kept". (3) The later part replaces the item. Consequences:
(1) one code, one meaning, the plan completes once the adapter sends it right. (2) one code fewer,
two meanings. (3) a silent choice between two items. Recommendation: (1).

**Q7. The removals by `limits_set` and `policy_set`.** No row of the slice records a `limits_set`
or a `policy_set` after `genesis`: R45 and the configuration gate are outside it, and raising a
limit or adding a branch type loosens, so both go through that gate. (1) One function of the core
for the holds that a recorded configuration removes, tested with fixtures and called by the rows
of R45 when they are built; in M1 a `turn_limit` hold has no exit for that issue, written as a
known limit. (2) Build R45 and the configuration gate in T7b. (3) Leave both removals to the task
of R45. Consequences: (1) the rule exists once and is tested; only the issue that hit the limit
waits, the loop goes on. (2) far beyond size M, project gates outside the slice. (3) the same
runtime effect as (1), with the rule written later. Recommendation: (1), and an issue for R45 if
none exists.

**Q8. P13 and the stale coverage of R51.** `plan.md` keeps P1 to P13 and R51 outside the slice;
T7b names `issue_base_moved` at P13, and I18, I24 and P13 record `coverage_stale`. (1) Build P13
for `issue_base_moved`, `merged_after_end` and `no_effect`, with no `coverage_stale` until R50 and
R51 are built, written as a known limit with an issue. (2) Build R51 as well (it needs the coverage
state of SPEC-0003 R16). (3) No P13: `base_moved` only from the merges of planned issues.
Consequences: (1) a push to the default branch or the merge of a dependency update restarts a
released issue, as R91 requires; coverage stays as now. (2) beyond size M. (3) a released issue
resumes on a stale base without notice. Recommendation: (1).

**Q9. Which observations R32 holds.** R32 holds an issue for an observation "not consistent with
its state" when no row takes it; the Input classes record one that changes nothing as `no_effect`.
The line between the two is not drawn. (1) One row of R32 whose selector lists the inconsistent
observations (a reopen that I26 does not take, a pull request event of a number that is neither
the recorded nor the closed pull request of the branch of the issue, `issue_reopened` of a
non-terminal issue), every other one `no_effect`. (2) Every observation of the issue that no row
takes holds it. (3) Record `reconciliation_required` with no hold. Consequences: (1) one list,
read by `decide` and the explorer. (2) a person clears holds for harmless events, for example an
approval with no pending gate. (3) a real inconsistency does not stop the issue. Recommendation:
(1), the list fixed in the specification by T7b-11.

**Q10. The waiver `uncovered` of I38.** I38 waits for SPEC-0008 (Q73, T6b), so no row raises the
question its waiver resolves. (1) Leave it with I38; T7b-9 waives the questions of I12, I27, I37
and I53. (2) Build the resolution now with a fixture of the question. Consequences: (1) no code
without a row that reaches it; the clause of AC89 on I38 moves to T6b. (2) code that no input
reaches. Recommendation: (1).

**Q11. A `status_conflict` of an item that is not a task.** A specification or an epic has no
issue to hold. (1) `reconciliation_required` naming the artifact as `subject`, with no issue and
no hold. (2) Hold every issue whose task cites the artifact. Consequences: (1) the person sees it
and nothing stops. (2) many issues stop for one wrong label. Recommendation: (1).

**Q12. A `tracker_block_invalid` that names no issue.** Only I37 (with an issue) has a row; AC89
waives the block of the project with `critical` true and no hold. (1) A project row in T7b-12:
a question gate of the project under `supervised`, the waiver of AC89 under a wider profile, no
hold. (2) Recorded as `no_effect` until the project gates are built. Consequences: (1) a broken
block of the project reaches a person and stops nothing. (2) it is silently dropped.
Recommendation: (1).

**Q13. An issue whose task left the plan, after a person removes `task_left_plan`.** The hold has
no target, and the issue has no task. (1) The issue keeps its state, is never ready and is not
claimed; its pull request, if any, may still merge (I18 then records no task transition); R88
releases it with no task transition. (2) The removal by a person closes the cycle as
`superseded`. Consequences: (1) no work is lost, as #528 decided, and the issue waits for its task
to return. (2) contradicts "no cycle is closed". Recommendation: (1).

**Q14. R39 and R42 in T7b.** Both are about what `next_steps` proposes and reports, which is T8.
(1) Move them to T8, where they are already listed, and keep in T7b only that every hold has its
reason. (2) Build a predicate of R39 in T7b for T8 to read. Consequences: (1) no code without a
reader. (2) a predicate unused until T8. Recommendation: (1).

Confirmations (readings already written, to confirm):

- C1. The `step_completed` of the move of R49 has the outcome `completed`, no step in `skipped`,
  no output and no head (#515, written at R49 on 2026-12-28). T7b-5 and T7b-6 record it.
- C2. `issue_base_moved` is registered from 0.1.0, and no ledger needs `min_engine_version_raised`
  for it, since no version is released.
- C3. R88 and R89 are explored on the model of one issue, with the occupant of the lane as a fact
  of the world; the freeing of the lane and the claim of the next issue are covered by hand cases
  (AC122, AC123) and later by T16c (#516), which is not a dependency of T7b.
