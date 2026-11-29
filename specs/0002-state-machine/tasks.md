# SPEC-0002 and SPEC-0003: Tasks of the smallest vertical slice

Rules: one task per pull request; `[P]` tasks touch disjoint files and can run in parallel; every
task names its verification technique; tick a task only when `uv run just check` passes. Tests are
written and committed first, and fail for the expected reason before the code exists.

Size: S up to about 300 changed lines with tests, M up to about 800. No task is larger.

Merge: a task marked **Maintainer** changes `crates/` or `schemas/` and waits for the
maintainer's confirmation (AGENTS.md, Merging); one with new snapshots under `schemas/` is a
contract change and needs the maintainer's approval. The decisions D1 to D3, adopted by the
maintainer on 2026-11-25, are in `plan.md`; the questions of the amendment of ADR 0032 (#372)
were answered by the maintainer on 2026-11-28. The amendment of #376 (2026-11-29) opened Q39 to
Q54; the critic reviewed it and the maintainer answered them on 2026-11-29, so they block no task.

Steps: the order 0 to 9 of the slice decided by the maintainer on 2026-11-25 (counter-review
section 4). A step may hold more than one task, so that no task exceeds size M. Step 1a, the
transition table and its explorer, comes before `apply` and the rest of `decide` (decided by the
maintainer on 2026-11-25: reading-based reviews converge slowly; the explorer finds row
interactions; plan rule 10). Task numbers are identities, not an order: T14 to T16 are placed in
step 1a, before T5.

Issues: under D1, a task marked "new issue" gets one with `scripts/roadmap.py new` before it
starts; "part of" names the issue that the last task of the group closes.

Prerequisites outside these specifications:
- The maintainer approves the amended SPEC-0002 and SPEC-0003 (after T0). Every question of the
  slice was answered on 2026-11-25.
- #267 (SPEC-0001 T17, the producer of branch names) before T6a.
- No counterexample of the explorer (T16) unanswered before T5 and T6a.
- The body of #58 names #161 before it (D2, an edit by the orchestrator).
- The amendment of ADR 0032 (#372) is approved before T2c, T14 and the tasks after them. From
  T14 onward the slice is built with profiles from the start, so that no code assumes that only
  the merge of the tier `small` can be waived (ADR 0032, What follows).
- The amendment of #376 was reviewed by the critic and its questions Q39 to Q54 were answered by
  the maintainer on 2026-11-29, before T2d; from T14 onward the slice is built with checklists
  from the start, so that no row is written twice.

## Step 0: specifications

- [ ] **T0 Amend SPEC-0002 and SPEC-0003 with the answers to the counter-review, and write the plan of the slice**
  - Covers: every item of the counter-review with a recommendation; the SPEC-0001 amendments of items 25 and 27; every item of the second counter-review (B1 to B12, S1 to S12, N1 to N5), with the SPEC-0001 amendments of B1 and B10 and the amendments of ADR 0009 of S5; `plan.md` and `tasks.md`. Issue: new issue (D1); `Refs: #48`.
  - Files: `specs/0001-artifact-model/spec.md`, `specs/0002-state-machine/spec.md`, `specs/0002-state-machine/plan.md`, `specs/0002-state-machine/tasks.md`, `specs/0003-ledger/spec.md`, `docs/en/project/adr/0009-contract-guidelines.md` and its Italian edition.
  - Tests first: none (specification).
  - Verification: none; `uv run python scripts/docs_sync.py coverage`, `uv run python scripts/roadmap.py check` and `uv run just check` pass.
  - Depends on: the decisions of the maintainer of 2026-11-25.
  - Size: not measured in code: specification text only. Small tier (documentation); the maintainer approves the specifications.

- [x] **T1 Align the descriptions of IssueStep with the issue states and ADR 0029**
  - Covers: SPEC-0001 (amended on 2026-11-25), counter-review section 2 (step descriptions); SPEC-0002 table Issue states. Issue: #354, done in #362 with T2a (#354, decided by the maintainer on 2026-11-28); the test of the Meaning column is `tests/process/test_issue_states.py`, since a crate may not embed a file outside its folder.
  - Files: `crates/wayloop-schemas/src/cycle.rs`, the generated snapshots of `artifacts/handover` (`schemas/artifacts/handover/`, `crates/wayloop-schemas/snapshots/`).
  - Tests first: a test that the description of every `IssueStep` value equals the column Meaning of the table Issue states of `specs/0002-state-machine/spec.md`, read from the file; the description of `merge` names the waiver of ADR 0029.
  - Verification: contract test.
  - Depends on: T0 approved. Not parallel with T2a or T2b: they regenerate the embedded snapshots of `wayloop-schemas`.
  - Size: S. Maintainer (crates, contract change).

## Step 1: contracts (#50, part 1)

T2 is split in two, so that no task exceeds size M (second counter-review S10).

- [x] **T2a Add the value types, the event header and the members found and Source to the contracts**
  - Covers: SPEC-0003 section Common fields, Contracts of the ledger (value forms, `Event<P>`, `found` with one meaning and its shape per code, `Source` `{ledger, line}`), R61; SPEC-0002 section Events (the header and the value types), counter-review items 56, 57, 65, 66 and plan rule 5; ADR 0009 C3 as amended on 2026-11-25 (`found`); the contract enums of `plan.md`; SPEC-0003 AC61. Issue: new issue (D1), part of #50.
  - Files: `crates/wayloop-schemas/src/{time,hash,tokens,state}.rs`, `crates/wayloop-schemas/src/event/mod.rs`, `crates/wayloop-schemas/src/error.rs` (`found`, `Source` `{ledger, line}`), `crates/wayloop-schemas/src/contract/` (registry, the new areas `events` and `ledger`), `schemas/envelope/result/`, `crates/wayloop-schemas/snapshots/`, `docs/en/reference/errors.md` and its Italian edition.
  - Tests first: `Revision`, `DispatchRef` and `GateRef` do not convert into each other; `ProviderTokens` and `SizeTokens` do not either; a `Timestamp` with a fraction of a second, or without `Z`, does not deserialise; `issue_state` lists `open`, the values of `IssueStep::ALL` and `done`, `superseded`, from one source; `Error.found` is left out when absent and never `null`; the version rule of AC61 of SPEC-0003.
  - Verification: contract test.
  - Depends on: T0 approved.
  - Size: M. Maintainer (crates, contract change).

- [x] **T2b Add the payloads of the 44 kinds of the slice to the contracts**
  - Covers: SPEC-0003 section Payloads, R9 (payloads of #161), R10 to R12 (payloads of #162), R45 (`model_turns`); SPEC-0002 section Events (payloads of the kinds of the slice); the 44 kinds of `plan.md`, `min_engine_version_raised` included (second counter-review B9); the head of the result of the step `pull_request` required, and `head_sha` of its `step_completed` (SPEC-0002 I44, final check 5); the code `result_head_mismatch` and `head_unchanged` (SPEC-0002 R37, I10, I44, final check 5) as a constant of `Code`, with its `found` shape, a SHA, written from the start, since no release holds these contracts; SPEC-0003 AC46. Issue: new issue (D1), part of #50.
  - Files: `crates/wayloop-schemas/src/event/kinds.rs`, `crates/wayloop-schemas/src/contract/` (one contract per kind), `schemas/events/<kind>/v1.json` for the 44 kinds of `plan.md`, the result type of the step `pull_request` and its snapshot, `crates/wayloop-schemas/src/error.rs` (`result_head_mismatch` and its `found` shape), `crates/wayloop-schemas/snapshots/`, `docs/en/reference/errors.md` and its Italian edition (the row of `result_head_mismatch`).
  - Tests first: every payload of the slice serialises to its schema and back; a kind outside the 44 is not registered; a `pull_request_checks_completed` whose checks are not sorted is refused with `syntax` (AC46); `checkout_released` has no reason `awaiting_merge`; `executor_call_recorded` has `model_turns` and no `turns`; a result of the step `pull_request` without a head does not validate; the `found` of `result_head_mismatch` is a SHA, and any other shape is refused.
  - Verification: contract test.
  - Depends on: T2a.
  - Size: M. Maintainer (crates, contract change).

## Step 1a: the transition table as data and its explorer (#48, part 1)

The table depends on the contracts, so step 1a follows T2b: its columns From and To are typed by
the contract enums of T2a (`issue_state`, `hold_reason`, `gate_kind`, `gate_state`), its column
Recorded by the event kinds of T2b, and its guards by the codes of section Errors. A table written
over strings would be rewritten when those types land, and AC54 compares the recorded events by
the spelling of their contract (one source). It needs nothing else: not the ledger (T3), not the
state or `apply` (T5), which build on it. The three tasks are sequential, each at most size M; each
has its own issue under D1, part of #48, which T6b still closes (D1). The full search runs in CI
within the time budget of plan rule 10.

- [ ] **T2c Add the contract members of the autonomy profiles (ADR 0032)**
  - Covers (#372, decided by the maintainer on 2026-11-28): SPEC-0002 section Events and Holds as amended for ADR 0032, against the contracts that T2b put on `main`: `policy_set` and `PolicyRulesChange` gain `autonomy_profile`, `kept_gates` and `security_sensitive_paths`, and the entries of `waived_gates` and `kept_gates` gain `categories` (required for `question`, absent otherwise; tiers only for `merge`); `limits_set` and `LimitsChange` gain `waived_roadmap_changes` (an integer from 0); `gate_waived` gains `profile`, `critical`, `question` (required for `question`, as in `gate_opened`), `resolution` (required for `question`) and `proposal` (for `roadmap` and `roadmap_change`); `artifact_status_changed` gains `waiver` (the hash of a `gate_waived`, present exactly when the engine takes a person transition); the enums `autonomy_profile` and `waived_resolution`; the values `stopped_by_policy` and `awaiting_valid_block` of `hold_reason`, and through it of `stop_reason`; the doc comment of `paths` of `branch_changes_observed` (deleted and renamed paths, B3); the doc comments of `WaivedGate` and `GateWaived`, which name the version that accepts only `merge`, rewritten to the constant of R65; the doc comment of `GateWaived.subject` rewritten to the subjects a waivable kind names, and a `gate_waived` of kind `configuration` refused at the level of the contract, since that kind is in the floor (#372, decided by the maintainer on 2026-11-29, review of #375, item 11). Not covered here: the codes of R52, which T6a adds with the other codes of `genesis`, and the member `waiver` of the gate issue (SPEC-0001 Q7), which SPEC-0001 T28 adds under #377, after this task. Issue: new issue (D1), part of #50.
  - Files: `crates/wayloop-schemas/src/event/machine.rs`, `crates/wayloop-schemas/src/state.rs`, `crates/wayloop-schemas/src/event/tests.rs`, `crates/wayloop-core/tests/event_contracts.rs`, `crates/wayloop-schemas/snapshots/events/` and `schemas/events/` for `policy_set`, `limits_set`, `gate_opened` (through the proposed change), `gate_waived`, `artifact_status_changed`, `issue_blocked`, `issue_unblocked` and `branch_changes_observed`, `changes/`.
  - Tests first: each new member serialises to its schema and back; `categories` is refused for a kind other than `question` and required for it; a `gate_waived` of kind `question` without `question` or `resolution` is refused, and one of kind `merge` with them is refused; `artifact_status_changed` with both `by` and `waiver` is refused; the hold reasons `stopped_by_policy` and `awaiting_valid_block` carry no `gate`; a `gate_waived` of kind `configuration` is refused; `schema_snapshots.py --diff-against origin/main` classifies each change as ADR 0030 requires, and a non-additive change is a new version.
  - Verification: contract test.
  - Depends on: T2b; the approval of the amendment of ADR 0032 (#372).
  - Size: M. Maintainer (crates, contract change).

- [ ] **T2d Add the contract members of verifiable checklists and of the pattern audit (#376)**
  - Covers (#376, decided by the maintainer on 2026-11-29, with the findings of the critic applied the same day): SPEC-0002 section Interfaces, "Contract changes of #376", and section Events as amended: `policy_set` gains `verify_checks` (sorted, each once, at least one); `limits_set` gains `limits.questions_per_issue`, `limits.question_min_cost` and `budgets.issue`; `branch_changes_observed` gains `status_changes` (against the default branch); the `question` of `gate_opened` and `gate_waived` gains `redo_turns` (an integer of turns; `cost_if_wrong` stays the text of a ruling, critic finding 2); `gate_waived` gains the resolution `rebuild`; `approval_recorded` gains `status_change`, with `gate` absent exactly when it is present (critic finding 14); `step_started` gains `items_due` (for `review` only) and the verifier of `counter_review`, and no `context` (critic finding 4); `attempt_failed` gains `failing_items` and the sources `checklist` and `lane_overlap`; the scope kind `issue` of `budget_exhausted` and `budget_restored`; the enums `cycle_phase` and `evidence_kind`; the values `cancel` of `action_kind`, `loop_paused` and `independent_agent_unavailable` of `stop_reason`, `lane_overlap` of `question_category`, `awaiting_lane` of `hold_reason`, `rebuild` of `waived_resolution`, and `status_change_unapproved` and `checklist_unconfirmed` of `reconciliation_code`; SPEC-0003 R64 and R65: the kinds `checklist_items_defined`, `checklist_item_checked`, `checklist_item_confirmed`, `checklist_item_refuted` and `ruling_recorded`, registered by 0.1.0 with no `min_engine_version_raised` (critic finding 3), with their `Rules` (an item checked before it is defined, confirmed before it is checked, refuted while neither checked nor confirmed, defined twice or out of the order of the next free identifier, or with evidence of another kind, refused with `event_schema` and `conflict`); the codes `checklist_items_unchecked`, `checklist_confirmation_missing`, `checklist_item_invalid`, `entry_checklist_incomplete`, `verify_checks_empty`, `checks_incomplete`, `question_below_threshold`, `question_limit` and `context_not_fresh`, as constants of `Code` with the `found` shapes of section Errors; the result parts of `step_result` and `verification_result` that the core reads (the checklist part with declared items without identifiers, the rulings, the context, `redo_turns`, the outcomes of the items with the ancestry of `red_commit`), as types of `wayloop-schemas` that SPEC-0008 will reuse. Not covered: the member `complexity` of a task, deferred to SPEC-0008 R9 (Q45); the kinds outside the slice (`subject_stopped`, `loop_paused`, `loop_resumed`, `counter_review_recorded`), the project step `subject_counter_review` and the result `counter_review_report`, which come with the project transitions; the member `excluded_verifiers` of the action `run_step`, an output of `wayloop next` (SPEC-0004), built in the core by T8. Issue: #393, part of #50.
  - Files: `crates/wayloop-schemas/src/event/{machine,kinds,checklist}.rs`, `crates/wayloop-schemas/src/state.rs`, `crates/wayloop-schemas/src/error.rs`, `crates/wayloop-schemas/src/contract/`, `crates/wayloop-schemas/snapshots/` and `schemas/events/` for the changed and new kinds, `crates/wayloop-core/tests/event_contracts.rs`, `docs/en/reference/errors.md` and its Italian edition, `changes/`.
  - Tests first: each new member and kind serialises to its schema and back; each rule of SPEC-0003 R64 refuses its case with `event_schema` and `conflict` (AC73); `verify_checks` `[]` is refused; `redo_turns` is required for `decision` and `methodology_choice` and refused for another category, and `ruling_recorded` keeps `cost_if_wrong` as text; `checklist_item_confirmed` with `source` `engine` and a `by` is refused; `approval_recorded` with both `gate` and `status_change`, or with neither, is refused; `step_started` with a member `context` is refused; `schema_snapshots.py --diff-against origin/main` classifies each change as ADR 0030 requires.
  - Verification: contract test; `tests/process/test_event_kinds.py` counts the 49 kinds and drops `counter_review_report` from `PENDING_INPUTS`.
  - Depends on: T2c; the critic's review of the amendment of #376 and the maintainer's answers to Q39 to Q54, both done on 2026-11-29.
  - Size: M; if it is larger, it splits into the checklist kinds (SPEC-0003) and the members of SPEC-0002. Maintainer (crates, contract change).

- [ ] **T14 [P] Hold the transition table of the slice as data, equal to the specification**
  - Covers (also, #376): the rows I52 to I54, the guards of the checklist (`checklist_items_unchecked`, `checklist_confirmation_missing`, `checklist_item_invalid`, `checks_incomplete`, `context_not_fresh`, `question_below_threshold`, `question_limit`, `verifier_not_independent` for `counter_review`), the selectors of I52 to I54 and the condition of R72 on the skip of `review`, and the table Evidence kinds and the map of cycle phases of section Checklists held once as data.
  - Covers (also, #372): the row G7 for every waivable gate class, the selectors of I16 and I17 on the effective set (R60) and on the security-sensitive paths (R66), and the table Profiles of section Autonomy profiles held once as data, from which the function of R60 reads.
  - Covers: SPEC-0002 R54 (rows I0 to I51, S1 to S6 and G1 to G7, each with its identifier, source states, input, selectors, guards, target with its effects and recorded events with their chained rows, a chained row recording its events except its own observed event; a retired row keeps its number and is absent from the table (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability)), the seven conditions of section Named conditions (`new_head`, `stale_head`, `at_verified_head`, `moved_after_verify`, `verified_head_unpublished`, `required_checks_green`, `required_check_failed`), held once and cited by the rows that use them, as the column Cited by of that section lists, so that each condition is one predicate in code (T15), R55 (each guard with exactly one code, each selector with none), plan rules 1, 2, 4 and 10 (Table); SPEC-0002 AC54, AC55. P1 to P13 are outside the slice: the test names them as absent until R45 to R48. Issue: new issue (D1), part of #48.
  - Files: `crates/wayloop-core/src/state/{mod,transitions,guards,selectors}.rs` (the table, `TransitionId`, `GuardId` with its code, `SelectorId`; predicates come in T15), `crates/wayloop-core/src/lib.rs`, `crates/wayloop-core/src/state/conditions.rs` (`ConditionId`, the seven named conditions), `crates/wayloop-core/src/state/codes.rs` (the codes named by the guards, as constants of `Code`; `result_head_mismatch` is imported from T2b, never declared twice), `crates/wayloop-core/tests/state_table.rs` (AC54, AC55), `docs/en/reference/errors.md` and its Italian edition (a row for each code of the guards).
  - Tests first: AC54 reads the tables Issue transitions, Session transitions and Gate transitions of `spec.md` and fails, with the identifier of the row, on a row added, removed or changed on one side; AC55 maps every guard to one code of the table Errors and every selector to none, and every code with the severity `refusal` or `recorded` to a guard or a named rule of its row, `result_head_mismatch` to the guards of I10 and I44; each named condition is cited by exactly the rows, requirements, sections and rows of section Errors that its column Cited by in section Named conditions lists, read from `spec.md`, a row such as I17 naming its conditions itself (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); the retired row I40 of the specification is absent from the table and no row chains it (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); the module denies `clippy::wildcard_enum_match_arm`.
  - Verification: contract test (AC54), TDD (AC55).
  - Depends on: T2b, T2c and T2d (the types above). Parallel with T4; not with T3, since both add a module to `crates/wayloop-core/src/lib.rs` (lanes of disjoint paths).
  - Size: M. Maintainer (crates).

- [ ] **T15 Evaluate the table on a model of one issue: views, selectors, guards and the model step**
  - Covers (also, #372): the pure function of the effective set of person gates (R60) with the floor (R61), one predicate, read by the selectors of G7, I16 and I17 on the model; SPEC-0002 AC87.
  - Covers (also, #376): the model of the checklist of plan rule 10 (E9: three abstract items and the identities of the tier) and the predicates of R68 to R72, R78 (no required check in the floor), R79, R83 to R85 and R87 on the views.
  - Covers: SPEC-0002 R54 (`decide` takes the row, evaluates its guards and applies its effects, here on the model), R55, R6 (the two levels of guards and their order), R18 (pairs absent from the table), plan rules 4 and 10 (Model); SPEC-0002 AC1, its selector clause and a positive and a negative case of each guard, for every row of the slice, on the model. Issue: new issue (D1), part of #48.
  - Files: `crates/wayloop-core/src/state/view.rs` (`IssueView`, `InputView`), `crates/wayloop-core/src/state/{conditions,guards,selectors}.rs` (the predicates, on the views; each of the seven named conditions one predicate, which the guards and selectors that cite it call), `crates/wayloop-core/src/state/explore/{mod,model,step}.rs` (compiled for tests only: the model of one issue with two sessions and the configurations of plan rule 10, the model step).
  - Tests first: while `verified_head` is set and a pull request is recorded, exactly one of `at_verified_head`, `moved_after_verify` and `verified_head_unpublished` holds, and with a required check `required_checks_green` and `required_check_failed` never hold together (section Named conditions), over every model state; for every pair of source state and input kind of the slice, every model state and input of that pair select exactly one row, one refusal or one recorded rejection; each guard has a positive case and a negative case that gives its code, the level-1 checks stopping at the first failure and the others reported in one pass in the order of the Guard column; the model step of each row gives the To and the Recorded of its row, chained rows included (I39 at once, the row of the checks after I15, I22, I26 and I44, which records its events except its own observed event) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability).
  - Verification: property test (exhaustive enumeration of the pairs on the model), TDD; `just mutants` meets the floor of D3 on `state/transitions.rs` and `state/guards.rs`.
  - Depends on: T14.
  - Size: M. If the review finds it larger, it splits by the row groups of T6a to T7c. Maintainer (crates).

- [ ] **T16 Explore every sequence of inputs on the model and check the properties of the table**
  - Covers (also, #376): E9 with a planted defect (I16 without its condition on the items), and E4 and E5 with I52 and I54 (AC116); the measure of time and model states with the three items of plan rule 10 (critic finding 19).
  - Covers (also, #372): the configurations of plan rule 10, one per distinct effective set of person gates that the model reaches, E3 to E5 under each (AC86, E3 on `gate_waived` of kind `merge`), E6 (AC92), with a planted defect: a waiver of the question `security_sensitive_action` (E6). E7 is checked by T8 (AC91); E8 is outside the slice.
  - Covers: plan rule 10 (Environment, Search, Properties E1 to E5, Counterexamples, CI and time budget); SPEC-0002 R54, R56 (invariants 1 to 4, 6, 7, 9 and 10 on the model; invariant 10 (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability)), section Machines and state (the conditions of each field), the notes of section Issue cycle on heads (no head that `verify` never checked reaches `merge`); the last check of the critic, section 3, items (a) to (c); SPEC-0002 AC86 (the properties E3 to E5, with the free choice of heads (a) and the definition of a stuck state (b)). Issue: new issue (D1), part of #48.
  - Files: `crates/wayloop-core/src/state/explore/{environment,search,properties,regressions}.rs`, `justfile` (recipe `explore`: seed, depth and walks of plan rule 10, release mode), `.github/workflows/ci.yml` (the step of the full search in the Rust job, timeout 10 minutes), and, for each counterexample that shows a defect of a rule, `specs/0002-state-machine/spec.md` at its row with date and origin, after the maintainer decides.
  - Tests first: each property E1 to E5 fails first on a table with a planted defect: two selectors that overlap (E1); a removal of a hold that keeps `closed_pull_request` (E2); I16 without its condition on `verified_head` (E3); a row that waits for an observation of an unpublished head (E4, item (b)); a return to `verify` that counts nothing on a head named by a result, which is not a new external head (E5, item (c); a new external head is a head that a modelled actor outside the engine pushed and the tracker reported (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability)); the model keeps the head of the remote branch apart from the recorded head, and the CI produces each required check at most once per pushed head (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); the model offers, for the head of a `verification_result` and of the `step_result` of `pull_request`, the recorded head, an earlier head of `heads`, an unpublished head and nothing pushed (item (a)); a failure prints the seed, the depth and the shortest sequence. Then the search on the real table: every counterexample becomes a regression test before it is fixed.
  - Verification: model exploration (breadth first to depth 40, each model state expanded once, and 2,000 seeded random walks of 400 inputs, within 5 minutes on the CI runner), property test; the pull request reports the measured time and the number of model states.
  - Depends on: T15. The tasks of `decide` start only when no counterexample of this task is unanswered.
  - Size: M. Maintainer (crates); `.github/workflows/ci.yml` changes no permission and adds no dependency.

## Step 2: ledger encoding in the core (#50, part 2)

- [ ] **T3 Encode, hash, finish and verify ledger lines in the core**
  - Covers: SPEC-0003 R2, R4, R22 (the minimum from the last `min_engine_version_raised`, B9), R23, R29, R57 to R60, hashing rule, integrity table, section Examples (regeneration of the ledger fixtures, second counter-review B11); SPEC-0002 R1 (finished events, item 1); SPEC-0003 AC2, AC10, AC11, AC12 (genesis and format, without `wayloop init`), AC17, AC26, AC49, AC50, AC56, AC57, AC58, AC65 (malformed line that is not the last); SPEC-0002 AC58 (finishing). Issue: new issue (D1), part of #50.
  - Files: `specs/0003-ledger/examples/` (the ledger fixtures `ledger.*.jsonl`, regenerated, and the script that regenerates them), `specs/0003-ledger/spec.md` (the revision of AC56, the line numbers of AC2, AC10, AC11, AC15, AC50, AC58 and of the table of section Examples, and the removal of the note that the fixtures are not normative), `crates/wayloop-core/src/ledger/{mod,encode,verify}.rs`, `crates/wayloop-core/src/lib.rs`, `crates/wayloop-core/tests/` (fixtures of `specs/0003-ledger/examples/`).
  - Tests first: first, as its own commit, regenerate the ledger fixtures to the amended payloads, with the kinds that 0.1.0 registers only (no `ruling_recorded`, `summary_recorded` or `summary_published`), a first `policy_set` with `project_name` after the first `limits_set`, no `budgets.intake`, the external identifier `plan:<previous>:<sha>:<part>` with `previous_plan_sha256`, `model_turns`, and the release `awaiting_checks` caused by the `step_result` of `pull_request` (its `dispatch`, not an `external_id`), with a script that does not use the crates under test, and state the new revision in AC56; then one test per AC above, with the regenerated files as fixtures; `finish(events, last)` gives consecutive `seq`, chained `prev_hash` and hashes that verify; `Integrity` is `broken` with the first broken line in `found`. The summary fixtures stay as they are, outside the slice (#52).
  - Verification: TDD, contract test, property test (AC57).
  - Depends on: T2b.
  - Size: M. Maintainer (crates).

## Step 3: artifact transitions as data (#347)

- [x] **T4 [P] Hold the allowed status transitions of SPEC-0001 as data in the core**
  - Covers: SPEC-0001 Statuses and transitions of every kind (as amended on 2026-11-25: task `approved` to `done`, gate issue of a rejected gate); SPEC-0002 R43 and the guards `transition_refused` of P10, P11, I34; counter-review section 2 (`STATUSES` not built). Issue: #347.
  - Files: `crates/wayloop-core/src/artifacts/transitions.rs`, `checks.rs` unchanged (`NOT_BUILT` removed by T15 of SPEC-0001, #6), `crates/wayloop-core/src/artifacts/mod.rs`.
  - Tests first: a test that reads the lines "Transitions:" of every kind in `specs/0001-artifact-model/spec.md` and compares them with the table, each with its actor (person or engine); a transition outside the table gives `transition_refused` with the reason `state` and the allowed targets in `expected`.
  - Verification: contract test, TDD.
  - Depends on: T0 approved; disjoint from T3 and T14.
  - Size: S. Maintainer (crates).

## Step 4: state model and apply (#48, part 2)

- [ ] **T5 Model the state with its invariants and fold events with apply**
  - Covers: SPEC-0002 section Machines and state (with `unassigned_provider_tokens` always present and 0 until AC83 is built, and `closed_pull_request`; final check 2; `heads` with repeated heads and the member `seen_checks` of `pull_request`, one rule applied by one function, final check 5), Invariants, R2, R56, R57, plan rules 2, 3 and 6; SPEC-0002 AC2 (`apply` and the `clippy.toml` of the core), AC56, AC57; SPEC-0003 AC16 (state part). Issue: new issue (D1), part of #48.
  - Files: `crates/wayloop-core/src/state/{mod,model,apply,invariants}.rs`, `crates/wayloop-core/src/state/view.rs` (the projection of the state to `IssueView`, plan rule 10), `crates/wayloop-core/clippy.toml`, `crates/wayloop-core/src/lib.rs`, `docs/en/concepts/architecture.md` and its Italian edition.
  - Tests first: `check_invariants` refuses each invariant broken by a hand-built state, and for the invariants of one issue reuses the named predicates of E2 (T16) on the projection, so that each invariant is written once; the projection of every state reached by `apply` is a model state of T15, with `heads` as a set beside the recorded head; the rule of the field `seen_checks` (final check 5) is one shared function of `apply`, called by every event that records a head (the rows I15, I21, I22, I26, I39, I41 and I43), never restated: `checks` kept in `seen_checks` under the head it replaces, then `checks` taken from the entry of the new head, removed from `seen_checks`, or empty when the head was never recorded, then the conclusions of `pending_checks` at that head applied over it as runs; `apply` appends a repeated head to `heads` and nothing for a sync at the recorded head; invariant 10 (the recorded head is the last entry of `heads`) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); a check run at a head for which `stale_head` holds is applied to `seen_checks` at that head (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); a force-push back restores the conclusions kept for the returning head; the growth is linear in the observed heads: `heads` gains one entry per recorded head and `seen_checks` holds at most one entry per distinct head; `apply` of every kind of the slice on the initial state, and of every event with an unknown issue or an absent checkout, returns a state without panic; the module denies `clippy::wildcard_enum_match_arm`.
  - Verification: TDD, property test.
  - Depends on: T2b, T3, T16 (the explored table and its predicates).
  - Size: M. Maintainer (crates).

## Step 5: decide from the explored transition table (#48, part 3)

T6 and T7 are split into five tasks, so that no task exceeds size M; each keeps its own issue
under D1 (second counter-review S10). They build on the explored table of step 1a: they read the
table of T14 and the views, selectors and guards of T15, and they do not change a row, a selector
or a guard except to apply an amendment of the specification, after which the explorer of T16
runs again in the same pull request. Each adds, for its rows, the conformance test of plan rule
10 in `crates/wayloop-core/src/state/explore/conformance.rs`. Before the pull request of each,
`just mutants` meets the floor of D3 on `state/transitions.rs` and `state/guards.rs` (plan rule
8).

- [ ] **T6a Decide claims and step requests from the explored table, and the genesis**
  - Covers (also, #372): R52 with the codes of the floor, of the overrides and of the order of merge tiers, one error per entry, floor first; R53 with the defaults of the autonomy and of `limits.waived_roadmap_changes`; R65, the constant `ENABLED_AUTONOMY_PROFILES` listing only `supervised`; the function of R52 and `genesis` take the set of enabled profiles as a parameter, and the constant is passed only at the entry point, so that the tests cover both sets without changing the constant (#372, decided by the maintainer on 2026-11-29, review of #375, item 8); R45 for the tightening keys that would give a refused policy (review of #375, item 1), outside the slice with the configuration gate; `DEFAULT_SECURITY_SENSITIVE_PATHS` (review of #375, Q-B, decided by the maintainer on 2026-11-29); SPEC-0002 AC52, AC53, AC87, AC93.
  - Covers (also, #376): R73 (the entry checklist in readiness, `entry_checklist_incomplete`, and the area in `not_in_lane`), R78 and R52, R53 (`verify_checks_empty` in `genesis`, and the defaults of the new limits), R81 (the guard of I3 for `counter_review`, against every agent of `reanalysis`); SPEC-0002 AC103, AC108 (its `wayloop init` clause), AC111.
  - Covers: SPEC-0002 R1, R3, R4, R6 (level 1 on `issue_state` only, B2), R18 to R20, R41, R43 (claim), R44, R52, R53, R54 and R55 (`decide` reads the table of T14 and the predicates of T15 through the projection of step 0 of the order inside `decide`), the function `genesis` (S2), rows I0 to I4 (I2 with the claim at `merge` refused by readiness, N3), section Names of a checkout (`feat` while the task has no `branch_type`, Q16 and B10; worktree from `project_name` of the first `policy_set` and the code `project_name_invalid`, Q21 and N4), section Revisions; the acceptance criteria of T6a in `plan.md`. Issue: new issue (D1), part of #48.
  - Files: `crates/wayloop-core/src/state/decide.rs`, `crates/wayloop-core/src/state/view.rs` (the projection of an input to `InputView`), `crates/wayloop-core/src/state/revision.rs`, `crates/wayloop-core/src/state/config.rs` (`genesis`: `ledger_created`, the first `limits_set` and `policy_set` of `wayloop init`), `crates/wayloop-core/src/state/explore/conformance.rs`, `docs/en/reference/errors.md` and its Italian edition (the codes of the rules), `changes/`.
  - Tests first: one test per AC of T6a; the cases of AC1 for the rows I0 to I4 on the state, with the exclusivity of their selectors; the conformance test for the rows I0 to I4 and the genesis.
  - Verification: TDD, property test (conformance to the model).
  - Depends on: T4, T5, T16; #267 (producer of branch names).
  - Size: M. Maintainer (crates).

- [ ] **T6b Decide the steps, their results and their retries**
  - Covers (also, #376): R68 to R72 (items declared with identifiers assigned by the engine, checked, and confirmed by `verify` in I10 and I11 and by the verifiers of `review` only, `checklist_item_invalid`, the refutation of I52 with its scope, the skip of `review` of R72 with the reserve of the tier `substantial`), R74 (the issue budget), R78 (`checks_incomplete`), R80 (rulings of the results), R83 (threshold and limit of questions, `redo_turns`), R84 (the context of a result as its dispatch); SPEC-0002 AC98, AC99, AC101, AC102, AC104, AC108 (its `checks_incomplete` clause), AC110 (its result clauses), AC113, AC114, AC118, AC1 for I52; SPEC-0003 AC73 (order of the events), AC74 (rulings).
  - Covers: SPEC-0002 R9 to R11, R21, R23 to R29 (R29 with the `limits_set` of S8 given by a fixture), R49 (the answer to a zero-unit question is in T7b), rows I5 to I14, I27 to I29, I38, I46, I48 (late skip of `review`, Q17), I50 (changed paths, in parts), the code `result_schema` (B7); SPEC-0003 R17, R21, R45, R59 (oversized results and commands; parts of `branch_changes_observed`, Q15); the acceptance criteria of T6b in `plan.md`. Issue: closes #48 (the transition table and its guards).
  - Files: `crates/wayloop-core/src/state/{decide,results}.rs`, `crates/wayloop-core/src/state/explore/conformance.rs`, `docs/en/reference/errors.md` and its Italian edition, `changes/`.
  - Tests first: one test per AC of T6b; the cases of AC1 for its rows; the conformance test for its rows.
  - Verification: TDD, property test (conformance to the model).
  - Depends on: T6a.
  - Size: M. Maintainer (crates).

- [ ] **T7a Decide the pull request and its checks**
  - Covers (also, #376): the derived items of the phase `review` (the `requirement` items checked by the work of `build` and confirmed on the tally in I13, the `command` items confirmed in I16 and I17) and the merge only with every item confirmed or dropped (R70, R87, invariant 11), I54 (`checklist_unconfirmed`), the drop of the items of a removed check in `apply` (R87), the merge gate in the floor without required checks (R78, R61), I53 with R79 (`status_change_unapproved`, compared against the default branch, and the removal of its hold at a later head without the change) and R85 (the question `lane_overlap`, `accepted_overlaps`, its waived resolution `rebuild`), the reopening of items on a return to `verify` (I39, I43), and the closures of I39 and I43 kept in `cancelled_dispatches`; SPEC-0002 AC100, AC108 (its merge gate clause), AC109, AC115, AC121.
  - Covers: SPEC-0002 R35, R37, R38, rows I15 to I17, I20 to I23, I39, I41 to I44 (I44 with the reason `awaiting_checks`, Q15, and only at `verified_head` without `head_pending`, B5; I22 and I39 at `verified_head` only, Q19; I42 for any conclusion, without counts, B3), I47 (any non-terminal state, B4), I49 (Q20), I51 (B3), I16 and I17 only at `verified_head`, with I39 for a passing check run at another recorded head (final check) and at once when `pull_request` is reached or its dispatch closes at another recorded head (final check 2), written as one shared step of `apply` that applies only when the pull request moved after `verify` (final check 4), and `head_pending` cleared by I41 and I43 (final check 3); I15 at `merge`, removing the hold `pull_request_closed` when it records a new pull request (final check 4); I16 and I17 chained by I15, I22, I26 and I44 for a policy with no required check, recording their events except their own observed event (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); the guards with the code `result_head_mismatch` of I44 (the head named by the result, the head of the branch of the issue on the tracker after the step, equals `verified_head` unless `moved_after_verify` holds (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); the head is required by the schema of the result, T2b) and of I10 (`stale_head` does not hold for the verified head, and the verified head is not the recorded head while `head_pending` is true, Q23 (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability)), both under R37 (final check 5): the row I10 is decided in T6b, but its negative case needs the `heads` of a pull request, which the rows of this task record; the selectors on `verified_head_unpublished` of I16, I20 (at `pull_request`), I39 and I51, so that while it holds a check run at the recorded head only updates `checks` (I51) (final check 5); `new_head` for I21, I22, I26, I39, I41 and I43, a head already in `heads` included when it is not the recorded head, and the code `head_unchanged` on the guards of I21, I22, I39, I41 and I43 for a `pull_request_synchronized` at the recorded head (one code, one meaning; `head_stale` stays for I23) (final check 5); I23 for a check result or a review at a head for which `stale_head` holds, a check run recorded as `pull_request_checks_completed` with its conclusions kept in `seen_checks` at its head, then `input_ignored` (`head_stale`) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); every row that records a head calls the shared function of `seen_checks` of T5, and none restates it (final check 5); section Input classes: an observation that fails a guard of its row is recorded as `input_ignored` with the code of that guard, as `actor_not_authorised` (R14) and `head_unchanged` (R37) are (final check 5), built once in the step of the guards of `decide`, since T7a is the first task that decides observations with guards; the clause of R38 for that case: conclusions recorded, no attempt counted, no move until the `pull_request` step publishes `verified_head` (final check 5); the fields `checks`, `pending_checks`, `pull_request_step_completed` (set by I44, N-S2) and `pull_request_pass_completed` (set by I44, cleared on entry to `pull_request` from `verify` or `review`); SPEC-0003 R9, R30; the acceptance criteria of T7a in `plan.md`. Issue: new issue (D1), part of #161.
  - Files: `crates/wayloop-core/src/state/{decide,pull_request}.rs`, `crates/wayloop-core/src/state/explore/conformance.rs`, `changes/`.
  - Tests first: one test per AC of T7a; the cases of AC1 for its rows, with the negative cases of `result_head_mismatch` for I10 and I44, I10 included at the recorded head while `head_pending` is true, until the hold `executor_failure` with no `pull_request` dispatch (Q23) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability), and `verified_head_unpublished` sending a passing and a failing check run to I51; a force-push back to an earlier head recorded as a new head, appended to `heads` again, with the conclusions of its checks restored from `seen_checks`; `head_unchanged` on each guard of I21, I22, I39, I41 and I43, for a `pull_request_synchronized` at the recorded head with a new `external_id`; an observation that fails a guard of its row recorded as `input_ignored` with the code of that guard and nothing else; AC35 as a property test over decided sequences; the conformance test for its rows, chained rows included (I16 and I17 chained by I15, I22, I26 and I44 under a policy with no required check, without their observed event) (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); a second pass at `at_verified_head` whose result names a head other than `verified_head` rejected with `result_head_mismatch`.
  - Verification: TDD, property test (conformance to the model).
  - Depends on: T6b.
  - Size: M. Maintainer (crates).

- [ ] **T7b Decide the merge gate, the merge and the holds**
  - Covers (also, #372): G7 for merge and question gates under every profile, the waived resolutions of R62 with the holds `stopped_by_policy` and `awaiting_valid_block`, the mark of R63, the floor of R61 and R66 for the merge gate (security-sensitive paths with deleted and renamed paths, and rule waivers that no recorded approver gave); SPEC-0002 AC88 and AC90 (merge and question clauses, without the rule-waiver clauses of AC88, which rest on SPEC-0021 R7 and are outside the slice, Q34), AC89, AC97 (its clause of the review `changes_requested` after a merge waiver; the clause of `waiver_used` is outside the slice with SPEC-0021). The profiles other than `supervised` are tested on the core with fixtures, since the constant of R65 refuses them at the entry until the pull request of rollback widens it.
  - Covers (also, #376): R39 (no `merge` proposed for a held issue), R75 (I33, I34 and the unblock of R36 close the open dispatch and keep it in `cancelled_dispatches`), the fixed options of the question `lane_overlap` (`option_unknown`), its answers `rebuild` (with I12 at the limits of R27), `proceed` and `wait`, and the hold `awaiting_lane`; the exit of the hold of R79 by an approver (`approval_recorded` with `status_change`, I32) and the accepted status changes recorded at the merge (I18); SPEC-0002 AC119 (its answers), AC120; the action `cancel` itself is proposed by T8.
  - Covers: SPEC-0002 R13 to R17 (merge and question gates), R30 to R34, R36, R39, R42 (holds), R43 (`done`), rows I18, I19, I24 to I26, I32 to I37, I45, G1 to G7 for merge and question gates (with the gate issue of S6 in the column Recorded), tables Holds (the answer of S9, kept in `no_unit_acknowledged` until the last hold is removed, N-S2; the target of every removal computed from the state at that moment with no target stored, the reopen restoring `closed_pull_request` and chaining the row of its checks, and a move out of `review` withdrawing the question of I46 with `review_left`, final checks 1 and 2; a reopen at a moved head decided as a synchronisation, the hold removed by a new pull request, the unblock closing an open dispatch, `closed_pull_request` deleted with the holds, I18 only at the recorded head, final check 3; R34 with the head condition and the reopen recording only its own observation, final check 4) and Reconciliation codes; the acceptance criteria of T7b in `plan.md`. Issue: closes #161 (pull request events).
  - Files: `crates/wayloop-core/src/state/{decide,holds}.rs`, `crates/wayloop-core/src/state/explore/conformance.rs`, `docs/en/reference/errors.md` and its Italian edition, `changes/`.
  - Tests first: one test per AC of T7b, AC84 with its six clauses added on 2026-11-28 (final check 5): the result of I44 naming another head rejected with `result_head_mismatch` until the hold `executor_failure`, and a result naming no head rejected with `result_schema` (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability); a push rejected by the tracker reported as `executor_failure` and decided by I28 or I29, with no move to `verify`; a `verification_result` at an earlier head of `heads` rejected with `result_head_mismatch`; a check run, passing or failing, while `verified_head` is not in `heads`, updating `checks` only; and its two later clauses of the same day: a force-push back from H2 to H1 at `pull_request` gives `heads` H1, H2, H1, the issue at `verify` by I39 with no attempt counted, a check run at H2 ignored with `head_stale` and kept in `seen_checks` at H2 (decided by the maintainer on 2026-11-28, final check 6; criterion: stability and maintainability), and, with every required check `success` at H1 earlier, `checks` restored from `seen_checks` so that I16 or I17 applies after `verify` and I44 with no new check run; a `pull_request_synchronized` at the recorded head with a new `external_id` recorded as `input_ignored` with `head_unchanged` and nothing else; the cases of AC1 for its rows; AC13 as a property test over decided sequences; the conformance test for its rows, chained rows included.
  - Verification: TDD, property test (conformance to the model).
  - Depends on: T7a.
  - Size: M. Maintainer (crates).

- [ ] **T7c Decide sessions, checkouts and leases**
  - Covers (also, #376): R80 for the rulings of the hand-over of S2; SPEC-0002 AC110 (its hand-over clause).
  - Covers: SPEC-0002 R22 (the task condition of B1), rows I30, I31, S1 to S6 (the checkout as a guard, S4; the end of a session without a checkout, B12; renewals never retries, B8); SPEC-0003 R10, R12, R43, R46 to R48 (without the quarantine), R52 (the exception of `lease_renewal_requested`); the acceptance criteria of T7c in `plan.md`. Issue: new issue (D1), part of #162; #162 stays open for the resume pack and the publication of hand-overs.
  - Files: `crates/wayloop-core/src/state/{decide,sessions}.rs`, `crates/wayloop-core/src/state/explore/conformance.rs`, `docs/en/reference/errors.md` and its Italian edition, `changes/`.
  - Tests first: one test per AC of T7c; the cases of AC1 for its rows; the conformance test for its rows, with two sessions.
  - Verification: TDD, property test (conformance to the model).
  - Depends on: T7b.
  - Size: S. Maintainer (crates).

## Step 6: next steps and due events (#49)

- [ ] **T8 Compute the next steps, the ready work and the events due by time**
  - Covers (also, #372): R64, a gate or a hold stops one subject, never the loop, with the definition of dependent work; SPEC-0002 AC91 (its issue clauses, its property test and its structural test of readiness, which replace E7 in the explorer, Q31).
  - Covers (also, #376): R75, the action `cancel` and its lifetime (until the `executor_call_recorded` of the dispatch or the end of its session, Q48); R74 in readiness, with the lane kept and the stop `budget_exhausted` of the scope `issue`; R86, the parameter `verifiers` of `next_steps`, `excluded_verifiers` and the stop `independent_agent_unavailable`; SPEC-0002 AC105, AC117.
  - Covers: SPEC-0002 R5, R19, R22 (with the session without a checkout of S6, B12), R35, R38 (`awaiting_checks`), R39, R42 (with the value `no_active_sprint` of the enum `stop_reason` and its description, section Stop reasons; the behaviour of AC83 is outside the slice, decided by the maintainer on 2026-11-25), section Ready work and lanes, section Time; SPEC-0003 R11, R28, R43 (without the summary), R46; the acceptance criteria of T8 in `plan.md`. Issue: closes #49.
  - Files: `crates/wayloop-core/src/state/{next,due,lanes}.rs`, `changes/`.
  - Tests first: one test per AC of T8; AC3 and AC20 as property tests, AC20 with the runtime model of the specification; `next_steps` has no time parameter, and with `Integrity::Broken` returns only `ledger_broken`.
  - Verification: TDD, property test.
  - Depends on: T7c.
  - Size: M. Maintainer (crates).

## Step 7: the writer in the runtime (#50, part 3)

- [ ] **T9 Write the ledger through one locked writer behind a storage interface**
  - Covers: SPEC-0003 R1, R18 to R20, R24, R27, R28, R52, R62, R63, section One writer and concurrency, section Storage (segments, quarantine of a torn tail, genesis by rename); SPEC-0002 R41 (under the lock), R59; the acceptance criteria of T9 in `plan.md`; the lease part of #162. Issue: closes #50.
  - Files: `crates/wayloop-runtime/src/ledger/{mod,storage,lock,writer,loader}.rs`, `crates/wayloop-runtime/Cargo.toml` (lock crate, if one is needed, under `docs/en/project/dependencies.md`), `crates/wayloop-runtime/tests/`, `.github/workflows/ci.yml` (AC13 on Linux, macOS and Windows), `docs/en/concepts/architecture.md` and its Italian edition, `changes/`.
  - Tests first: one test per AC of T9; the test storage injects a failure at every operation and an interruption at every byte of an append (AC48, AC65); AC13 with the test binary and the append path it names.
  - Verification: TDD, property test, end-to-end (AC13).
  - Depends on: T8. Security review if a dependency is added.
  - Size: M. Maintainer (crates).

## Step 8: replay, projection and a golden ledger (#51, part 1)

- [ ] **T10 Replay the ledger, write the projection and check a hand-reviewed golden ledger**
  - Covers: SPEC-0003 R3, R25, R54 (the fold version constant), section Replay and snapshots (full replay only), section Storage (projection); SPEC-0002 R2, R7; the acceptance criteria of T10 in `plan.md`; the measure of the rewrite of the projection (counter-review item 75). Issue: new issue (D1), part of #51; #51 stays open for snapshots (SPEC-0003 R7, R31, R32).
  - Files: `crates/wayloop-runtime/src/ledger/projection.rs`, `crates/wayloop-core/src/state/fold.rs` (`FOLD_VERSION`), `tests/golden/ledger/` (golden ledger and `state.yaml`, each value reviewed by a person), `crates/wayloop-runtime/tests/`, `.github/workflows/ci.yml` (AC21 on three platforms), `changes/`.
  - Tests first: AC21 against the golden files; AC67 fails when the replayed state changes without a new `FOLD_VERSION`; AC69 key order and the two counts that replace the collections (SPEC-0003 Q16); AC1 over 10,000 decided events; a benchmark test that reports the time of the rewrite of `state.yaml` on 10,000 events in the pull request.
  - Verification: end-to-end, property test, TDD.
  - Depends on: T9.
  - Size: M. Maintainer (crates).

## Step 9: dry run on local fixtures (#58)

- [ ] **T11 Run the scenarios of the issue cycle end to end against the writer and replay them**
  - Covers: SPEC-0002 R58, AC43, section Examples; the gate of M1 ("drives the issue cycle in a dry run on local fixtures"); counter-review section 4, code pattern 9. Issue: closes #58.
  - Files: `specs/0002-state-machine/examples/trace.schema.json`, the four scenarios of `specs/0002-state-machine/examples/` rewritten in the trace format and to the amendments of 2026-11-25, `crates/wayloop-runtime/tests/scenarios.rs` (runner, fake executor, fake tracker, temporary git common directory), `changes/`.
  - Tests first: each scenario validates against the trace schema; a scenario with an unbound symbol or a missing field fails; the runner binds symbols at their first appearance; after the last step, a full replay of the produced ledger equals the state of the writer byte for byte.
  - Verification: end-to-end.
  - Depends on: T10.
  - Size: M. Maintainer (crates, specification examples).

## After the slice

- [ ] **T13 Add the member branch_type to the task artifact**
  - Covers: SPEC-0001 Task, member `branch_type` (as amended on 2026-11-25, SPEC-0002 Q16; named `branch_type`, second counter-review B10); SPEC-0002 section Names of a checkout; SPEC-0002 AC64, the clause of the `branch_type` `fix`. Issue: new issue (D1), under the epic of the artifact model (#18).
  - Files: `crates/wayloop-schemas/src/artifact/plan.rs` (`Task`), the generated snapshots of `artifacts/task`, `crates/wayloop-core/src/state/` (the type of the branch from the task), `specs/0001-artifact-model/examples/` (a task with `branch_type`), `tests/contract/validate/v1/`.
  - Tests first: a task with `branch_type` `fix` validates and gives a branch `fix/<issue>-<slug>` (AC64); a `branch_type` that is not a type of the policy is refused with `artifact_schema` and the reason `enum`; a task without `branch_type` still gives `feat`; a `plan_observed` item of type `task` with a `branch_type` keeps `type` as the artifact type.
  - Verification: contract test, TDD.
  - Depends on: T6a, #267.
  - Size: S. Maintainer (crates, contract change).

## Verification

- [ ] T12 Review by risk tier of every task with an agent other than the implementer; a separate
  `simplifier` pass on T3 to T8 and T14 to T16, which touch the pure crates; the `contract-auditor`
  role on T1, T2a, T2b, T2c and T2d; the mutation floor of D3 on T15, T6a, T6b, T7a, T7b and T7c; the full
  search of T16 green in CI within its time budget after every task that changes a row; every acceptance criterion of the slice ticked in
  `spec.md` with the test that proves it.
