# SPEC-0002 and SPEC-0003: Plan of the smallest vertical slice of the issue cycle

| | |
| --- | --- |
| Status | Draft |
| Specifications | SPEC-0002 and SPEC-0003, Draft, reopened on 2026-11-25; this plan starts when the maintainer approves the amended versions |
| Issues | #48 (transition table and guards), #49 (next step and ready work), #50 (append-only writer), #51 (projection and replay, in part), #58 (dry run on local fixtures), #161 (pull request events), #162 (checkout and lease, in part), #347 (artifact transitions as data) |
| Prerequisites | #228 (done); SPEC-0001 T1 to T12 (done): canonical JSON, SHA-256, envelope, schema interpreter, contract generator; the answers to SPEC-0002 Q39 to Q54 (#376), given by the maintainer on 2026-11-29, before T2d (#393) |

This plan builds the smallest vertical slice of the issue cycle, decided by the maintainer on
2026-11-25 from section 4 of the counter-review of SPEC-0002 and SPEC-0003: its requirements in
and out, and its order of steps 0 to 9, ending with #58. One plan covers both specifications,
because the slice is one path through both: `specs/0003-ledger/spec.md` points here. The
decisions D1 to D3 were adopted by the maintainer on 2026-11-25.

The first work of the implementation on the state machine builds the transition table as data
together with an automatic explorer of input sequences, before `apply` and the rest of `decide`:
tasks T14 to T16, step 1a of `tasks.md`, under plan rule 10. `apply` (T5) and every task of
`decide` (T6a to T7c) build on the explored table (decided by the maintainer on 2026-11-25:
reading-based reviews converge slowly; the explorer finds row interactions). Five reading-based
checks of SPEC-0002 each found one or two new interactions between rows; an explorer finds them
by enumeration, on the table, before code depends on a row.

## What the slice proves

One issue of tier `substantial`:

- claim, then reanalysis, counter-review and checklist;
- build, a failed verify, build again, a passing verify;
- review with one verifier on the `proof` lens;
- pull request, checks, merge gate, approval, merge, `done`.

It also covers a lease expiry and a resumed claim; a stale dispatch, a stale revision and a
duplicate observation; the tier `small` merged under the policy waiver, written as the profile
`supervised` with one override (ADR 0032); and the replay of the produced ledger to a
byte-identical state. That covers the four scenarios of
`specs/0002-state-machine/examples/`, rewritten to the trace format of SPEC-0002 R58.

## Scope of the slice

### SPEC-0002

| In the slice | Notes |
| --- | --- |
| R1 to R7 | R5 without `now`; R6 for commands only; R7 with the configuration recorded by `wayloop init` only, given by fixtures |
| R9, R10, R11 | Tiers `substantial` and `small` only |
| R13 to R16 | For the merge gate and question gates only |
| R17 to R27 | |
| R28 | The hold only; its removal by `limits_set` is given by a fixture |
| R29 | Provider tokens for the sprint and milestone scopes, and `budget_exhausted` |
| R30 to R39 | |
| R41, R42 | R42 with the stop reasons of the slice, `ledger_broken`, `ledger_unsupported` and `awaiting_checks` included |
| R43 | The claim cascade and `done` |
| R44, R49 (tier `substantial`), R52, R53 | |
| R54 to R59 | The patterns of section Plan rules |
| Sessions S1 to S6 | Checkout, lease and hand-over of #162 |
| The baseline `plan_observed` | Readiness, lanes and `coverage_planned`; later plan observations (items 16 to 19) are out |
| R60 to R66 (ADR 0032, #372) | Built with profiles from the start (ADR 0032, What follows): the effective set of R60, the floor of R61, the waived resolutions of R62 for the questions of the slice, the mark of R63, R64 in `next_steps`, the refusals of R52, the constant of R65 listing only `supervised`, R66 for the merge gate with the default paths of `genesis`. The tables and the explorer cover every effective set the model reaches; the engine of the slice accepts only `supervised`, with or without the waiver of `merge` of the tier `small`, until the pull request of rollback (#370) widens the constant (R65). The notification of R63 is an adapter (SPEC-0007 R10), outside the slice. R67 (brief and roadmap change) is outside the slice with the project gates |
| R68 to R75, R78 to R81, R83 to R91 (#376) | Checklists with their four kinds, identifiers assigned by the engine and `checklist_item_invalid`, the confirmations by the engine and by the verifiers of `review` only (Q41), the refutation of I52 with its scope, the hold of I54, the skip of `review` of R72, the entry checklist of R73 (without `complexity`, Q45), the issue budget, the stop that closes a dispatch with the action `cancel` and its lifetime, `verify_checks` and `checks_incomplete`, the drop of the items of a removed check (R87), the merge gate in the floor without required checks, the comparison of status changes of R79 (I53) and its exit, the rulings of R80, the independence of `counter_review` and the stop `independent_agent_unavailable` (R86), the threshold and the limit of questions with `redo_turns`, the context of a dispatch as its identity, the overlap of lanes with the question `lane_overlap` (I53), and the release of an issue without a pull request for a cause of R88, which frees its lane (R88; #376, decided by the maintainer on 2026-11-29: the loop runs to its end), the lane yielded by a pull request recorded after a release (R89), the late hand-over after a release with its closing turn (R90, S5), the resumption of R91 with `issue_base_moved` and the branch restarted with no attempt counted, the deadline of the wait for checks (R38, `pull_request_checks_requested`, `pull_request_checks_overdue`, with `limits.checks_wait_minutes` of default 60 and minimum 1), and the check of the pool of identities against the tiers before a claim, a pure function of `next_steps` (R86). The end of a run with its report is SPEC-0006 (#395), outside the slice. R76, R77 and R82 (stop of a brief, pause of the loop, counter-review of a waived subject) are outside the slice with the project transitions; R77 enters with R46, since both stop the whole loop. The mirror on the tracker is SPEC-0005, outside the slice |

Out of the slice, built later in M1 or M2: R8 (panel of tier `contract`); R12, and R13 to R16 for
gates other than merge and question; R40 (superseded task); R45 to R48 (configuration gate,
runs, phase, council and plan); R50 and R51 (stale coverage); later plan observations; the
project transitions P1 to P13. Since R46 is out, the slice records no `run_started` and
`next_steps` does not yet report `run_not_started`; the scenarios gain a `run_started` when R46
is built.

### SPEC-0003

| In the slice | Notes |
| --- | --- |
| R1 to R4 | |
| R9 to R12 | Pull request events of #161; checkout, lease and hand-over of #162 |
| R14, R15 | `coverage_planned` from the baseline plan or fixtures |
| R17 to R25 | R22 with the kinds of the slice only (counter-review item 78) |
| R27 to R30 | |
| R40 | An interface whose check finds nothing; AC38 waits for SPEC-0020 |
| R43 | Without the session summary |
| R45 to R48 | R47 without the quarantine |
| R52, R56 to R63 | |
| R54 | The fold version constant and its golden test (AC67) only |

In the slice from #376: R5 (the rulings that SPEC-0002 R80 records), R64 and R65 (the checklist
kinds), through T2d and the tasks of `decide`. Out of the slice: R42 (revocation of a ruling); R6, R35 to R39, R41, R44 and R55 (summaries, resume pack
and publication, #52); R7, R31, R32 and the rest of R54 (snapshots: they can follow #58 within
M1, because the gate of M1 needs only a full replay); R8 and R53 (migration); R13 (resume pack);
R16, R26, R33, R34, R49, R50 and R51.

### Event kinds registered by 0.1.0

The slice registers only these kinds (SPEC-0003 R22, counter-review item 78): `ledger_created`,
`min_engine_version_raised` (so that 0.1.0 reads the minimum before a kind it does not know:
second counter-review B9, decided by the maintainer on 2026-11-25), `session_started`, `session_ended`, `checkout_acquired`, `lease_renewed`, `checkout_released`,
`handover_recorded`, the seven pull request kinds, `executor_call_recorded`, `result_rejected`,
`torn_tail_discarded`, `limits_set`, `policy_set`, `plan_observed`, `branch_changes_observed`,
`gate_opened`, `gate_resolved`, `gate_withdrawn`, `gate_waived`, `gate_bypassed`,
`approval_recorded`, `question_answered`, `input_ignored`, `step_started`, `step_completed`,
`step_retried`, `step_failed`, `attempt_failed`, `issue_blocked`, `issue_unblocked`,
`issue_done`, `artifact_status_changed`, `budget_exhausted`, `budget_restored`,
`reconciliation_required`, `coverage_planned` and `coverage_verdict`: 44 kinds. Task T2d (#393) adds
`ruling_recorded` and the four checklist kinds of #376 (`checklist_items_defined`,
`checklist_item_checked`, `checklist_item_confirmed`, `checklist_item_refuted`) before 0.1.0 is
released, and task T5 (#48) adds `hold_removed`, the record of every removal of a hold (SPEC-0002
R31; decided by the maintainer on 2026-12-19), so that the contracts hold 50 kinds after T5 and
no ledger needs `min_engine_version_raised` for them (SPEC-0003 R65; #376, decided by the
maintainer on 2026-11-29). T2d does not add `issue_base_moved` and `pull_request_checks_requested`: each enters
the contracts with the engine version that builds its requirement, `issue_base_moved` with
SPEC-0002 R91 in task T7b and `pull_request_checks_requested` with the deadline of R38 in task
T8, preceded in a ledger by `min_engine_version_raised` when the ledger was created by an engine
that did not register it, as SPEC-0003 R65 says (#393, decided by the maintainer on 2026-11-30).
`subject_stopped`, `loop_paused`, `loop_resumed` and `counter_review_recorded` are outside the
slice. Every other kind of the catalogue raises the minimum engine version when it is first
written (SPEC-0003 R53).

### Questions that block the slice

The maintainer answered on 2026-11-25 every question that blocked the slice: SPEC-0002 Q14,
Q15, Q16, Q17, Q19 and Q20, SPEC-0003 Q15 and Q16, and D1 to D3 below, each with the
recommendation of the specification, and Q21 with its option (a) (decided by the maintainer on
2026-11-25). SPEC-0002 Q18 stays open, outside the slice. The amendment of ADR 0032 (#372)
opened SPEC-0002 Q24 to Q33, all answered by the maintainer on 2026-11-28 with the findings of
its counter-review. SPEC-0002 Q34 (the rule waivers before SPEC-0021) was answered the same day: SPEC-0021 R7 is a
precondition of the widening of the constant of R65, outside the slice.

The amendment of #376 (2026-11-29) opened SPEC-0002 Q39 to Q54. The critic reviewed it the same
day, and the maintainer answered every question on 2026-11-29 (SPEC-0002 section Open
questions); the findings of the critic are applied in the specification. No question blocks a
task of the slice.

| Question | Blocks |
| --- | --- |
| Q39 to Q42, Q44, Q47 | Nothing: answered on 2026-11-29; they shape T2d and T14 to T16 |
| Q43, Q45, Q46, Q48 to Q52, Q54 | Nothing: answered on 2026-11-29; they shape T2d and the tasks of `decide` |
| Q53 | Nothing: answered on 2026-11-29; outside the slice (project transitions) |

## Design

### Boundary

| Step | Where | Why |
| --- | --- | --- |
| Contract types: event header, payloads, value types, `found`, `Source` `{ledger, line}` | `wayloop-schemas` | ADR 0030 G1: one source for every contract |
| Canonical bytes, hashing, line and chain verification, finishing events | `wayloop-core::ledger` | Decision logic, pure (SPEC-0003 section One writer) |
| Allowed status transitions of SPEC-0001 | `wayloop-core::artifacts::transitions` (#347) | Used by the guards of SPEC-0002 and by SPEC-0001 R13 |
| State, `apply`, invariants, transition table, guards, `decide`, `genesis`, `due_events`, `next_steps` | `wayloop-core::state` | All decision logic in the core (constitution IV) |
| Views of an issue and of an input, on which every selector and guard is evaluated | `wayloop-core::state::view` | One predicate per guard, used by the explorer and by `decide` alike (plan rule 10) |
| Model step, model of the environment, explorer and its properties | `wayloop-core::state::explore`, compiled for tests only | A test oracle of the table: it decides nothing at run time, and the conformance tests keep `decide` and `apply` equal to it |
| Clock, lock, files, flush, storage interface, loader, writer loop | `wayloop-runtime::ledger` | I/O only; decides nothing (ADR 0006) |
| Scenario runner, fake executor and fake tracker | `wayloop-runtime` tests | A test harness of #58 |

### Reuse

- `wayloop_core::canonical` and `wayloop_core::sha256` (SPEC-0001 T2) compute every hash; the
  type `InputHash` of `wayloop-schemas` becomes the general SHA-256 type, and `Revision`,
  `DispatchRef` and `GateRef` wrap it.
- `IssueStep` of `wayloop-schemas` (#228) is the source of the steps; `issue_state` is built from
  `IssueStep::ALL` by one helper in `state.rs` of `wayloop-schemas` (counter-review item 66).
- The error report, `Code`, `Reason` and `Source` of `wayloop-schemas` carry every refusal; the
  member `found` is added once (counter-review item 65).
- The schema interpreter of the core validates every input and every event read back, so that
  every error is reported in one pass (ADR 0030 G1).
- The producer of branch names of SPEC-0001 R11 (`naming::branch_name`, SPEC-0001 T17, #267)
  derives the branch of a checkout from the `branch_type` of the task, `feat` while the task has
  none (SPEC-0002 Q16, decided by the maintainer on 2026-11-25; the name of the member, second
  counter-review B10). #267 is open, so T6a depends on it.
- `contract_enum!` and the registry `contract::CONTRACTS` declare every new enum and contract.

### Module layout

```text
crates/wayloop-schemas/src/
  time.rs                 Timestamp
  hash.rs                 Sha256 (from InputHash), Revision, DispatchRef, GateRef
  tokens.rs               ProviderTokens, SizeTokens
  event/mod.rs            Event<P>, Actor, the cause of R3
  event/kinds.rs          one payload type per kind of the slice
  state.rs                contract enums: issue_state, hold_reason, stop_reason, reconciliation_code, phase, ...
  error.rs                Error gains `found`; Source gains {ledger, line}
crates/wayloop-core/src/
  ledger/encode.rs        canonical line, hash, finishing of events (R1 of SPEC-0002, R58)
  ledger/verify.rs        line, chain and genesis checks, Integrity
  artifacts/transitions.rs  SPEC-0001 transitions as data (#347)
  state/model.rs          State, Issue, Stage (illegal states unrepresentable)
  state/apply.rs          apply
  state/invariants.rs     State::check_invariants
  state/transitions.rs    TRANSITIONS: &[Transition], TransitionId, Target and its effects
  state/view.rs           IssueView, InputView: what selectors and guards read
  state/codes.rs          the codes of the guards, as constants of Code
  state/guards.rs         one named predicate per guard, each with its Code
  state/selectors.rs      one named predicate per selector, without a code
  state/selection.rs      the selection of the row of an input, its precedence and the two levels
                          of R6, which decide and the explorer call (T15)
  state/conditions.rs     the eight conditions of section Named conditions, one predicate each
  state/explore/          #[cfg(test)]: model, model step, environment, explorer,
                          properties E1 to E5, regressions, conformance (plan rule 10)
  state/decide.rs         decide
  state/due.rs            due_events
  state/next.rs           next_steps
crates/wayloop-runtime/src/ledger/
  storage.rs              trait Storage and the file system implementation
  lock.rs                 flock, LockFileEx
  writer.rs               the writer loop under the lock
  loader.rs               load, verify, fold, Integrity
  projection.rs           state.yaml
```

### Signatures

```rust
// wayloop-core::state
pub fn decide(state: &State, input: &Input, at: &Timestamp) -> Decision<Event>;
// Decision { events, refusal: Option<Box<ErrorReport>> }: one entry point; a refused input records
// only the events a rule records for it anyway, the executor_call_recorded of a stale result (R21);
// the writer appends them and reports the refusal (#48, decided by the maintainer on 2026-12-21)
pub fn apply(state: State, event: &Event) -> State;
pub fn due_events(state: &State, now: Timestamp) -> Vec<Event>;
pub fn next_steps(state: &State, integrity: Integrity, free_workers: u32, verifiers: &[Verifier])
    -> NextSteps; // verifiers: the identities the runtime can dispatch (SPEC-0002 R86)
pub fn genesis(configuration: &Configuration, ledger_id: LedgerId, at: &Timestamp,
    enabled: &[AutonomyProfile]) -> Result<Genesis, Box<ErrorReport>>;
// Genesis { events: ledger_created, limits_set, policy_set (S2), defaults_applied }; `enabled` is
// ENABLED_AUTONOMY_PROFILES at the entry point (R65); the error boxed, as every report of the core
// (#48, decided by the orchestrator on 2026-12-19, approved by the maintainer on 2026-12-20)

pub enum Integrity { Valid, Broken, Regressed, Unsupported } // Unsupported: #441, decided by the maintainer on 2026-12-06, review of #442

pub struct Transition {
    pub id: TransitionId,          // I0 to I55, S1 to S6, G1 to G7, P1 to P17
    pub from: &'static [From],     // source states, as in the From column
    pub input: InputKind,
    pub selectors: &'static [SelectorId], // choose the row; no code (R55)
    pub guards: &'static [GuardId],
    pub to: Target,                // issue state, checkout, dispatch, holds and fields the row sets
    pub records: &'static [Record], // event kinds in order, and the chained rows (I39, the row of the checks)
}

// Selectors and guards read views, never the state itself, so that the explorer (T16) and
// `decide` (T6a to T7c) evaluate the same predicate. `decide` projects the state and the input
// once; a fact that compares concrete values (an approver, a current dispatch, an independent
// verifier) is computed by the projection and read by the predicate.
pub struct Guard { pub id: GuardId, pub code: Code, pub check: fn(&IssueView, &InputView) -> bool }
pub struct Selector { pub id: SelectorId, pub check: fn(&IssueView, &InputView) -> bool }

// wayloop-runtime::ledger
pub trait Storage {
    fn read(&self, path: &LedgerPath) -> io::Result<Vec<u8>>;
    fn append(&mut self, path: &LedgerPath, bytes: &[u8]) -> io::Result<()>;
    fn flush(&mut self, path: &LedgerPath) -> io::Result<()>;
    fn truncate(&mut self, path: &LedgerPath, len: u64) -> io::Result<()>;
    fn rename(&mut self, from: &LedgerPath, to: &LedgerPath) -> io::Result<()>;
    fn lock(&mut self, timeout_seconds: u32) -> io::Result<LockGuard>;
}
```

The shapes above are the intent; names may change in review, the rules of section Plan rules may
not.

### Order inside `decide`

0. The projection of the state and the input to `IssueView` and `InputView` (plan rule 10),
   computed once.
1. The class of the input (R4); for an observation, I0 (R33).
2. The source `issue_state` of the row and `step_mismatch` (R6, level 1): the first failure
   stops. A condition on the checkout is not checked here (second counter-review B2).
3. The selectors of the rows of that source state and input pick exactly one row (R55).
4. The guards of the row, in the order of the Guard column, collected in one pass (R6, level 2).
   For an observation, a failed guard records `input_ignored` with the code of that guard and
   nothing else (section Input classes; final check 5), built in T7a.
5. The effects: the events of the column Recorded, in order; each event is built, its size is
   checked against the line limit before it is hashed (SPEC-0003 R59, item 74), then it is
   finished from the last `(seq, hash)` and applied before the next is computed (R1, item 1;
   the order of the size check decided by the maintainer on 2026-11-25, second counter-review
   S12).

The writer, in the runtime, calls in this order under the lock: catch up (SPEC-0003 R18),
repair a torn tail (R20), `due_events` and append (R59 of SPEC-0002), the retry check (R52),
the revision check (R41), `decide`, append, flush, projection, release.

## Plan rules

The code patterns of section 4 of the counter-review, decided by the maintainer on 2026-11-25.
Patterns 1, 3, 4, 6, 7 and 9 are also requirements (SPEC-0002 R54 to R58, SPEC-0003 R62); each
task applies them, and the review checks them.

1. **Transitions as data.** One constant table `TRANSITIONS` in `state/transitions.rs`, one row
   per transition with its `TransitionId`. `decide` looks the row up, evaluates its guards and
   applies its effects; it never encodes a transition in a `match` of its own. A test reads the
   tables of `spec.md` and keeps the code table equal to them (AC54, R54).
2. **Exhaustive matches.** The modules `state` and `ledger` of the core deny
   `clippy::wildcard_enum_match_arm`: a new state, input or event kind fails to compile until
   every match names it.
3. **Illegal states unrepresentable.** The data of an issue hangs on its stage: no checkout at
   `merge`, `done` or `superseded`; a dispatch only from `claim` to `pull_request`; holds as a
   `BTreeMap` keyed by `(reason, gate)`. `State::check_invariants` checks the invariants of
   SPEC-0002 section Invariants and runs after every `apply` in tests (R56, AC56).
4. **Guards as named predicates.** Each guard is a `Guard` with its `GuardId` and one `Code`
   constant; each selector is a `Selector` without a code; both read the views of plan rule 10,
   so that one predicate serves the explorer and `decide`; a test checks the map from guards to
   the table Errors both ways (R55, AC55), and AC1 checks that the selectors of one source state
   and input are exclusive and complete (second counter-review B6).
5. **Distinct types.** `Timestamp`, `Revision`, `DispatchRef`, `GateRef`, `SessionId`,
   `ProviderTokens` and `SizeTokens` are newtypes of `wayloop-schemas`; no function takes a bare
   string or integer for one of them (SPEC-0003 section Contracts of the ledger).
6. **Property tests for the invariants**, over sequences of inputs decided and applied from the
   initial state (never over random states): replay equals the state of the writer (AC47, AC1 of
   SPEC-0003); `apply` never panics (AC57); the output does not depend on the order of maps
   (AC3); one issue per lane and no more checkouts than workers (AC20); no new dispatch while an
   issue is held (AC56, invariant of R30); no gate resolved without an approver (AC13);
   observations are idempotent (AC35); attempts are bounded (invariant 7).
7. **A storage interface** in the runtime for fault injection: every file operation of the writer
   goes through `Storage` (SPEC-0003 R62, AC63); the tests inject failures at each operation and
   at each byte of an append (AC22, AC48, AC64, AC65).
8. **A mutation-score floor** for `state/transitions.rs` and `state/guards.rs`, checked by
   `just mutants` before a release, not before the pull request of a task: no surviving mutant,
   except the equivalent mutants listed in the configuration of `cargo-mutants` of the
   repository, each with a comment that says why it is equivalent (D3; mutation testing runs at
   release time only, (#471, decided by the maintainer on 2026-12-19)).
9. **A trace schema and a runner** for `examples/` (R58, AC43), built in T11; the schema is a test
   fixture, `specs/0002-state-machine/examples/trace.schema.json`.
10. **The table is explored before code builds on it** (decided by the maintainer on 2026-11-25:
    reading-based reviews converge slowly; the explorer finds row interactions). Tasks T14 to
    T16 come before `apply` (T5) and every task of `decide`:
    - **Table.** The rows of the slice, I0 to I55 (I52 to I54 added by #376, I55 by #358), S1 to S6 and G1 to G7, are one constant table
      (rule 1), kept equal to `spec.md` by the test of AC54, with the map of guards and codes of
      AC55 (T14). The table also holds the eight conditions of section Named conditions of the
      specification (`new_head`, `stale_head`, `at_verified_head`, `moved_after_verify`,
      `verified_head_unpublished`, `required_checks_green`, `required_check_failed`,
      `awaiting_required_checks`), each
      defined once and cited by the rows of its column Cited by, so that each condition is one
      predicate in code. A retired row keeps its number, never reused (section Issue transitions);
      I16 and I17 cover a policy with no required check, and a row chained by I15, I22, I26 or I44 records its events
      except its own observed event (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability). P1 to P13 are outside the slice; the test names them as
      absent until R45 to R48 are built.
    - **Model.** The model of one issue is its `IssueView` (state, checkout, dispatch, holds,
      gates, pull request, `heads`, `verified_head`, `head_pending`, `checks`, `pending_checks`,
      `closed_pull_request`, the flags of section Machines and state, and each counter as below
      its limit or at it). `apply` appends every head that a row records to `heads`, a repeated head
      included, and nothing for a sync at the recorded head (`head_unchanged`) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability), and keeps the conclusions of the checks per head in `seen_checks` (final check
      5); the named conditions read only whether a head is in `heads` and which head is
      recorded, so the model holds `heads` as a set beside the recorded head, which keeps the
      model states finite, and the projection of T5 maps the list to that set. The model step
      copies the rule of `seen_checks` as the specification writes it (save `checks` under the
      replaced head, take the entry of the new head or empty, apply its pending checks), so that
      E4 covers a force-push back to a head whose checks will not run again; the conformance
      tests keep that copy equal to the one function of `apply` (T5). On the state, the growth
      is linear in the observed heads: one entry of `heads` per recorded head, at most one entry
      of `seen_checks` per distinct head. The model has two sessions, so that S1 to
      S6 and invariant 6 are explored, and covers the configurations of the slice: tier `small` or `substantial`, the effective set
      of person gates projected on the classes the model reaches (`merge` of the tiers `small`
      and `substantial`, the questions `repeated_failure` and `needs_validation` of I38; the
      question of I46 is in the floor), each distinct projection once, computed by the function
      of R60 from every profile and override that R52 accepts, about 7 sets, the number measured
      by T16 against the time budget (#372 point 12, decided by the maintainer on 2026-11-28), a changed path that is
      security-sensitive or none, policy with two required checks or none, task with or without
      coverage units. R60 itself is tested apart (AC87). Limit: the model has no issue of tier
      `contract`, so a defect specific to the waiver of its merge is not explored; AC17 and AC90
      test it on the state. Heads
      are abstract values `H1` to `H3`; the conclusion of each required check is `success`,
      `failure`, `timed_out` or `cancelled`. A check run is varied through `checks` after it;
      the one fact of the run that a selector reads, whether it reports a required check failed
      (`run_reports_a_failure` of I20, I42 and I51; R27, decided by the maintainer on
      2026-12-24), is a dimension of two values (`run_fails`), not the product of the
      conclusions of the run, which multiplied every pair of a check run by 25: measured on
      2026-12-24 in release mode with one thread, the enumeration of the rows took 863.5 seconds
      with the product against 61.5 on `main` and 82.1 with the two values, the selection of the
      pairs 48.5 against 2.0 and 3.5, and the whole step 1,303.9 seconds against 396.1 and 423.7
      (#515); `uv run just explore` on two cores took 268.5 seconds with the two values. A run that
      reports a failure is possible only at the recorded head with a required check failed
      after it, or at another head. The model step interprets the row of the table:
      selectors, guards in the order of R6, then `to` and `records` with their chained rows
      (T15). The enumeration of T15 leaves out the model states that no sequence of inputs
      reaches, each for a reason read from the table, not from an invariant of the
      specification: an issue at `review`, `pull_request` or `merge` has `verified_head`, since
      every row that enters them comes from `verify` (I10, which sets it), `review` (I13, I48)
      or `merge` (I22), and only the rows that leave them for `verify` or an earlier step clear
      it (I39, I43, I52) (`review` added by #358 on 2026-12-19, found by the step of the
      effects); at `merge` a recorded pull request is at `verified_head`, since I16 and I17
      enter `merge` only under `at_verified_head` and every new head leaves it (I22, I39); and
      an item checked or confirmed was checked by a step at or before the current state, since
      a refutation reopens the items of the step it returns to checked there or later and every
      item of the later phases (R71), so that no return moves an issue forward (#358, review of
      the step of the effects, 2026-12-19; the model also holds the empty checklist, that of an
      issue before its first result, so that the rows before `build` keep their cases); and at
      `pull_request` with a dispatch open the pull request has not moved after `verify`, since
      with a dispatch open a head is recorded only at `verified_head` (I15, I21), any other head
      leaves for `verify` (I39) and I26 restores a pull request as it was at its close (#358,
      decisions of 2026-12-18 applied on 2026-12-19). The
      same narrowing leaves out the inputs that the table Inputs and the other machines rule out
      (an observation of a pull request without its head, an `answer` to a gate that is no
      question, the end of a session without a hand-over and an approval that approves, which
      concern the session and the gate), and the states that invariants 2 and 4 forbid. T16,
      which reaches states by inputs, checks that every state it reaches is one that the
      narrowing keeps, the order of the items of R71 included (second review of #358,
      2026-12-17; the items, 2026-12-19); T15 already checks it on every state that the model
      step of one input produces.
    - **Environment.** The explorer models what the actors outside the engine can produce, and
      only that: the agent and the engine produce results of the open dispatch; the runtime
      produces the due events of an ended lease; a person (a recorded approver, or not) produces
      approvals, answers, stops, unblocks and a `limits_set` that raises a limit; the tracker
      produces observations only of heads that were pushed, and of pull requests that were
      opened. The head named by a `verification_result` and by the `step_result` of
      `pull_request` is a free choice among the recorded head, an earlier head of `heads`, an
      unpublished head (committed, never pushed) and nothing pushed (last check of the critic,
      item (a); AC86). The schema of the result of `pull_request` requires a head (T2b): the head
      of the branch of the issue on the tracker after the step, the head it pushed or the head
      already there (I44). The model keeps that remote branch head apart from the recorded head:
      a push sets the remote branch head, and only an observation of the tracker records a head,
      so "nothing pushed" names the remote branch head, which is the recorded head or a head
      pushed outside the engine and not yet observed (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); a result without a head is a
      `result_schema` rejection, explored as an input the schema refuses. A tracker may also
      push back an earlier head, which `new_head` treats as new. The CI produces each required
      check at most once per pushed head, so that E4 sees a head whose checks will not run again;
      a run at a head for which `stale_head` holds is kept in `seen_checks` at that head (I23)
      (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability).
    - **Search.** From the initial state of each configuration, the explorer applies every
      input of the alphabet to every model state reached, breadth first, to a depth of 10
      inputs, and expands each distinct model state once; the properties hold after each step,
      so this covers every sequence of that depth. Then 2,000 random walks of 400 inputs each,
      from a seed fixed in the test (`SplitMix64` of `test_support`), reach deeper states. Every
      failure prints the seed, the depth and the shortest sequence that reaches it. The depth
      was 40: T16 measured about five times the states for every two levels (33,000 states at
      depth 10, 212,000 at depth 12, beyond the memory of the runner at 14), so the search keeps
      depth 10 and reaches deeper states with the walks, within the CI step of 10 minutes (#359, decided by the maintainer on 2026-12-19).
      Measured at the end of T16 on 2026-12-19: 19,009 distinct worlds per configuration at
      depth 10, a world being the model state of the issue with what the actors outside the
      engine hold (the remote head, the heads the CI ran, the pushes reported); every
      configuration searched breadth first; 84 to 92 seconds (three runs) for the tests of `just explore`.
      When the full set of configurations does not fit that step, the walks run under every
      configuration and the search breadth first under the default configuration and one more
      for each distinct effective set of person gates, as T16 measures and reports (#359, decided by the maintainer on 2026-12-19).
      With the gate machine and the two sessions of T16b, the search of T16 runs unchanged under
      every configuration, the approvals and the answers going through the gate machine; with the
      two sessions, it runs breadth first to depth 10 under the first configuration of each
      effective set of person gates, and 200 walks of 400 inputs each under every configuration,
      by that rule. Measured at the end of T16b on 2026-12-23: 19,521 worlds at depth 10 under the
      first configuration without sessions and 26,326 with them; 218 seconds for the tests of
      `just explore` on a machine of two cores (#514).
    - **Properties**, checked after every step:
      - E1: exactly one row is selected for each pair of model state and input, or one refusal,
        or one recorded rejection of section Input classes (R6, R18, R32); two rows, or none for
        a pair the tables list, fail. This is the selector clause of AC1, on the model.
      - E2: the invariants 1 to 4, 6, 7, 9, 10 and 12 of section Invariants (invariant 10 (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); invariant 12, #376, second critic pass, finding 15; invariant 11 is E9), and the conditions that
        the table of section Machines and state states for each field ("only while", "cleared
        when", "set by"), each a named predicate that cites its row; holds and fields are never
        stale. Invariant 8 is explored on the model by T16b, on the events each step records;
        invariant 5, with two issues in one lane, by T16c (#516); AC20 and AC56 check both on
        the state.
      - E3 (AC86): no `gate_opened` of kind `merge`, no `gate_waived` and no I18 at a recorded head
        other than `verified_head`. I24 records an observed merge at any head, with
        `merged_without_approval`, and is not a merge of the engine.
      - E4 (AC86): no stuck state. From every reached state other than `done` and `superseded`, some
        sequence of inputs of the modelled actors changes the `issue_state` or removes a hold,
        through a row other than I24, I34 and I36. A state that waits for an event of the
        tracker that no modelled actor will produce, such as an observation of a head never
        pushed, is stuck, not `awaiting_external` (item (b) of the critic). The exclusion of I24, I34 and
        I36 is confirmed by the maintainer on 2026-11-28 (criterion: stability and
        maintainability). The hold that a sequence removes is a hold of the state it starts
        from: a stop then an unblock by a person is a way out, so a state that only a person's
        action leaves is not stuck (#359, decided by the maintainer on 2026-12-19).
      - E5 (AC86): no unbounded loop. A cycle of the explored graph that passes through two issue states
        or more, or through a dispatch, and along which no counter grows (turns, attempts,
        retries, new external heads), fails (item (c) of the critic). A new external head is a head
        that a modelled actor outside the engine pushed and the tracker reported, never a head
        named by a result (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability). A cycle of observations
        alone within one issue state is bounded by the tracker and is not reported. This definition
        of a cycle is confirmed by the maintainer on 2026-11-28 (criterion: stability and
        maintainability). A cycle that needs an action of a person at every turn (an approval,
        an answer, an unblock, a stop, a change of status) does not count: E5 counts only the
        cycles driven by the engine, the agents and the external actors, the CI and the tracker;
        an observation of what a person does on the tracker (a pull request closed, reopened,
        reviewed or merged, an issue closed, a tracker block edited) is an action of that
        person, for E4 and E5 alike {D}; and an expired lease of a dispatch counts a failed
        attempt toward the limits of R27 (I31), so that no loop of a dispatch and its lease
        repeats without bound
        (#359, decided by the maintainer on 2026-12-19).
      - The model of the gate machine for E6, the two sessions with S1 to S6 and invariant 6,
        and invariant 8 are explored by T16b, which T7b and T7c (gates, sessions and leases)
        wait for; T6a and T6b, which use neither, wait for T16 only (#359, decided by the maintainer on 2026-12-19).
        Invariant 5, with two issues in one lane, and the property that a blocked or held issue
        never prevents the progress of another issue are explored by T16c, after T8, whose lane
        rules the model reads (#514, decided by the maintainer on 2026-12-23).
      - E3 to E5 hold under each configuration above (AC86, #372); E3 concerns `gate_waived` of
        kind `merge` only (#372 B8, decided by the maintainer on 2026-11-28).
      - E6 (AC92): no `gate_waived` of a gate class of the floor (SPEC-0002 R61), and no
        `approval_recorded`, `question_answered` or `gate_resolved` without a modelled recorded
        approver as actor, under every configuration.
      - E9 (AC116; #376, decided by the maintainer on 2026-11-29): no `gate_opened` of kind
        `merge`, no `gate_waived` of kind `merge` and no merge accepted by I18 while an item of
        the checklist is neither confirmed nor dropped. The model holds three abstract items, a
        `requirement` item of `analysis_and_planning`, a `test` item of `development` and a
        derived `requirement` item of `review`, each in its state (`open`, `checked`,
        `confirmed`, `dropped`, R87; second critic pass, finding 15), and the agent identities that the tier of the configuration needs, which
        `next_steps` checks against `verifiers` before a claim (R86) (three
        for `substantial`: one for `reanalysis`, `checklist` and `build`, one for
        `counter_review`, one for `review`; the same for `small` when R72 prevents the skip),
        each item with the identity that checked it; a result may check, confirm or refute any
        item that the rules of section Checklists admit, so that I52, I54 and the reopenings are
        explored, and E4 and E5 hold with them. A configuration with fewer identities than the
        tier needs is not explored: R86 reports it as a stop, tested on the state by AC117. T16
        measures the time and the number of model states with these items against the budget of
        this rule (critic findings 6 and 19; the three items and the identities, #376, decided by
        the orchestrator on 2026-11-29 by the maintainer's criterion).
      - E7 of ADR 0032 (a hold on one issue never stops a ready issue of another lane) is not a
        property of this explorer, which keeps one issue: AC91 checks it on the real code with a
        property test and a structural test of readiness (SPEC-0002 Q31, decided by the maintainer on 2026-11-28).
      - E8 (AC92): the cycle of merge, roadmap change proposal and change applied under a waiver
        ends without a person, bounded by `limits.waived_roadmap_changes` (SPEC-0002 R67; #372 M3,
        decided by the maintainer on 2026-11-28). It needs a model of P12 and P13, outside the slice with the project gates, and is
        built with them.
    - **Counterexamples.** Each one becomes a regression test in `state/explore/regressions.rs`,
      with the sequence the explorer printed. Where it shows a defect of a rule, the task stops
      and the specification is amended at the row, with its date and origin, before any later
      task builds on that row; where it shows a defect of the table or a predicate, the fix is
      in the same pull request. A counterexample that needs an input no modelled actor can
      produce narrows the alphabet only by a decision of the maintainer recorded in the
      specification with its reason, never in the test alone.
    - **Conformance.** T5 adds the projection of the state to `IssueView`. Each task of `decide`
      (T6a to T7c) adds, for its rows, a conformance test: the sequences of the explorer,
      concretised with fixed values, are decided and applied on the state, and the projection of
      each state reached equals the model state of the model step. The model is an independent
      oracle, a deliberate copy of the effects of `apply` (AGENTS.md, one source), kept equal by
      this test (confirmed by the maintainer on 2026-11-28; criterion: stability and
      maintainability).
    - **CI and time budget.** `cargo test` in a debug build skips the search (an ignored test),
      so that the instrumented run of CI and `just check` stay fast. The full search, with the
      seed, depth and walks above, runs in release mode in two parallel jobs of
      `.github/workflows/ci.yml`, `Explorer · searches` (`uv run just explore-searches`, every
      test of `state::explore` but the conformance) and `Explorer · conformance`
      (`uv run just explore-conformance`, the module `state::explore::conformance`), each test
      exactly once, which share one release cache (shared-key) (#515, decided by the orchestrator
      on 2026-12-25, under the rule of the maintainer that slow checks are split into parallel
      jobs), both required checks, a job whose steps are skipped reporting success (decided by
      the maintainer on 2026-12-26); each must finish within 5 minutes on the runner of CI, and
      each step has a timeout of 10 minutes, the job 20. `uv run just explore` runs both. The tests of one job already run in
      parallel, one per core, and threads stay forbidden in the pure crate (`clippy.toml`,
      `scripts/check_core_io.py`), so the time of a job is bounded below by its longest test and
      by the processor time of its tests divided by the cores of the runner: measured on
      2026-12-25 on a machine of two cores, each test alone in a release build, 847 seconds of
      processor time for the 87 tests, 636 for the searches (of which 228 and 223 for the two
      searches and 143 for every row on every model state) and 211 for the conformance (of
      which 161 for the explored worlds); on 2026-12-26, with I16, I17 and I54, the machine no
      longer shared, 427 seconds for the searches and 161 for the conformance (of which 157 and
      122 for the longest test of each). On their first run on CI, the pull request #535 of #515
      on 2026-12-26, the searches job took 4 minutes 22 seconds and the conformance job 2 minutes
      54 seconds, build included, both within the budget of 5 minutes. The split gives the
      conformance, which grows with each row that `decide` builds, a runner of its own. They run on every push to `main`, and on a
      pull request only when the change touches `crates/wayloop-core/src/state/` or how the core
      builds (#510, decided by the maintainer on 2026-12-22). T16 measures the time and the number
      of model states and reports both in its pull request; when the measure exceeds the budget,
      the depth or the number of walks is lowered in that pull request and this rule amended
      with the measure, never silently. A change of seed, depth or walks is a change of this
      plan.

Also: `BTreeMap` and `BTreeSet` only in the pure crates; the `clippy.toml` of AC2 disallows the
clock, the environment, the file system, random sources and the hashed collections in the core.

## Decisions

Decided by the maintainer on 2026-11-25: every recommendation below is adopted (D1 (a), D2,
D3 (a)).

- **D1. Issues for the tasks.** A pull request closes exactly one issue (AGENTS.md). (a) One new
  issue per task that has none, created with `scripts/roadmap.py new` under the epics #21 and
  #22, as SPEC-0001 D7 did; #48 (T6b), #49 (T8), #50 (T9), #58 (T11), #161 (T7b) and #347 (T4)
  are closed by the tasks named in `tasks.md` (T2, T6 and T7 split into T2a, T2b, T6a, T6b,
  T7a, T7b and T7c, each with its own issue: second counter-review S10), and #51 and #162 stay open for the parts after the
  slice. (b) Intermediate pull requests cite `Refs #<n>` and close nothing. Decided: (a). The pull
  request of T0 cites `Refs: #48` and does not close #48.
- **D2. Roadmap order.** #161 and #162 are needed before #58 (counter-review section 4). The
  slice folds their minimal parts into T2b, T7a to T7c and T9; #161 closes with T7b, #162 stays open for
  the resume pack (SPEC-0003 R13, R44) and the publication of hand-overs (#52). Decided: #347 is
  in the roadmap; the order "#161 before #58" is written in the body of #58 by the orchestrator
  with `scripts/roadmap.py edit`.
- **D3. Mutation floor of the transition module (plan rule 8).** (a) No surviving mutant in
  `state/transitions.rs` and `state/guards.rs`, with a reviewed list of equivalent mutants;
  (b) 90 percent of mutants caught; (c) measure in T6 and set the floor in T7. Decided: (a): the
  table is data and every row and guard has a positive and a negative case (AC1), so a surviving
  mutant is a missing test or an equivalent mutant to list. The floor is checked before a release,
  not before each task: mutation testing runs at release time only (#471, decided by the maintainer on 2026-12-19).

## Contract changes

All new or additive; no released contract changes. Every task that adds a snapshot under
`schemas/` is a contract change: review plus the maintainer's approval.

- `envelope/result` v1, which no release holds: `Error.found` (optional, any JSON value) and the
  form `{ledger, line}` of `Source` (SPEC-0003 Q10). Additive.
- `events/<kind>/v1` for the 44 kinds of the slice: new contracts of the new area `events`.
- `artifacts/handover` v1 and `v1.input`: the descriptions of the `step` values (T1), under the
  version rules of ADR 0030.
- Contract enums `issue_state`, `hold_reason`, `stop_reason`, `reconciliation_code`,
  `gate_kind`, `gate_state`, `resolution`, `question_category`, `action_kind`, `risk_tier`,
  `integrity`, `phase`: new, inside the event contracts and, later, the outputs of `wayloop next` and
  `wayloop status` (SPEC-0004).
- Error codes: the codes of SPEC-0002 Errors and SPEC-0003 Errors used by the slice, as constants
  of `Code`; listed in the reference page of errors. `result_head_mismatch` (final check 5) is
  added by T2b with its `found` shape, a SHA, from the start: a contract change, of contracts
  that no release holds.
- The result of the step `pull_request` requires its head (SPEC-0002 I44, final check 5), in T2b:
  the contract `results/pull_request` of a new area `results` (#356, decided by the maintainer
  on 2026-11-28; SPEC-0003, Contracts of the ledger).
- ADR 0032 (#372), in T2c, since T2b is done and its snapshots are on `main`: the payload of
  `policy_set` (and the policy that a configuration gate proposes) gains `autonomy_profile`,
  `kept_gates`, `security_sensitive_paths` and the member `categories` of the entries of
  `waived_gates`; the payload of `gate_waived` gains `profile`, `critical`, `question`,
  `resolution` and `proposal`; `limits_set` (and the limits that a configuration gate proposes)
  gains `limits.waived_roadmap_changes`; `artifact_status_changed` gains `waiver`; the doc of
  the `paths` of `branch_changes_observed` states the deleted and renamed paths; the enums
  `autonomy_profile` and `waived_resolution`, and the values `stopped_by_policy` and
  `awaiting_valid_block` of `hold_reason`, are new; the codes `policy_floor_not_waivable`,
  `policy_override_conflict` and `policy_merge_gates_unordered` are new (Q24, B4), written with
  the other codes of R52 by T6a. The constant `ENABLED_AUTONOMY_PROFILES` of `wayloop-core`
  (R65) is not a contract. The member `waiver` of the gate issue is an artifact change of
  SPEC-0001 (Q7), in SPEC-0001 T28 under #377. No release holds these contracts: each change follows the
  version rules of ADR 0030 against the snapshots of `main`, and needs the maintainer's
  approval as a contract change.
- #376, in T2d (#393), after T2c: the members, kinds, enum values and codes listed in SPEC-0002
  section Interfaces under "Contract changes of #376" (`redo_turns` in the question, not
  `cost_if_wrong`; no `context` in `step_started`; no `complexity` in `plan_observed`;
  `approval_recorded` with `status_change` and an optional `gate`, and `checkout_released` with
  the reason `held`, each an amendment of version 1 of a contract that no release holds, under
  the decision of #355, not a version 2; the values `lane_overlap`, `rebuild`,
  `checklist_unconfirmed` and `independent_agent_unavailable`; the code
  `checklist_item_invalid`), and the payloads of the checklist kinds and of `ruling_recorded`
  (SPEC-0003 section Payloads). T2d adds neither `issue_base_moved` nor
  `pull_request_checks_requested`, which T7b and T8 add (section Event kinds registered by
  0.1.0), nor the parts that task T2e (#426) adds once the specification decides each of them:
  the executor call record of `handover_submitted` (R90), once the contract of the commands
  exists; the checklist parts of `step_result` and `verification_result`, once SPEC-0002 defines
  their form; `verify_checks` in the policy contract of SPEC-0021, once that contract exists
  (#393, decided by the maintainer on 2026-11-30). The forms were decided on 2026-12-21 (SPEC-0002
  R92 to R97, Q56 to Q78): T2e-1 adds the result contracts and the amendments of the events, T2e-2
  the executor call record of `handover_submitted` with the command contract of SPEC-0004, and
  `verify_checks` was already in the policy contract (#426, decided by the maintainer on
  2026-12-21). T2e-1 creates the result contracts of the executor steps, `results/<step>`
  version 1, with the checklist part, the rulings, the context and the question at their root;
  SPEC-0008 adds the members of each step by an amendment of version 1 while no release holds
  it. `verify_checks` needs no change: it is already in the policy contract, `config/project`
  version 1 (Q78). No release holds these contracts: each change
  follows ADR 0030 against the snapshots of `main` and needs the maintainer's approval as a
  contract change.
- No command contract is added: `wayloop next`, `status` and `history` belong to SPEC-0004
  (#57). The slice drives the core through the runtime in tests. The clauses of SPEC-0002 AC45
  and AC61 that need the input schema of a command at the entry point are therefore out of the
  slice (second counter-review S3).

## Test strategy

- **Test first.** Every acceptance criterion is a test named after it (`ac23_stale_dispatch`),
  written and committed before the code, failing for the expected reason. Expected values come
  from the specifications, never from running the code.
- **Techniques.** Model exploration of the table (plan rule 10) before any row is decided on
  the state, then conformance of `decide` and `apply` to the model; TDD for the rows and guards;
  property tests for the invariants of plan rule 6;
  contract tests for the snapshots, the table equality (AC54) and the fixtures of SPEC-0003
  `examples/`; end-to-end for the scenario runner (AC43) and the two-process writer (AC13 of
  SPEC-0003); manual check for AC52 of SPEC-0003.
- **Oracles.** The fixtures of `specs/0003-ledger/examples/` are computed with the hashing rule
  independently of the code; T3 regenerates the ledger fixtures with a script that does not use
  the crates it tests, before it writes the code (B11); the golden ledger of T10 is small and every value is reviewed by a
  person before it is committed (AC21, counter-review section 3).
- **Fault injection.** The test storage of plan rule 7 fails or stops at every operation and
  every byte offset.
- **Core quality.** The line coverage floor of the pure crates (95 percent) holds after every
  task; before a release, `just mutants` meets the floor of D3 on the transition module.

Acceptance criteria per task:

| Task | SPEC-0002 | SPEC-0003 |
| --- | --- | --- |
| T1 | (descriptions of `IssueStep`) | |
| T2a | (value types, header, `found` and `Source`) | AC61 |
| T2b | (payloads of the 44 kinds; the head required in the result of `pull_request`; `result_head_mismatch` with its `found` shape) | AC46 |
| T2c | (the contract members of ADR 0032: `policy_set`, `limits_set`, `gate_waived`, `artifact_status_changed`, the hold reasons and the enums of section Autonomy profiles; #372) | |
| T2d | (the contract members of #376: the checklist kinds, `ruling_recorded`, `verify_checks`, the limits and the budget, the members of `step_started`, `attempt_failed`, `branch_changes_observed`, `approval_recorded`, `gate_opened` and `gate_waived`) | AC73 (schemas), AC74 (registration) |
| T2e | (the remaining contract parts of #376: the executor call record of `handover_submitted`, the checklist parts of `step_result` and `verification_result`, `verify_checks` in the policy contract of SPEC-0021; #393, decided by the maintainer on 2026-11-30); T2e-1: AC126 to AC130 at the level of the contracts, and the guards of R96 on rows I10 and I11 (each form serialises to its schema and back, each invalid form refused with its code and reason); T2e-2: AC131 with S5 (#426, decided by the maintainer on 2026-12-21) | |
| T3 | AC58 (finishing part) | AC2, AC10, AC11, AC12 (genesis and format), AC17, AC26, AC49, AC50, AC56, AC57, AC58, AC65 (malformed line), each on the regenerated fixtures (B11) |
| T4 | (dependency of P10, P11, I34, R43) | |
| T14 | AC54, AC55 | |
| T15 | AC1 (selector clause, and a positive and a negative case of each guard, for every row of the slice, on the model) | |
| T16 | AC86 (E3 to E5, with items (a) and (b) of its environment, under every configuration of plan rule 10), AC92 (E6), AC116 (E9, and E4 and E5 with I52 and I54), and E1, E2 of plan rule 10 | |
| T5 | AC56, AC57, AC2 (`apply`) | AC16 (state part) |
| T6a | AC1 (rows I0 to I4), AC18, AC22, AC31 (first half), AC40, AC44, AC45 (first two clauses), AC47 (causes), AC52, AC53, AC58, AC62, AC63, AC64 (except the clause of `branch_type` `fix`), AC87, AC93, AC103, AC108 (its `wayloop init` clause), AC111 | AC14 (revision rule) |
| T6b | AC1 (rows I5 to I14, I27 to I29, I38, I46, I48, I50), AC79 (moved from T6a, #48, decided by the orchestrator on 2026-12-19, approved by the maintainer on 2026-12-20), AC5, AC6, AC7, AC23, AC25, AC26, AC27, AC28, AC29, AC31 (second half, by a fixture `limits_set`), AC32 (second half and the clause of S8, by a fixture `limits_set`), AC51, AC59, AC60, AC67, AC78 (except the clause of the answer), AC80, AC98, AC99, AC101, AC102, AC104, AC108 (its `checks_incomplete` clause), AC110 (its result clauses), AC113, AC114, AC118, AC1 for I52, and the decisions of AC126 to AC130 (#426, decided by the maintainer on 2026-12-21) | AC9, AC16, AC43 (refusal), AC59, AC72, AC73 (order of the events), AC74 (rulings) |
| T7a | AC1 (rows I15 to I17, I20 to I23, I39, I41 to I44, I47, I49, I51, I53, I54), AC35, AC38, AC65, AC66, AC68 (except its last clause), AC74, AC75, AC100, AC108 (its merge gate clause), AC109, AC115, AC121 | AC27 |
| T7b | AC1 (rows I18, I19, I24 to I26, I32 to I37, I45, G1 to G7 for merge and question gates), AC13, AC14, AC17, AC88 (its merge and question clauses, without its rule-waiver clauses), AC89, AC90 (its merge and question clauses), AC97 (its review clause), AC30, AC33, AC34, AC36, AC37, AC68 (last clause), AC69, AC70 (first and third parts), AC72, AC73, AC76, AC78 (clause of the answer, and the clause of `review_left`), AC84 (its clauses of I16 and I39, and its six clauses of 2026-11-28 on `result_head_mismatch`, the rejected push, the check run while `verified_head` is not in `heads`, the force-push back with `seen_checks`, and `head_unchanged` at the recorded head, rest on T5, T6b and T7a; its clauses of final check 6 on a stale check run kept in `seen_checks` also rest on T7a) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability), AC85, AC119 (the answers and the release of `wait`; its clauses of a later head rest on T7a), AC120, AC122 (its release clauses and its resumption clauses of R91), AC123 | |
| T7c | AC1 (rows I30, I31, S1 to S6), AC71, AC81, AC110 (its hand-over clause), AC124 | AC44, AC45, AC47 (without the quarantine) |
| T8 | AC3, AC19, AC20, AC21, AC24, AC39, AC41, AC77, AC82, AC91 (its issue clauses, its property test and its structural test of readiness; the project gates are outside the slice), AC105 (the row I33 of T7b with the action `cancel`), AC117, AC119 (its clause of the claims of one pass, second critic pass, A7), AC122 (its readiness clauses and its property test), AC125 | AC5 (decision part), AC41 (due events part), AC70 |
| T9 | AC61 (except its last clause) | AC13, AC14, AC15, AC22 (rewrite), AC24, AC48, AC63, AC64, AC65, AC68, AC71 |
| T10 | AC46, AC47 (replay) | AC1, AC21, AC22 (mismatch), AC67, AC69 |
| T11 | AC43 | |
| T13 (after the slice) | AC64 (clause of `branch_type` `fix`) | |

Every row of the tables Issue transitions and Session transitions, I52 to I54 of #376 included,
and every row G1 to G7 for merge and question gates, is in exactly one AC1 list of T6a to T7c
above (second counter-review
S11); T15 checks the selector clause of AC1 for all of them on the model first, and each task of
`decide` checks it again on the state.

Out of the slice, with their requirements: SPEC-0002 AC106, AC107 and AC112 (#376: stop of a brief, pause of the loop, counter-review of a waived subject), AC4, AC8 to AC12, AC88 and AC90 (their clauses of project and configuration gates), AC88 (its rule-waiver clauses, which rest on SPEC-0021 R7, Q34; #372, decided by the maintainer on 2026-11-29, review of #375, item 4), AC91 (its project gates), AC92 (E8), AC94 to AC96, AC97 (its clause of `waiver_used`), AC83 (Q18 and Q22, with the increment of `unassigned_provider_tokens`; the member itself, always present with 0, is in the slice through T5, final check 2), AC15, AC16, AC42, AC45
(last clause: the input schema of a command at the entry point, SPEC-0004), AC48, AC49, AC50,
AC61 (last clause: an input time with a fraction refused by the schema of its command), AC70
(superseded part); SPEC-0003 AC3, AC4, AC6 to AC8, AC18 to AC20, AC23, AC25,
AC28 to AC37, AC38 (waits for SPEC-0020), AC39, AC40, AC41 (summary part), AC42, AC47 (quarantine
part), AC51 to AC55, AC60, AC62, AC66.

## Documentation

- `docs/en/reference/errors.md` (or the error page of the reference): every code of the slice
  with its reason and severity (T2a, T2b for `result_head_mismatch`, T14 for the codes of the
  guards, T6a to T7c for the codes
  of the rules, T9); Italian edition stamped.
- `docs/en/concepts/architecture.md`: the state module, the transition table as data, the
  storage interface of the runtime (T5, T9); Italian edition.
- The concept pages of the issue cycle and of the ledger belong to #59 (engine documentation),
  after the slice.
- A fragment in `changes/` for every task with a visible effect.

## Risks and alternatives

- **The table drifts from the specification.** Mitigation: AC54 reads `spec.md`; a change of a
  row needs a change of the specification first (specs/README.md, rule 6).
- **`decide` grows beyond one task.** The rows are split between T6a (claims and step requests,
  `genesis`), T6b (steps, results, retries), T7a (pull request and checks), T7b (merge gate and
  holds) and T7c (sessions), each at most size M; all use the table of T14 and the views,
  selectors and guards of T15 (second counter-review S10; plan rule 10).
- **Row interactions found late.** Five reading-based checks each found one or two new
  interactions between rows. Mitigation: the explorer of T16 runs on the table before `apply`
  and `decide` exist, and every counterexample is answered before a task builds on its row (plan
  rule 10).
- **The explored space exceeds the time budget.** Pending checks per head and two sessions
  multiply the model states. Mitigation: each distinct model state is expanded once; T16
  measures time and states and lowers the depth or the walks in its pull request, with the
  measure written into plan rule 10.
- **The model and the code drift.** The model step is a second statement of the effects of
  `apply`. Mitigation: the conformance tests of T6a to T7c compare the projection of every state
  reached with the model step; a difference fails with the sequence that shows it.
- **An explorer that reports everything safe.** A model too generous to the engine hides
  defects that depend on the environment (critic, last check, section 3). Mitigation: the free
  choice of heads in results, the tracker that observes only pushed heads, and the definitions
  of stuck and of an unbounded loop in plan rule 10; T16 first runs each property against a
  table with a planted defect.
- **The projection is slow under the lock.** Every append rewrites `state.yaml`, and the state
  grows with every `external_id`, and linearly with the observed heads (`heads`, `seen_checks`). Mitigation: T10 measures the rewrite on a ledger of 10,000
  events against `lock_timeout_seconds` (10 seconds) and reports it in its pull request;
  SPEC-0003 Q16 decides the content.
- **Approval first.** Every task can start once the maintainer approves the amended
  specifications; no question of the amendment of ADR 0032 or of #376 blocks a task of the slice.
- **Safety moves from person gates to verification and rollback (ADR 0032).** A gap in the
  explorer or in the checks is merged without a person under a wide profile. Mitigation: the
  explorer runs every property under every effective set the model reaches (AC86, AC92), the
  floor is a property of its own (E6), and the engine of the slice refuses every profile but
  `supervised` until the pull request of rollback widens the constant of R65.
- **Scenarios written before the amendments.** The files of `examples/` are not normative until
  T11 rewrites them; T6a to T7c test the rows with their own cases. The ledger fixtures of
  SPEC-0003 were regenerated by T3 and are normative (SPEC-0003 section Examples, second
  counter-review B11; #441).
- **Rejected alternative: explore the real state after `decide` is built.** The explorer could
  run `decide` and `apply` on the state with small sets of values, with no model to keep equal.
  It would find the interactions of a row only after code is built on it, against the decision
  of the maintainer of 2026-11-25 (plan rule 10).
- **Rejected alternative: `decide` as nested matches without a table.** It cannot be compared with
  the specification by a test, and AC1 could not enumerate its rows (counter-review section 3).
- **Rejected alternative: `apply` that refuses inconsistent events.** A recorded event is a fact;
  refusing it would make replay depend on the order of checks (counter-review item 8).
