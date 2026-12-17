//! The tests of task T15 on the model of one issue (SPEC-0002 AC1 on the model, R6, R18, R54,
//! R55; plan rules 4 and 10).

// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{CyclePhase, EvidenceKind, IssueState, QuestionCategory};

use super::model::{
    AGENT, ALL_DIMS, Dim, base_input, base_issue, condition_reads, guard_reads, random_state,
    rows_read, selector_reads, states, visit,
};
use super::step::{Outcome, candidates, class_of, decide, failing_guards, outcome, select};
use crate::Code;
use crate::state::checklist::phase_of;
use crate::state::conditions::ConditionId;
use crate::state::guards::GuardId;
use crate::state::selectors::SelectorId;
use crate::state::transitions::{
    GatePhase, InputClass, InputKind, ResultInput, SessionPhase, Source, TRANSITIONS, Transition,
    TransitionId,
};
use crate::state::view::{
    Answer, Declared, InputView, IssueView, ItemState, ItemView, QuestionView,
};
use crate::test_support::SplitMix64;

/// The input of the table Inputs that stands for `on` in the model: the input itself, a
/// `step_result` for an outcome, and for a trigger an input that produces it.
fn name_of(on: InputKind) -> InputName {
    match on {
        InputKind::Input(input) => input,
        InputKind::StepResult(_) | InputKind::Refused(ResultInput::StepResult) => {
            InputName::StepResult
        }
        InputKind::Refused(ResultInput::VerificationResult) => InputName::VerificationResult,
        InputKind::AnyObservation => InputName::IssueReopened,
        InputKind::HoldsInput => InputName::UnblockRequested,
        InputKind::ApprovalState | InputKind::WithdrawalTrigger => InputName::Approval,
        InputKind::LeaseEnded | InputKind::AttemptEnded | InputKind::Chained => {
            InputName::SessionEndRequested
        }
    }
}

/// The sources of the three machines of the slice.
fn sources() -> Vec<Source> {
    let mut all: Vec<Source> = IssueState::ALL.iter().map(|s| Source::Issue(*s)).collect();
    all.extend(SessionPhase::ALL.iter().map(|p| Source::Session(*p)));
    all.extend(GatePhase::ALL.iter().map(|p| Source::Gate(*p)));
    all
}

/// Whether `source` is a state of the machine of `row`.
const fn same_machine(source: Source, other: Source) -> bool {
    matches!(
        (source, other),
        (Source::Issue(_), Source::Issue(_))
            | (Source::Session(_), Source::Session(_))
            | (Source::Gate(_), Source::Gate(_))
    )
}

/// The input kinds of the alphabet of the machine of `source`: every kind that a row of the
/// machine takes, every observation for an issue (R32), without the kinds that rows produce
/// themselves (a refused result, a chained row, the end of an attempt), which the model step
/// derives.
fn alphabet(source: Source) -> Vec<InputKind> {
    let mut kinds: Vec<InputKind> = Vec::new();
    let mut push = |k: InputKind| {
        if !kinds.contains(&k) {
            kinds.push(k);
        }
    };
    for r in TRANSITIONS {
        if !r.from.iter().any(|f| same_machine(source, *f)) {
            continue;
        }
        for k in r.input {
            match k {
                InputKind::Refused(_)
                | InputKind::Chained
                | InputKind::AttemptEnded
                | InputKind::AnyObservation => {}
                InputKind::Input(_)
                | InputKind::StepResult(_)
                | InputKind::LeaseEnded
                | InputKind::ApprovalState
                | InputKind::WithdrawalTrigger
                | InputKind::HoldsInput => push(*k),
            }
        }
    }
    if matches!(source, Source::Issue(_)) {
        for name in InputName::ALL {
            if class_of(InputKind::Input(name)) == Some(InputClass::Observation) {
                push(InputKind::Input(name));
            }
        }
    }
    kinds
}

/// The facts that the selection of the pair `(source, on)` reads: the clauses of its rows, of
/// the rows that take its refused results (I28, I29), and of I0 for an observation.
fn pair_dims(source: Source, on: InputKind) -> Vec<Dim> {
    let mut rows: Vec<&Transition> = candidates(source, on).collect();
    if class_of(on) == Some(InputClass::Result) {
        for refused in [
            InputKind::Refused(ResultInput::StepResult),
            InputKind::Refused(ResultInput::VerificationResult),
        ] {
            rows.extend(candidates(source, refused));
        }
    }
    let mut dims = rows_read(rows);
    if class_of(on) == Some(InputClass::Result) {
        dims.insert(Dim::Dispatch);
    }
    dims.into_iter().collect()
}

/// The base views of the pair `(source, on)`.
fn base(source: Source, on: InputKind) -> (IssueView, InputView) {
    let issue = base_issue(source);
    let input = base_input(name_of(on), source, &issue);
    (issue, input)
}

#[test]
fn the_head_conditions_are_exclusive_and_the_check_conditions_never_hold_together() {
    // Section Named conditions: while `verified_head` is set and a pull request is recorded,
    // exactly one of `at_verified_head`, `moved_after_verify` and `verified_head_unpublished`
    // holds; with a required check, `required_checks_green` and `required_check_failed` never
    // hold together, a check run at the recorded head applied first. Over every model state of
    // the heads, the checks and the runs.
    let dims = [Dim::Heads, Dim::HeadPending, Dim::Checks, Dim::Run];
    let issue = base_issue(Source::Issue(IssueState::Step(IssueStep::PullRequest)));
    let mut count = 0_u32;
    for name in [
        InputName::PullRequestChecksCompleted,
        InputName::PullRequestSynchronized,
    ] {
        let input = InputView::new(name);
        for (issue, input) in states(&dims, &issue, &input) {
            count += 1;
            let holds = |c: ConditionId| c.holds(&issue, &input);
            if issue.verified_head.is_some() && issue.pull_request.is_some() {
                let one = [
                    ConditionId::AtVerifiedHead,
                    ConditionId::MovedAfterVerify,
                    ConditionId::VerifiedHeadUnpublished,
                ]
                .into_iter()
                .filter(|c| holds(*c))
                .count();
                assert_eq!(one, 1, "{issue:?} {input:?}");
            }
            if !issue.checks.is_empty() {
                assert!(
                    !(holds(ConditionId::RequiredChecksGreen)
                        && holds(ConditionId::RequiredCheckFailed)),
                    "{issue:?} {input:?}"
                );
            }
        }
    }
    assert!(count > 10_000, "{count}");
}

#[test]
fn a_check_run_at_the_recorded_head_is_applied_before_the_check_conditions() {
    // R38, second counter-review B3: a `cancelled` conclusion leaves its entry unchanged; a run
    // at another head changes nothing.
    use wayloop_schemas::event::kinds::CheckConclusion as K;
    let mut issue = base_issue(Source::Issue(IssueState::Step(IssueStep::PullRequest)));
    Dim::Heads.set(6, &mut issue, &mut InputView::new(InputName::PlanObserved));
    issue.checks = vec![Some(K::Failure), None];
    let mut input = InputView::new(InputName::PullRequestChecksCompleted);
    input.head = issue.recorded_head();
    input.run = vec![Some(K::Success), Some(K::Success)];
    assert!(ConditionId::RequiredChecksGreen.holds(&issue, &input));
    input.run = vec![Some(K::Success), Some(K::Cancelled)];
    assert!(!ConditionId::RequiredChecksGreen.holds(&issue, &input));
    assert!(!ConditionId::RequiredCheckFailed.holds(&issue, &input));
    input.head = Some(super::model::H2);
    input.run = vec![Some(K::Success), Some(K::Success)];
    assert!(ConditionId::RequiredCheckFailed.holds(&issue, &input));
    issue.checks.clear();
    assert!(ConditionId::RequiredChecksGreen.holds(&issue, &input));
}

#[test]
fn every_selector_and_condition_reads_only_the_facts_it_declares() {
    // The enumeration of a pair varies only the facts its clauses read: every other fact,
    // changed at random, leaves each selector and condition unchanged. The run of a check
    // stays empty, since the enumeration varies `checks` after it (Dim::Run).
    let mut random = SplitMix64(358);
    let names = [
        InputName::PullRequestChecksCompleted,
        InputName::PullRequestSynchronized,
        InputName::StepRequested,
        InputName::StepResult,
        InputName::Approval,
        InputName::Answer,
    ];
    for _ in 0..3_000 {
        let state = IssueState::ALL[random.below(IssueState::ALL.len() as u64)];
        let name = names[random.below(names.len() as u64)];
        let source = Source::Issue(state);
        let mut issue = base_issue(source);
        let mut input = base_input(name, source, &issue);
        random_state(&mut random, &mut issue, &mut input);
        input.run.clear();
        let check = |reads: &[Dim],
                     holds: &dyn Fn(&IssueView, &InputView) -> bool,
                     what: &str,
                     random: &mut SplitMix64| {
            let (mut other_issue, mut other_input) = (issue.clone(), input.clone());
            for dim in ALL_DIMS {
                if !reads.contains(dim) && *dim != Dim::Run {
                    dim.set(
                        random.below(dim.size() as u64),
                        &mut other_issue,
                        &mut other_input,
                    );
                }
            }
            assert_eq!(
                holds(&issue, &input),
                holds(&other_issue, &other_input),
                "{what} reads a fact it does not declare: {issue:?} {input:?} / \
                 {other_issue:?} {other_input:?}"
            );
        };
        for selector in SelectorId::ALL {
            let mut reads: Vec<Dim> = selector_reads(selector).to_vec();
            for c in selector.conditions() {
                reads.extend(condition_reads(*c));
            }
            check(
                &reads,
                &|i, n| selector.holds(i, n),
                selector.id(),
                &mut random,
            );
        }
        for condition in ConditionId::ALL {
            check(
                condition_reads(condition),
                &|i, n| condition.holds(i, n),
                condition.id(),
                &mut random,
            );
        }
    }
}

/// What a case of a pair became, for the summary of the enumeration.
fn label(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Row(id) => id.to_string(),
        Outcome::Refused(codes) => format!("refused:{}", ids(codes)),
        Outcome::Rejected { row, codes } => format!("{row}:{}", ids(codes)),
        Outcome::Ignored(code) => format!("ignored:{}", code.id()),
        Outcome::Reconciliation => "reconciliation".to_owned(),
        Outcome::NotApplicable => "not_applicable".to_owned(),
        Outcome::Ambiguous(rows) => format!(
            "ambiguous:{}",
            rows.iter().map(|r| r.id()).collect::<Vec<_>>().join("+")
        ),
    }
}

fn ids(codes: &[Code]) -> String {
    codes.iter().map(Code::id).collect::<Vec<_>>().join("+")
}

#[test]
fn every_pair_selects_exactly_one_row_one_refusal_or_one_recorded_rejection() {
    // AC1, its selector clause, on the model (E1 of plan rule 10; R6, R18, R32, R55): every
    // model state and input of every pair of source state and input kind gives exactly one
    // outcome; two rows selected is a defect of the table.
    let mut ambiguous: BTreeMap<String, usize> = BTreeMap::new();
    let mut seen: BTreeSet<TransitionId> = BTreeSet::new();
    let mut cases = 0_u64;
    for source in sources() {
        for on in alphabet(source) {
            let dims = pair_dims(source, on);
            let (issue, input) = base(source, on);
            visit(&dims, issue, input, |issue, input| {
                cases += 1;
                let chosen = select(source, on, issue, input);
                seen.extend(chosen.iter().map(|s| s.row.id));
                let outcome = outcome(&chosen, source, on, issue, input);
                match &outcome {
                    Outcome::Rejected { row, .. } => {
                        seen.insert(*row);
                    }
                    Outcome::Ambiguous(_) => {
                        *ambiguous
                            .entry(format!("{source:?} {} {}", on.id(), label(&outcome)))
                            .or_default() += 1;
                    }
                    Outcome::Row(_)
                    | Outcome::Refused(_)
                    | Outcome::Ignored(_)
                    | Outcome::Reconciliation
                    | Outcome::NotApplicable => {}
                }
                false
            });
        }
    }
    assert!(ambiguous.is_empty(), "{ambiguous:#?}");
    let never: Vec<&str> = TRANSITIONS
        .iter()
        .filter(|r| !seen.contains(&r.id))
        .filter(|r| {
            !r.input
                .iter()
                .all(|k| *k == InputKind::Chained || *k == InputKind::AttemptEnded)
        })
        .map(|r| r.id.id())
        .collect();
    assert!(
        never.is_empty(),
        "rows no case selects: {never:?} ({cases} cases)"
    );
}

/// Sets false the one fact of the input or the issue that `guard` reads, for a guard that the
/// model keeps true in its base views; false when the guard reads facts of the model instead,
/// which its negative case varies ([`guard_reads`]).
#[expect(
    clippy::too_many_lines,
    reason = "one arm per guard that reads one fact"
)]
fn falsify(guard: GuardId, issue: &mut IssueView, input: &mut InputView) -> bool {
    let phase = input
        .step
        .and_then(phase_of)
        .unwrap_or(CyclePhase::Development);
    match guard {
        GuardId::DispatchCurrent => input.dispatch_current = false,
        GuardId::ContextFresh => input.context_fresh = false,
        GuardId::ChecklistItemsAdmitted => input.checklist.declared.push(Declared {
            phase,
            kind: EvidenceKind::Test,
            target_admitted: false,
            checked: true,
        }),
        GuardId::ItemsDueAnswered => {
            issue.items.push(ItemView {
                phase: CyclePhase::Development,
                kind: EvidenceKind::Requirement,
                state: ItemState::Checked,
                checked_at: Some(IssueStep::Build),
                checked_by: Some(super::model::OTHER_AGENT),
            });
            issue.items_due.insert(issue.items.len() - 1);
        }
        GuardId::PhaseItemsChecked => issue.items.push(ItemView {
            phase,
            kind: EvidenceKind::Test,
            state: ItemState::Open,
            checked_at: None,
            checked_by: None,
        }),
        GuardId::RefutationAdmitted => {
            for (at, answer) in &input.checklist.answers {
                if *answer == Answer::Refute {
                    if let Some(item) = issue.items.get_mut(*at) {
                        item.checked_by = Some(AGENT);
                    }
                }
            }
        }
        GuardId::ResultSchemaValid => input.schema_valid = false,
        GuardId::SessionOpen => input.session_open = false,
        GuardId::TaskApproved => issue.readiness.task_approved = false,
        GuardId::PlanApproved => issue.readiness.plan_approved = false,
        GuardId::SpecificationsApproved => issue.readiness.specifications_approved = false,
        GuardId::DependenciesDone => issue.readiness.dependencies_done = false,
        GuardId::LaneFree => issue.readiness.lane_free = false,
        GuardId::InOneLane => issue.readiness.in_one_lane = false,
        GuardId::EntryChecklistComplete => issue.readiness.entry_checklist_complete = false,
        GuardId::NoCheckout => issue.checked_out = true,
        GuardId::IssueBudgetAvailable | GuardId::StepBudgetAvailable => {
            issue.budget_available = false;
        }
        GuardId::SenderHoldsCheckout => input.sender_holds_checkout = false,
        GuardId::CounterReviewerIndependent | GuardId::ReviewerIndependent => {
            input.verifier_independent = false;
        }
        GuardId::LensExpected => input.lens_expected = false,
        GuardId::CheckoutNamesMatch => input.checkout_names_match = false,
        GuardId::ObjectionsRuled => input.objections_ruled = false,
        GuardId::CitedRequirementsListed => input.cited_requirements_listed = false,
        GuardId::ChecksReported => input.reports_every_check = false,
        GuardId::VotePerUnit => input.vote_per_unit = false,
        GuardId::VerdictCommitCurrent => input.verdict_commit_current = false,
        GuardId::VerdictTreeClean => input.verdict_tree_clean = false,
        GuardId::QuestionValid => {
            input.question = input.question.map(|q| QuestionView { valid: false, ..q });
        }
        GuardId::QuestionAboveThreshold => {
            input.question = input.question.map(|q| QuestionView {
                redo_turns_at_threshold: false,
                ..q
            });
        }
        GuardId::TransitionAllowed => input.transition_allowed = false,
        GuardId::SenderHoldsSession => input.sender_holds_session = false,
        GuardId::HandoverValid => input.handover_valid = false,
        GuardId::HandoverWithinBudget => input.handover_within_budget = false,
        GuardId::LateHandoverAllowed => input.late_handover_allowed = false,
        GuardId::OptionKnown => {
            input.option_known = false;
            input.question = input.question.map(|q| QuestionView {
                category: QuestionCategory::RepeatedFailure,
                ..q
            });
        }
        GuardId::NotTerminal
        | GuardId::NotAwaitingExternal
        | GuardId::NoHold
        | GuardId::StepIsCurrent
        | GuardId::NoOpenDispatch
        | GuardId::PathsAtVerifiedHead
        | GuardId::VerifiedHeadNotStale
        | GuardId::VerifiedHeadNotPending
        | GuardId::ActorIsApprover
        | GuardId::NewHead
        | GuardId::QuestionWithinLimit
        | GuardId::ResultHeadIsVerified
        | GuardId::SubjectValid
        | GuardId::QuestionsAnswered
        | GuardId::ProposalMatches
        | GuardId::ChangeApplies
        | GuardId::ChecksGreen
        | GuardId::SessionHoldsCheckout
        | GuardId::SessionHoldsNoCheckout
        | GuardId::ConfigurationChanged => return false,
    }
    true
}

/// Whether `outcome` reports `code`: in a refusal, a rejection, an `input_ignored`, or as the
/// `input_ignored` of G6 for a gate row whose guard failed.
fn reports(outcome: &Outcome, code: &Code) -> bool {
    match outcome {
        Outcome::Refused(codes) | Outcome::Rejected { codes, .. } => codes.contains(code),
        Outcome::Ignored(found) => found == code,
        Outcome::Row(TransitionId::G6) => true,
        Outcome::Row(_)
        | Outcome::Reconciliation
        | Outcome::NotApplicable
        | Outcome::Ambiguous(_) => false,
    }
}

/// The input kinds by which a case of `r` arises: its own, without those that other rows
/// produce; for I12, the inputs of the rows whose failure it takes.
fn kinds_of(r: &Transition) -> Vec<InputKind> {
    let own: Vec<InputKind> = r
        .input
        .iter()
        .copied()
        .filter(|k| {
            !matches!(
                k,
                InputKind::Chained | InputKind::AttemptEnded | InputKind::Refused(_)
            )
        })
        .collect();
    if r.id != TransitionId::I12 {
        return own;
    }
    let limits = crate::state::selectors::Select::Not(SelectorId::AttemptLimitsReached);
    TRANSITIONS
        .iter()
        .filter(|f| f.selectors.contains(&limits))
        .flat_map(|f| f.input.iter().copied())
        .collect()
}

/// The facts a positive case of `r` varies: those of the selection of its pair and those its
/// guards read.
fn case_dims(r: &Transition, source: Source, on: InputKind) -> Vec<Dim> {
    let mut dims: BTreeSet<Dim> = pair_dims(source, on).into_iter().collect();
    for guard in r.resolved_guards(&crate::state::transitions::GuardContext {
        on,
        gate: Some(wayloop_schemas::state::GateKind::Merge),
        failing: None,
        outcome: None,
    }) {
        dims.extend(guard_reads(guard));
    }
    dims.extend([Dim::Items, Dim::Refutes]);
    dims.into_iter().collect()
}

/// A positive case of `r`: a model state in which the model step applies it.
fn positive(r: &Transition) -> Option<(Source, InputKind, IssueView, InputView)> {
    for source in r.from {
        for on in kinds_of(r) {
            let (issue, input) = base(*source, on);
            let mut found = None;
            visit(&case_dims(r, *source, on), issue, input, |issue, input| {
                if decide(*source, on, issue, input) == Outcome::Row(r.id) {
                    found = Some((issue.clone(), input.clone()));
                    return true;
                }
                false
            });
            if let Some((issue, input)) = found {
                return Some((*source, on, issue, input));
            }
        }
    }
    None
}

/// Whether `guard` of `r` has a negative case: a model state of a pair of `r`, which selects
/// `r`, or G6 for a row whose guards G6 evaluates, in which the guard fails and the outcome
/// reports its code. The guard is made to fail by its one fact ([`falsify`]), or by the facts
/// of the model it reads, varied with those of the selection; the other guards may fail too,
/// since a refusal reports every guard of level 2 in one pass.
fn negative(r: &Transition, guard: GuardId) -> bool {
    let code = guard.code();
    let rejected_by_g6 = super::step::REJECTED_BY_G6.contains(&r.id);
    for source in r.from {
        for on in kinds_of(r) {
            let mut dims: BTreeSet<Dim> = pair_dims(*source, on).into_iter().collect();
            dims.extend(guard_reads(guard));
            dims.extend([Dim::Items, Dim::Refutes]);
            let dims: Vec<Dim> = dims.into_iter().collect();
            let (issue, input) = base(*source, on);
            let by_fact = falsify(guard, &mut issue.clone(), &mut input.clone());
            let selected = |i: &IssueView, n: &InputView| match select(*source, on, i, n).as_slice()
            {
                [one] => one.row.id == r.id || (rejected_by_g6 && one.row.id == TransitionId::G6),
                _ => false,
            };
            let fails = |i: &IssueView, n: &InputView| {
                selected(i, n) && !guard.holds(i, n) && reports(&decide(*source, on, i, n), &code)
            };
            let found = visit(&dims, issue, input, |issue, input| {
                if !by_fact {
                    return fails(issue, input);
                }
                if !selected(issue, input) {
                    return false;
                }
                let (mut i, mut n) = (issue.clone(), input.clone());
                falsify(guard, &mut i, &mut n);
                fails(&i, &n)
            });
            if found {
                return true;
            }
        }
    }
    false
}

#[test]
fn each_guard_of_each_row_has_a_positive_and_a_negative_case_that_gives_its_code() {
    // AC1 on the model: each row has a case that applies it, and each of its guards a case,
    // selecting the same row, in which the guard fails and the outcome reports its code (R55).
    let mut no_positive: Vec<&str> = Vec::new();
    let mut no_negative: BTreeSet<String> = BTreeSet::new();
    for r in TRANSITIONS {
        if kinds_of(r).is_empty() {
            continue;
        }
        let Some((source, on, issue, input)) = positive(r) else {
            no_positive.push(r.id.id());
            continue;
        };
        let chosen = select(source, on, &issue, &input);
        let guards = {
            let mut all = failing_guards(chosen[0], source, on, &issue, &input);
            assert!(all.is_empty(), "{}: {all:?}", r.id);
            let at = crate::state::transitions::GuardContext {
                on,
                gate: input.gate.map(|g| g.kind),
                failing: chosen[0].failing,
                outcome: None,
            };
            all = r.resolved_guards(&at);
            all
        };
        for guard in guards {
            if !negative(r, guard) {
                no_negative.insert(format!("{} {}", r.id, guard.id()));
            }
        }
    }
    assert!(
        no_positive.is_empty(),
        "rows without a positive case: {no_positive:?}"
    );
    // The guards that cannot fail in a row that names them, each for its reason:
    // - `not_terminal` in I1 and I2, which take no terminal state: its code,
    //   `transition_not_allowed`, is given to a claim of a terminal issue by the absent pair
    //   (R18, R19), checked below;
    // - `not_awaiting_external` in I1, which takes `open` only;
    // - `items_due_answered` in I6 to I9, which take the results of steps other than `review`,
    //   whose dispatches have no item due (R70);
    // - `counter_reviewer_independent` in I46, which takes a request of `review` only.
    let expected: BTreeSet<String> = [
        "I1 not_terminal",
        "I2 not_terminal",
        "I1 not_awaiting_external",
        "I6 items_due_answered",
        "I7 items_due_answered",
        "I8 items_due_answered",
        "I9 items_due_answered",
        "I46 counter_reviewer_independent",
    ]
    .map(str::to_owned)
    .into();
    assert_eq!(no_negative, expected);
}

#[test]
fn a_claim_of_a_terminal_issue_is_refused_with_the_code_of_not_terminal() {
    for state in [IssueState::Done, IssueState::Superseded] {
        let source = Source::Issue(state);
        let on = InputKind::Input(InputName::ClaimRequested);
        let (issue, input) = base(source, on);
        assert_eq!(
            decide(source, on, &issue, &input),
            Outcome::Refused(vec![GuardId::NotTerminal.code()])
        );
    }
}

#[test]
fn level_one_stops_at_its_first_failure_and_level_two_reports_every_failure_in_order() {
    // R6 on I3: the state check of level 1 (`step_mismatch`) stops the evaluation; the guards
    // of level 2 are reported in one pass, in the order of the column Guard.
    let source = Source::Issue(IssueState::Step(IssueStep::Build));
    let on = InputKind::Input(InputName::StepRequested);
    let (mut issue, mut input) = base(source, on);
    assert_eq!(
        decide(source, on, &issue, &input),
        Outcome::Row(TransitionId::I3)
    );
    input.sender_holds_checkout = false;
    issue
        .holds
        .insert(wayloop_schemas::state::HoldReason::Question);
    issue.budget_available = false;
    assert_eq!(
        decide(source, on, &issue, &input),
        Outcome::Refused(vec![
            GuardId::SenderHoldsCheckout.code(),
            GuardId::NoHold.code(),
            GuardId::StepBudgetAvailable.code(),
        ])
    );
    input.step = Some(IssueStep::Checklist);
    assert_eq!(
        decide(source, on, &issue, &input),
        Outcome::Refused(vec![GuardId::StepIsCurrent.code()])
    );
}

#[test]
fn a_result_that_fails_a_guard_is_rejected_under_i28_or_i29_and_a_stale_one_refused() {
    // R18, R21, R23: the rejection is recorded by the row that the retries select; a result of
    // a dispatch that is not open is refused with `dispatch_stale` only.
    let source = Source::Issue(IssueState::Step(IssueStep::Build));
    let on = InputKind::StepResult(crate::state::transitions::ResultOutcome::Completed);
    let (mut issue, mut input) = base(source, on);
    Dim::Dispatch.set(1, &mut issue, &mut input);
    assert_eq!(
        decide(source, on, &issue, &input),
        Outcome::Row(TransitionId::I9)
    );
    input.schema_valid = false;
    assert_eq!(
        decide(source, on, &issue, &input),
        Outcome::Rejected {
            row: TransitionId::I28,
            codes: vec![GuardId::ResultSchemaValid.code()],
        }
    );
    issue.counters.retries_at_limit = true;
    assert!(matches!(
        decide(source, on, &issue, &input),
        Outcome::Rejected {
            row: TransitionId::I29,
            ..
        }
    ));
    input.dispatch_current = false;
    assert_eq!(
        decide(source, on, &issue, &input),
        Outcome::Refused(vec![GuardId::DispatchCurrent.code()])
    );
}

#[test]
fn a_refuting_result_at_the_limits_keeps_the_guards_of_its_outcome_row() {
    // I52 takes the guards of the row of its outcome; at the limits of R27 that row is I14,
    // replaced by I12, and its guards still apply: a lens without one vote per unit is
    // rejected with `vote_missing`.
    let source = Source::Issue(IssueState::Step(IssueStep::Review));
    let on = InputKind::StepResult(crate::state::transitions::ResultOutcome::Completed);
    let (mut issue, mut input) = base(source, on);
    Dim::Dispatch.set(1, &mut issue, &mut input);
    Dim::Items.set(1, &mut issue, &mut input);
    Dim::Refutes.set(1, &mut issue, &mut input);
    input.last_lens = true;
    input.tally = Some(crate::state::view::Tally::Uncovered);
    issue.counters.attempts_at_limit = true;
    assert_eq!(
        decide(source, on, &issue, &input),
        Outcome::Row(TransitionId::I52)
    );
    input.vote_per_unit = false;
    assert!(matches!(
        decide(source, on, &issue, &input),
        Outcome::Rejected { codes, .. } if codes == vec![GuardId::VotePerUnit.code()]
    ));
}
