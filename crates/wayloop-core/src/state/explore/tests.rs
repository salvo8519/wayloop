//! The tests of task T15 on the model of one issue (SPEC-0002 AC1 on the model, R6, R18, R54,
//! R55; plan rules 4 and 10).

// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{
    AutonomyProfile, CyclePhase, EvidenceKind, GateKind, IssueState, QuestionCategory, RiskTier,
};

use super::model::{
    AGENT, Dim, GATES, PERSON_GATES, base_input, base_issue, condition_reads, guard_reads,
    possible, possible_reads, randomise_unowned, rows_read, selector_reads, visit,
};
use super::step::Extra;
use crate::Code;
use crate::state::checklist::phase_of;
use crate::state::conditions::ConditionId;
use crate::state::guards::GuardId;
use crate::state::profiles::{GateClass, effective_set};
use crate::state::selection::{Outcome, candidates, evaluate, failing_guards, outcome, select};
use crate::state::selectors::{Select, SelectorId};
use crate::state::transitions::{
    ENTERS_A_HOLD, EVALUATED_BY_G6, GatePhase, GuardContext, InputClass, InputKind, ResultInput,
    SessionPhase, Source, TRANSITIONS, Transition, TransitionId,
};
use crate::state::view::{
    Answer, Declared, HeldQuestion, InputView, IssueView, ItemState, ItemView, QuestionView, Tally,
};
use crate::test_support::{SplitMix64, subset};
use wayloop_schemas::event::EventKind;
use wayloop_schemas::event::machine::GateOverride;
use wayloop_schemas::event::values::SortedSet;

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

/// Whether two sources are states of one machine.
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
/// themselves (a refused result, a chained row, the end of an attempt), which the selection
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
            if InputKind::Input(name).class() == Some(InputClass::Observation) {
                push(InputKind::Input(name));
            }
        }
    }
    kinds
}

/// The facts that the selection of the pair `(source, on)` reads, with those that `extra`
/// adds: the clauses of its rows and of the rows that take its refused results (I28, I29),
/// whose dispatch a result cites, and those that [`possible`] reads.
fn pair_dims(source: Source, on: InputKind, extra: &[Dim]) -> Vec<Dim> {
    let mut rows: Vec<&Transition> = candidates(source, on).collect();
    let result = on.class() == Some(InputClass::Result);
    if result {
        for refused in [
            InputKind::Refused(ResultInput::StepResult),
            InputKind::Refused(ResultInput::VerificationResult),
        ] {
            rows.extend(candidates(source, refused));
        }
    }
    let mut dims = rows_read(rows);
    if result {
        dims.insert(Dim::Dispatch);
    }
    dims.extend(possible_reads(source, name_of(on)));
    dims.extend(extra);
    dims.into_iter().collect()
}

/// The base views of the pair `(source, on)`.
fn base(source: Source, on: InputKind) -> (IssueView, InputView) {
    let issue = base_issue(source);
    let input = base_input(name_of(on), source, &issue);
    (issue, input)
}

/// The facts that only the merge gate reads among those of a gate row: the subject guard of
/// `merge` reads the checks at the recorded head (`checks_green`), and G7 its changed paths
/// (`merge_waivable`); no other kind reads them (`subject_guards`, R15).
const MERGE_ONLY: &[Dim] = &[Dim::Heads, Dim::HeadPending, Dim::Checks, Dim::MergeFacts];

/// Visits every model state of the pair `(source, on)` over `dims`, one gate class at a time
/// for a pair whose rows read the gate, without the facts that only the merge gate reads when
/// the class is not a merge; a state that is not [`possible`] is skipped.
fn visit_pair(
    source: Source,
    on: InputKind,
    dims: &[Dim],
    mut each: impl FnMut(&IssueView, &InputView) -> bool,
) -> bool {
    let (issue, input) = base(source, on);
    if !dims.contains(&Dim::Gate) {
        return visit(dims, issue, input, |i, n| {
            possible(source, i, n) && each(i, n)
        });
    }
    for (at, class) in GATES.iter().enumerate() {
        let (mut issue, mut input) = (issue.clone(), input.clone());
        Dim::Gate.set(at, &mut issue, &mut input);
        let dims: Vec<Dim> = dims
            .iter()
            .copied()
            .filter(|d| *d != Dim::Gate)
            .filter(|d| class.kind() == GateKind::Merge || !MERGE_ONLY.contains(d))
            .collect();
        if visit(&dims, issue, input, |i, n| {
            possible(source, i, n) && each(i, n)
        }) {
            return true;
        }
    }
    false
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
        visit(
            &dims,
            issue.clone(),
            InputView::new(name),
            |issue, input| {
                count += 1;
                let holds = |c: ConditionId| c.holds(issue, input);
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
                false
            },
        );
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
    // The enumeration of a pair varies only the facts its clauses read: every other fact, and
    // every field of the views that no fact owns, changed at random, leaves each selector and
    // condition unchanged. The run of a check stays empty, since the enumeration varies
    // `checks` after it (Dim::Run).
    let mut random = SplitMix64(358);
    let names = [
        InputName::PullRequestChecksCompleted,
        InputName::PullRequestSynchronized,
        InputName::StepRequested,
        InputName::StepResult,
        InputName::Approval,
        InputName::Answer,
    ];
    let draw = |random: &mut SplitMix64| -> Vec<usize> {
        Dim::ALL
            .iter()
            .map(|d| random.below(d.size() as u64))
            .collect()
    };
    let build = |random: &mut SplitMix64, source: Source, name: InputName, digits: &[usize]| {
        let mut issue = base_issue(source);
        let mut input = base_input(name, source, &issue);
        randomise_unowned(random, &mut issue, &mut input);
        for (dim, digit) in Dim::ALL.iter().zip(digits) {
            dim.set(*digit, &mut issue, &mut input);
        }
        input.run.clear();
        (issue, input)
    };
    for _ in 0..3_000 {
        let source = Source::Issue(IssueState::ALL[random.below(IssueState::ALL.len() as u64)]);
        let name = names[random.below(names.len() as u64)];
        let digits = draw(&mut random);
        let (issue, input) = build(&mut random, source, name, &digits);
        let mut check =
            |reads: &[Dim], holds: &dyn Fn(&IssueView, &InputView) -> bool, what: &str| {
                let fresh = draw(&mut random);
                let kept: Vec<usize> = Dim::ALL
                    .iter()
                    .zip(digits.iter().zip(&fresh))
                    .map(|(d, (old, new))| if reads.contains(d) { *old } else { *new })
                    .collect();
                let (other_issue, other_input) = build(&mut random, source, name, &kept);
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
            check(&reads, &|i, n| selector.holds(i, n), selector.id());
        }
        for condition in ConditionId::ALL {
            check(
                condition_reads(condition),
                &|i, n| condition.holds(i, n),
                condition.id(),
            );
        }
    }
}

/// Whether R65 accepts the overrides while `ENABLED_AUTONOMY_PROFILES` lists only `supervised`:
/// the only entry of `waived_gates` accepted is `merge` of the tier `small` (the doc comment of
/// `GateOverride`, R52, R65), and an entry of `kept_gates` only tightens. An oracle written from
/// the specification until the validation of R52 lands with T6a, which this test then calls.
fn accepted_by_r65(waived: &[GateOverride]) -> bool {
    waived.iter().all(|entry| {
        entry.kind == GateKind::Merge
            && entry
                .tiers
                .as_ref()
                .is_some_and(|tiers| tiers.items() == [RiskTier::Small])
    })
}

#[test]
fn the_person_gates_of_the_model_are_those_of_every_override_that_r65_accepts() {
    // R60, R65: the distinct effective sets of `supervised` over every pair of lists drawn from
    // the overrides below that R65 accepts are exactly the sets the model enumerates.
    let merge = |tiers: Vec<RiskTier>| GateOverride {
        kind: GateKind::Merge,
        tiers: SortedSet::new(tiers).ok(),
        categories: None,
    };
    let entries = [
        merge(vec![RiskTier::Small]),
        merge(vec![RiskTier::Substantial]),
        merge(vec![RiskTier::Contract, RiskTier::Small]),
        GateOverride {
            kind: GateKind::Question,
            tiers: None,
            categories: SortedSet::new(vec![QuestionCategory::RepeatedFailure]).ok(),
        },
        GateOverride {
            kind: GateKind::Specification,
            tiers: None,
            categories: None,
        },
    ];
    let subsets = 1_u32 << entries.len();
    let mut sets: Vec<BTreeSet<GateClass>> = Vec::new();
    for waived_bits in 0..subsets {
        let waived = subset(&entries, waived_bits);
        if !accepted_by_r65(&waived) {
            continue;
        }
        for kept_bits in 0..subsets {
            let set = effective_set(
                AutonomyProfile::Supervised,
                &waived,
                &subset(&entries, kept_bits),
            );
            if !sets.contains(&set) {
                sets.push(set);
            }
        }
    }
    sets.sort();
    let mut model: Vec<BTreeSet<GateClass>> = PERSON_GATES.to_vec();
    model.sort();
    assert_eq!(sets, model);
}

/// What a case of a pair became, for the summary of the enumeration.
fn label(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Row(id) => id.to_string(),
        Outcome::Refused(codes) => format!("refused:{}", ids(codes)),
        Outcome::Rejected { row, codes } => format!("{row}:{}", ids(codes)),
        Outcome::Ignored(code) => format!("ignored:{}", code.id()),
        Outcome::Reconciliation => "reconciliation".to_owned(),
        Outcome::Unselected => "unselected".to_owned(),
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

/// The decision of the specification that takes an observation that a row names and that no
/// row selects: R32 holds the issue for reconciliation.
fn unselected_reason(on: InputKind, issue: &IssueView, input: &InputView) -> &'static str {
    let about_a_pull_request = matches!(
        input.input,
        InputName::PullRequestOpened
            | InputName::PullRequestSynchronized
            | InputName::PullRequestChecksCompleted
            | InputName::PullRequestClosed
    );
    match on {
        InputKind::Input(_) if about_a_pull_request && issue.pull_request.is_none() => {
            "R32: an observation of a pull request that is not recorded"
        }
        InputKind::Input(InputName::PullRequestReopened) => {
            "R32: a reopen that I26 does not take (field closed_pull_request)"
        }
        InputKind::Input(InputName::PullRequestOpened) => {
            "R32: a pull request opened while one is recorded (observation_inconsistent; #358)"
        }
        InputKind::Input(_)
        | InputKind::StepResult(_)
        | InputKind::Refused(_)
        | InputKind::AnyObservation
        | InputKind::LeaseEnded
        | InputKind::ApprovalState
        | InputKind::WithdrawalTrigger
        | InputKind::AttemptEnded
        | InputKind::HoldsInput
        | InputKind::Chained => "unexplained",
    }
}

/// The reasons of the observations that a row names and that no row selects, by input: each a
/// decision of the specification under R32. A review that no row takes is ignored with
/// `no_effect` ([`IGNORED_WITHOUT_A_ROW`](crate::state::selection::IGNORED_WITHOUT_A_ROW)), and
/// a push at `pull_request` before the pull request is observed is deferred by I55 (#358,
/// decided by the maintainer on 2026-12-17).
const UNSELECTED: &[(&str, &str)] = &[
    (
        "pull_request_checks_completed",
        "R32: an observation of a pull request that is not recorded",
    ),
    (
        "pull_request_closed",
        "R32: an observation of a pull request that is not recorded",
    ),
    (
        "pull_request_opened",
        "R32: a pull request opened while one is recorded (observation_inconsistent; #358)",
    ),
    (
        "pull_request_reopened",
        "R32: a reopen that I26 does not take (field closed_pull_request)",
    ),
    (
        "pull_request_synchronized",
        "R32: an observation of a pull request that is not recorded",
    ),
];

#[test]
#[cfg_attr(debug_assertions, ignore = "full enumeration: uv run just explore")]
fn every_pair_selects_exactly_one_row_one_refusal_or_one_recorded_rejection() {
    // AC1, its selector clause, on the model (E1 of plan rule 10; R6, R18, R32, R55): every
    // model state and input of every pair of source state and input kind gives exactly one
    // outcome; two rows selected is a defect of the table, and every case whose rows select
    // none has a reason of UNSELECTED, a decision of the specification.
    let mut defects: BTreeMap<String, usize> = BTreeMap::new();
    let mut unselected: BTreeMap<(&str, &str), (usize, String)> = BTreeMap::new();
    let mut seen: BTreeSet<TransitionId> = BTreeSet::new();
    for source in sources() {
        for on in alphabet(source) {
            let pair = format!("{source:?} {}", on.id());
            visit_pair(source, on, &pair_dims(source, on, &[]), |issue, input| {
                let chosen = select(source, on, issue, input);
                seen.extend(chosen.iter().map(|s| s.row.id));
                let found = outcome(&chosen, source, on, issue, input);
                // An observation that a row names and that no row selects: R32 holds the issue
                // for reconciliation; each such case has its reason in UNSELECTED. A command or a
                // result in that case is `Unselected`, a defect reported above.
                let named =
                    chosen.is_empty() && candidates(source, on).any(|r| r.input.contains(&on));
                if named && found == Outcome::Reconciliation {
                    let reason = unselected_reason(on, issue, input);
                    let entry = unselected
                        .entry((on.id(), reason))
                        .or_insert_with(|| (0, format!("{pair}: {issue:?} {input:?}")));
                    entry.0 += 1;
                }
                match &found {
                    Outcome::Rejected { row, .. } => {
                        seen.insert(*row);
                    }
                    Outcome::Ambiguous(_) | Outcome::Unselected => {
                        *defects
                            .entry(format!("{pair} {}", label(&found)))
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
    assert!(defects.is_empty(), "{defects:#?}");
    let found: BTreeSet<(&str, &str)> = unselected.keys().copied().collect();
    let expected: BTreeSet<(&str, &str)> = UNSELECTED.iter().copied().collect();
    let summary: Vec<String> = unselected
        .iter()
        .map(|((input, reason), (count, case))| format!("{input}, {reason} ({count}): {case}"))
        .collect();
    assert_eq!(found, expected, "{}", summary.join("\n"));
    let never: Vec<&str> = TRANSITIONS
        .iter()
        .filter(|r| !seen.contains(&r.id))
        .filter(|r| {
            !r.input
                .iter()
                .all(|k| matches!(k, InputKind::Chained | InputKind::AttemptEnded))
        })
        .map(|r| r.id.id())
        .collect();
    assert!(never.is_empty(), "rows no case selects: {never:?}");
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
                checked_by: Some(super::model::OTHER_AGENT),
                checked_at: None,
            });
            issue.items_due.insert(issue.items.len() - 1);
        }
        GuardId::PhaseItemsChecked => issue.items.push(ItemView {
            phase,
            kind: EvidenceKind::Test,
            state: ItemState::Open,
            checked_by: None,
            checked_at: None,
        }),
        GuardId::RefutationAdmitted => {
            for (at, answer) in &input.checklist.answers {
                if *answer == Answer::Refute
                    && let Some(item) = issue.items.get_mut(*at)
                {
                    item.checked_by = Some(AGENT);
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
        GuardId::ChecksExpected => input.names_only_dispatch_checks = false,
        GuardId::VerifiedItemsDue => input.names_only_items_due = false,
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
            input.input = InputName::Answer;
            input.option = None;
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
        | Outcome::Unselected
        | Outcome::NotApplicable
        | Outcome::Ambiguous(_) => false,
    }
}

/// The input kinds by which a case of `r` arises: its own, without those that other rows
/// produce; for I12, the inputs of the rows whose failure it takes.
fn kinds_of(r: &Transition) -> Vec<InputKind> {
    if r.id != TransitionId::I12 {
        return r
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
    }
    let limits = crate::state::selectors::Select::Not(SelectorId::AttemptLimitsReached);
    TRANSITIONS
        .iter()
        .filter(|f| f.selectors.contains(&limits))
        .flat_map(|f| f.input.iter().copied())
        .collect()
}

/// The first model state of a pair of `r`, over the facts of its selection and `extra`, for
/// which `found` gives a value.
fn first_case<T>(
    r: &Transition,
    extra: &[Dim],
    mut found: impl FnMut(Source, InputKind, &IssueView, &InputView) -> Option<T>,
) -> Option<T> {
    for source in r.from {
        for on in kinds_of(r) {
            let mut hit = None;
            visit_pair(*source, on, &pair_dims(*source, on, extra), |i, n| {
                hit = found(*source, on, i, n);
                hit.is_some()
            });
            if hit.is_some() {
                return hit;
            }
        }
    }
    None
}

/// A positive case of `r`: a model state, over the facts of its selection and of its guards,
/// in which the selection applies it.
fn positive(r: &Transition) -> Option<(Source, InputKind, IssueView, InputView)> {
    let at = GuardContext {
        on: InputKind::Chained,
        gate: Some(GateKind::Merge),
        failing: None,
        outcome: None,
    };
    let dims: Vec<Dim> = r
        .resolved_guards(&at)
        .into_iter()
        .flat_map(|g| guard_reads(g).iter().copied())
        .chain([Dim::Items, Dim::Refutes])
        .collect();
    first_case(r, &dims, |source, on, i, n| {
        (evaluate(source, on, i, n) == Outcome::Row(r.id))
            .then(|| (source, on, i.clone(), n.clone()))
    })
}

/// Whether `guard` of `r` has a negative case: a model state of a pair of `r`, which selects
/// `r`, or G6 for a row whose guards G6 evaluates, in which the guard fails and the outcome
/// reports its code. The guard is made to fail by its one fact ([`falsify`]), or by the facts
/// of the model it reads, varied with those of the selection; the other guards may fail too,
/// since a refusal reports every guard of level 2 in one pass.
fn negative(r: &Transition, guard: GuardId) -> bool {
    let code = guard.code();
    let by_g6 = EVALUATED_BY_G6.contains(&r.id);
    let mut extra: Vec<Dim> = guard_reads(guard).to_vec();
    extra.extend([Dim::Items, Dim::Refutes]);
    let selected =
        |source, on, i: &IssueView, n: &InputView| match select(source, on, i, n).as_slice() {
            [one] => one.row.id == r.id || (by_g6 && one.row.id == TransitionId::G6),
            _ => false,
        };
    first_case(r, &extra, |source, on, i, n| {
        let (mut i, mut n) = (i.clone(), n.clone());
        falsify(guard, &mut i, &mut n);
        (selected(source, on, &i, &n)
            && !guard.holds(&i, &n)
            && reports(&evaluate(source, on, &i, &n), &code))
        .then_some(())
    })
    .is_some()
}

#[test]
#[cfg_attr(debug_assertions, ignore = "full enumeration: uv run just explore")]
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
        let chosen = select(source, on, &issue, &input)[0];
        assert_eq!(
            failing_guards(chosen, source, on, &issue, &input),
            Ok(Vec::new())
        );
        let at = GuardContext::of(on, &input, chosen.failing, None);
        for guard in r.resolved_guards(&at) {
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
    // - `not_terminal` in I1, I2 and I56, which take no terminal state: its code,
    //   `transition_not_allowed`, is given to a claim of a terminal issue by the absent pair
    //   (R18, R19), checked below;
    // - `not_awaiting_external` in I1 and I56, which take `open` only;
    // - `items_due_answered` in I6 to I9, which take the results of steps other than `review`,
    //   whose dispatches have no item due (R70);
    // - `counter_reviewer_independent` in I46, which takes a request of `review` only.
    let expected: BTreeSet<String> = [
        "I1 not_terminal",
        "I2 not_terminal",
        "I1 not_awaiting_external",
        "I56 not_terminal",
        "I56 not_awaiting_external",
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
            evaluate(source, on, &issue, &input),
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
        evaluate(source, on, &issue, &input),
        Outcome::Row(TransitionId::I3)
    );
    input.sender_holds_checkout = false;
    issue
        .holds
        .insert(wayloop_schemas::state::HoldReason::Question);
    issue.budget_available = false;
    assert_eq!(
        evaluate(source, on, &issue, &input),
        Outcome::Refused(vec![
            GuardId::SenderHoldsCheckout.code(),
            GuardId::NoHold.code(),
            GuardId::StepBudgetAvailable.code(),
        ])
    );
    input.step = Some(IssueStep::Checklist);
    assert_eq!(
        evaluate(source, on, &issue, &input),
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
        evaluate(source, on, &issue, &input),
        Outcome::Row(TransitionId::I9)
    );
    input.schema_valid = false;
    assert_eq!(
        evaluate(source, on, &issue, &input),
        Outcome::Rejected {
            row: TransitionId::I28,
            codes: vec![GuardId::ResultSchemaValid.code()],
        }
    );
    issue.counters.retries_at_limit = true;
    assert!(matches!(
        evaluate(source, on, &issue, &input),
        Outcome::Rejected {
            row: TransitionId::I29,
            ..
        }
    ));
    input.dispatch_current = false;
    assert_eq!(
        evaluate(source, on, &issue, &input),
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
    input.tally = Some(Tally::Uncovered);
    issue.counters.attempts_at_limit = true;
    assert_eq!(
        evaluate(source, on, &issue, &input),
        Outcome::Row(TransitionId::I52)
    );
    input.vote_per_unit = false;
    assert!(matches!(
        evaluate(source, on, &issue, &input),
        Outcome::Rejected { codes, .. } if codes == vec![GuardId::VotePerUnit.code()]
    ));
}

#[test]
fn an_observation_that_no_row_selects_is_held_for_reconciliation() {
    // R32: an observation of a non-terminal issue that no row takes, even when rows name its
    // input, is held with `reconciliation_required`; it is never an internal defect.
    let source = Source::Issue(IssueState::Step(IssueStep::Build));
    let on = InputKind::Input(InputName::PullRequestClosed);
    let (issue, input) = base(source, on);
    assert!(issue.pull_request.is_none());
    assert!(candidates(source, on).any(|r| r.input.contains(&on)));
    assert_eq!(
        evaluate(source, on, &issue, &input),
        Outcome::Reconciliation
    );
}

#[test]
fn a_review_that_no_row_takes_is_ignored_with_no_effect() {
    // Section Gates and approval states (#358, decided by the maintainer on 2026-12-17): a
    // review that no row takes, `changes_requested` outside `merge` included, is recorded as
    // `input_ignored` with `no_effect`, and the issue proceeds.
    let source = Source::Issue(IssueState::Step(IssueStep::Build));
    let on = InputKind::Input(InputName::PullRequestReviewSubmitted);
    let (mut issue, mut input) = base(source, on);
    Dim::Heads.set(6 + 1, &mut issue, &mut input);
    input.changes_requested = true;
    assert_eq!(input.head, issue.recorded_head());
    assert_eq!(
        evaluate(source, on, &issue, &input),
        Outcome::Ignored(crate::state::guards::RuleId::NoEffect.code())
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one line per field of the views, each with its owner"
)]
fn every_field_of_the_views_has_an_owner_in_the_model() {
    // The rule of the model, checked when it compiles: a field of the views that a selector or a
    // named condition reads is set by a fact (`Dim`), so that the enumeration varies it, or by
    // `randomise_unowned`, so that the test of what a predicate reads changes it; a field that
    // only a guard reads is fixed by the base views and made to fail by `falsify` or the facts
    // of `guard_reads`. The patterns name every field: a field added to a view does not compile
    // until it is given an owner here and in the model.
    let issue = base_issue(Source::Issue(IssueState::Open));
    let input = base_input(
        InputName::PlanObserved,
        Source::Issue(IssueState::Open),
        &issue,
    );
    let IssueView {
        state: _,                       // the source of the pair
        checked_out: _,                 // Dim::CheckedOut
        dispatch_open: _,               // Dim::Dispatch
        holds: _,                       // Dim::Holds
        pull_request: _,                // Dim::Heads, Dim::HeadPending
        verified_head: _,               // Dim::Heads
        changed_paths_at: _,            // Dim::MergeFacts
        checks: _,                      // Dim::Checks
        pull_request_pass_completed: _, // Dim::PassCompleted
        items: _,                       // Dim::Items
        items_due: _,                   // randomise_unowned
        person_gates: _,                // Dim::MergeClass
        tier: _,                        // Dim::MergeClass
        review_skipped_by_tier: _,      // Dim::MergeClass
        security_sensitive_change: _,   // Dim::MergeFacts
        unapproved_rule_waiver: _,      // Dim::MergeFacts
        merge_gate_passed: _,           // Dim::MergeGate
        merge_gate_waived: _,           // Dim::MergeGate
        merge_gate_opened: _,           // Dim::MergeGate
        no_coverage_unit: _,            // Dim::Coverage
        branch_type_outside_policy: _,  // Dim::BranchType
        pending_checks: _,              // the model step (I47)
        closed_pull_request: _,         // the model step (I25), from Dim::Holds
        questions: _,                   // the model step, from Dim::Holds; Extra
        no_unit_acknowledged: _,        // Extra
        status_change_hold: _,          // Extra
        base_moved: _,                  // Extra
        awaited_lane: _,                // the model step (the answer wait)
        counter_review_skipped: _,      // Extra
        counters: _,                    // Dim::Turns, Attempts, Retries, AgentQuestions
        budget_available: _,            // randomise_unowned
        readiness: _,                   // randomise_unowned
    } = issue;
    let InputView {
        input: _,                            // the input of the pair
        external_id_recorded: _,             // Dim::ExternalId
        head: _,                             // Dim::Heads
        run: _,                              // Dim::Run
        run_reports_a_failure: _,            // Dim::RunFails
        step: _,                             // Dim::Step
        agent: _,                            // fixed: the agent of the model
        checklist: _,                        // Dim::Refutes; declarations by falsify
        question: _,                         // randomise_unowned, Dim::Raised, Dim::Gate
        gate: _,                             // Dim::Gate
        gate_resolved: _,                    // the gate machine (`gate_actions`)
        dispatch_current: _,                 // Dim::Dispatch
        context_fresh: _,                    // randomise_unowned
        schema_valid: _,                     // randomise_unowned
        verification_passed: _,              // Dim::VerificationPassed
        reports_every_check: _,              // guard only
        names_only_dispatch_checks: _,       // guard only
        names_only_items_due: _,             // guard only
        same_failure_at_limit: _,            // Dim::Attempts
        checkout_names_match: _,             // guard only
        objections_ruled: _,                 // guard only
        cited_requirements_listed: _,        // guard only
        vote_per_unit: _,                    // guard only
        verdict_commit_current: _,           // guard only
        verdict_tree_clean: _,               // guard only
        last_lens: _,                        // Dim::Lens
        tally: _,                            // Dim::Lens
        session_open: _,                     // randomise_unowned
        sender_holds_checkout: _,            // guard only
        verifier_independent: _,             // randomise_unowned
        lens_expected: _,                    // randomise_unowned
        covered_by_reserve: _,               // Dim::Reserve
        actor_is_approver: _,                // Dim::Approver
        transition_allowed: _,               // guard only
        sender_holds_session: _,             // guard only
        session_holds_checkout: _,           // Dim::SessionCheckout
        handover_carried: _,                 // Dim::Handover
        handover_valid: _,                   // guard only
        handover_within_budget: _,           // guard only
        late_handover_allowed: _,            // guard only
        lease_end_reached: _,                // Dim::LeaseEnd
        inconsistent_with_terminal_state: _, // Dim::Inconsistent
        closes_issue: _,                     // Dim::ClosesIssue
        reopens_closed_pull_request: _,      // Dim::Reopens
        by_pull_request: _,                  // Dim::ByPullRequest
        tier_small: _,                       // Dim::TierSmall
        status_change_unapproved: _,         // Dim::Conflict
        hold: _,                             // Dim::Holds
        lane_overlap: _,                     // Dim::Conflict
        decision_approve: _,                 // Dim::Decision
        changes_requested: _,                // Dim::ChangesRequested
        option: _,                           // Dim::Option
        subject_valid: _,                    // Dim::Subject
        questions_answered: _,               // Dim::Subject
        proposal_matches: _,                 // Dim::Subject
        change_applies: _,                   // Dim::Subject
        configuration_changed: _,            // Dim::Subject
        waiver_conditions_hold: _,           // Dim::Subject
        counter_review_recorded: _,          // Dim::Subject
    } = input;
}

/// The outcome of `on` in `source` from the base views, after `change`.
fn outcome_after(
    source: Source,
    on: InputKind,
    change: impl FnOnce(&mut IssueView, &mut InputView),
) -> Outcome {
    let (issue, input) = views_after(source, on, change);
    evaluate(source, on, &issue, &input)
}

/// The base views of the pair `(source, on)` after `change`.
fn views_after(
    source: Source,
    on: InputKind,
    change: impl FnOnce(&mut IssueView, &mut InputView),
) -> (IssueView, InputView) {
    let (mut issue, mut input) = base(source, on);
    change(&mut issue, &mut input);
    (issue, input)
}

/// The issue state of a step, as a source.
const fn at_step(step: IssueStep) -> Source {
    Source::Issue(IssueState::Step(step))
}

#[test]
fn the_selection_applies_the_precedence_of_the_table() {
    // The paths of `select` that the enumerations cover in a release build, kept in the debug
    // run so that the line coverage of the core does not rest on them (second review of #358,
    // N5). I0 is taken before every other row (R33); I52 before the row of its outcome; I46
    // before I4; G6 before the rows whose guards it evaluates; I12 in place of a failing row at
    // the limits of R27, and with its precedence.
    let checks = InputKind::Input(InputName::PullRequestChecksCompleted);
    let found = outcome_after(at_step(IssueStep::Build), checks, |i, n| {
        Dim::Heads.set(7, i, n);
        n.external_id_recorded = true;
    });
    assert_eq!(found, Outcome::Row(TransitionId::I0));

    let completed = InputKind::StepResult(crate::state::transitions::ResultOutcome::Completed);
    let found = outcome_after(at_step(IssueStep::Build), completed, |i, n| {
        Dim::Dispatch.set(1, i, n);
        Dim::Items.set(1, i, n);
        Dim::Refutes.set(1, i, n);
    });
    assert_eq!(found, Outcome::Row(TransitionId::I52));

    let request = InputKind::Input(InputName::StepRequested);
    let found = outcome_after(at_step(IssueStep::Review), request, |i, _| {
        i.no_coverage_unit = true;
        i.counters.turns_at_limit = true;
        i.changed_paths_at = Some(super::model::H1);
        i.verified_head = Some(super::model::H1);
    });
    assert_eq!(found, Outcome::Row(TransitionId::I46));

    let approval = InputKind::Input(InputName::Approval);
    let found = outcome_after(Source::Gate(GatePhase::Pending), approval, |_, n| {
        n.decision_approve = true;
        n.actor_is_approver = false;
    });
    assert_eq!(found, Outcome::Row(TransitionId::G6));

    let verification = InputKind::Input(InputName::VerificationResult);
    let found = outcome_after(at_step(IssueStep::Verify), verification, |i, n| {
        Dim::Dispatch.set(1, i, n);
        n.head = Some(super::model::H1);
        i.counters.attempts_at_limit = true;
    });
    assert_eq!(found, Outcome::Row(TransitionId::I12));
}

#[test]
fn an_input_that_no_row_selects_follows_its_class() {
    // R18, R21, R32 and the triggers: the paths of `unmatched`.
    let request = InputKind::Input(InputName::StepRequested);
    assert_eq!(
        outcome_after(Source::Issue(IssueState::Open), request, |_, _| {}),
        Outcome::Refused(vec![crate::state::guards::RuleId::PairAbsent.code()])
    );
    let completed = InputKind::StepResult(crate::state::transitions::ResultOutcome::Completed);
    assert_eq!(
        outcome_after(at_step(IssueStep::Verify), completed, |i, n| Dim::Dispatch
            .set(1, i, n)),
        Outcome::Rejected {
            row: TransitionId::I28,
            codes: vec![crate::state::guards::RuleId::ResultKindMismatch.code()],
        }
    );
    assert_eq!(
        outcome_after(at_step(IssueStep::Verify), completed, |_, _| {}),
        Outcome::Refused(vec![GuardId::DispatchCurrent.code()])
    );
    let closed = InputKind::Input(InputName::PullRequestClosed);
    assert_eq!(
        outcome_after(Source::Issue(IssueState::Done), closed, |_, _| {}),
        Outcome::Ignored(crate::state::guards::RuleId::NoEffect.code())
    );
    assert_eq!(
        outcome_after(at_step(IssueStep::Build), InputKind::HoldsInput, |_, _| {}),
        Outcome::NotApplicable
    );
}

#[test]
fn an_observation_that_fails_a_guard_is_ignored_with_its_code() {
    // Section Input classes: a `pull_request_synchronized` at the recorded head fails `new_head`
    // and is recorded as `input_ignored` with `head_unchanged` (I21).
    let sync = InputKind::Input(InputName::PullRequestSynchronized);
    let found = outcome_after(at_step(IssueStep::PullRequest), sync, |i, n| {
        Dim::Dispatch.set(1, i, n);
        Dim::Heads.set(6 + 4 + 1, i, n);
    });
    assert_eq!(found, Outcome::Ignored(GuardId::NewHead.code()));
}

/// The kinds of the events a step records, in order, without the groups the model does not
/// hold.
fn recorded(found: &super::step::Step) -> Vec<&str> {
    found
        .records
        .iter()
        .filter_map(|leaf| leaf.event.as_ref().map(EventKind::id))
        .collect()
}

/// The step of `on` in `source` from the base views after `change`, with the facts of the model
/// that the views do not hold set by `extra`.
fn step_after(
    source: Source,
    on: InputKind,
    change: impl FnOnce(&mut IssueView, &mut InputView),
    extra: impl FnOnce(&mut IssueView),
) -> super::step::Step {
    let (issue, input) = views_after(source, on, change);
    let mut model = super::step::model_of(issue);
    extra(&mut model);
    super::step::step(source, on, &model, &input).expect("a row applies")
}

/// An issue at `pull_request` or `merge` with its pull request at H1, verified at H1, two
/// required checks green, every item confirmed, the merge gate of the tier kept, after its
/// `pull_request` step (I16 and I17 open the merge gate only then; #359, decided by the
/// maintainer on 2026-12-19).
fn green_at(issue: &mut IssueView, input: &mut InputView) {
    issue.pull_request_pass_completed = true;
    Dim::Heads.set(6 + 4 + 1, issue, input);
    Dim::Checks.set(5, issue, input);
    Dim::Items.set(0, issue, input);
}

#[test]
fn a_pull_request_that_closes_its_issue_chains_the_row_of_its_checks() {
    // I15, then the row of the checks (I16) without its own observed event: the issue reaches
    // `merge` with the merge gate opened. The policy lists no required check, so I16 records no
    // checklist event: one per required check, none of an empty list.
    let opened = InputKind::Input(InputName::PullRequestOpened);
    let found = step_after(
        at_step(IssueStep::PullRequest),
        opened,
        |i, n| {
            green_at(i, n);
            // A new pull request has no conclusion at its head: a policy that lists no required
            // check, for which `required_checks_green` holds, lets the checks select a row.
            Dim::Checks.set(0, i, n);
            i.pull_request = None;
            n.closes_issue = true;
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I15);
    assert_eq!(found.state, at_step(IssueStep::Merge));
    assert_eq!(recorded(&found), ["pull_request_opened", "gate_opened",]);
}

#[test]
fn a_pull_request_that_does_not_close_its_issue_is_held_and_chains_nothing() {
    let opened = InputKind::Input(InputName::PullRequestOpened);
    let found = step_after(
        at_step(IssueStep::PullRequest),
        opened,
        |i, n| {
            green_at(i, n);
            i.pull_request = None;
        },
        |_| {},
    );
    assert_eq!(found.state, at_step(IssueStep::PullRequest));
    assert_eq!(
        recorded(&found),
        [
            "pull_request_opened",
            "reconciliation_required",
            "issue_blocked"
        ]
    );
    assert!(
        found
            .model
            .holds
            .contains(&wayloop_schemas::state::HoldReason::ReconciliationRequired)
    );
}

#[test]
fn the_result_of_pull_request_chains_the_checks_or_the_move_of_i39() {
    // I44: at `verified_head` the row of the checks; under `moved_after_verify` the shared move
    // of I39, which records nothing beyond the events of I44.
    let completed = InputKind::StepResult(crate::state::transitions::ResultOutcome::Completed);
    let found = step_after(
        at_step(IssueStep::PullRequest),
        completed,
        |i, n| {
            green_at(i, n);
            Dim::Dispatch.set(1, i, n);
            i.checked_out = true;
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I44);
    assert_eq!(found.state, at_step(IssueStep::Merge));
    assert_eq!(
        recorded(&found),
        [
            "step_completed",
            "checkout_released",
            // The checklist holds a `requirement` item of `review`, not a `command` one: I16
            // defines its `command` items (once per kind; #358, decided by the maintainer on
            // 2026-12-19).
            "checklist_items_defined",
            "checklist_item_checked",
            "checklist_item_confirmed",
            "gate_opened",
        ]
    );
    let moved = step_after(
        at_step(IssueStep::PullRequest),
        completed,
        |i, n| {
            green_at(i, n);
            Dim::Dispatch.set(1, i, n);
            // Recorded H1, heads H1 and H2, verified H2: the pull request moved after `verify`.
            Dim::Heads.set(6 + 16 + 8 + 2, i, n);
        },
        |_| {},
    );
    assert_eq!(moved.state, at_step(IssueStep::Verify));
    assert_eq!(recorded(&moved), ["step_completed"]);
    assert!(moved.model.verified_head.is_none());
}

#[test]
fn a_refutation_that_returns_to_build_at_the_limits_takes_i12() {
    // I52: the step that checked the earliest refuted item is `build`; at the limits of R27, I12
    // instead: the events of I52 up to `attempt_failed`, then the question `repeated_failure`.
    let completed = InputKind::StepResult(crate::state::transitions::ResultOutcome::Completed);
    let found = step_after(
        at_step(IssueStep::Review),
        completed,
        |i, n| {
            Dim::Dispatch.set(1, i, n);
            Dim::Items.set(0, i, n);
            n.checklist.answers = vec![(1, Answer::Refute)];
            i.counters.attempts_at_limit = true;
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I12);
    assert_eq!(found.state, at_step(IssueStep::Build));
    assert_eq!(
        recorded(&found),
        [
            "executor_call_recorded",
            "ruling_recorded",
            "step_completed",
            "attempt_failed",
            "gate_opened",
            "issue_blocked",
        ]
    );
    assert!(
        found
            .model
            .holds
            .contains(&wayloop_schemas::state::HoldReason::Question)
    );
    // R71: the `development` item refuted and the `review` item of the later phase reopened;
    // the `analysis_and_planning` item, of an earlier phase, kept.
    assert_eq!(
        item_states(&found),
        [ItemState::Confirmed, ItemState::Open, ItemState::Open]
    );
}

/// The states of the items of the checklist after a step.
fn item_states(found: &super::step::Step) -> Vec<ItemState> {
    found.model.items.iter().map(|i| i.state).collect()
}

/// The step of a result of a lens at `review` that refutes the item at `at`, every item of the
/// model confirmed, after `extra`.
fn refuted_at_review(at: usize, extra: impl FnOnce(&mut IssueView)) -> super::step::Step {
    let completed = InputKind::StepResult(crate::state::transitions::ResultOutcome::Completed);
    step_after(
        at_step(IssueStep::Review),
        completed,
        |i, n| {
            Dim::Dispatch.set(1, i, n);
            Dim::Heads.set(6 + 4 + 1, i, n);
            Dim::Items.set(0, i, n);
            n.checklist.answers = vec![(at, Answer::Refute)];
        },
        extra,
    )
}

#[test]
fn a_refutation_of_an_item_of_checklist_returns_there_and_reopens_the_later_items() {
    // AC101: at `review`, the lens refutes C6, an `analysis_and_planning` item checked at
    // `checklist`: the issue is at `checklist`, `verified_head` cleared, C6 and every
    // `development` and `review` item reopened, no attempt counted, the dispatch closed.
    let found = refuted_at_review(0, |_| {});
    assert_eq!(found.row, TransitionId::I52);
    assert_eq!(found.state, at_step(IssueStep::Checklist));
    assert_eq!(
        recorded(&found),
        [
            "executor_call_recorded",
            "ruling_recorded",
            "step_completed"
        ]
    );
    assert_eq!(
        item_states(&found),
        [ItemState::Open, ItemState::Open, ItemState::Open]
    );
    assert!(found.model.verified_head.is_none());
    assert!(!found.model.dispatch_open);
}

#[test]
fn a_claim_after_the_base_moved_resumes_at_build() {
    // I2 and R91: an issue released without a pull request at `verify`, whose base moved, is
    // claimed again at `build`, `verified_head` cleared and the items of `development` and
    // `review` reopened; without the move it stays where it was.
    let claim = InputKind::Input(InputName::ClaimRequested);
    let resumed = |moved: bool| {
        step_after(
            at_step(IssueStep::Verify),
            claim,
            |i, n| {
                // No pull request, `verified_head` at H1.
                Dim::Heads.set(3, i, n);
                Dim::Items.set(0, i, n);
            },
            |m| m.base_moved = moved,
        )
    };
    let found = resumed(true);
    assert_eq!(found.row, TransitionId::I2);
    assert_eq!(found.state, at_step(IssueStep::Build));
    // The task to `implementing` if `approved`: the artifact transitions of R43, a group the
    // model does not hold.
    assert_eq!(recorded(&found), ["checkout_acquired"]);
    assert!(found.model.verified_head.is_none());
    assert!(found.model.checked_out);
    assert!(!found.model.base_moved);
    assert_eq!(
        item_states(&found),
        [ItemState::Confirmed, ItemState::Open, ItemState::Open]
    );
    let kept = resumed(false);
    assert_eq!(kept.state, at_step(IssueStep::Verify));
    assert!(kept.model.verified_head.is_some());
}

#[test]
fn a_new_head_at_verified_head_returns_to_pull_request_and_chains_its_checks() {
    // I22 at `pull_request`, no dispatch: the head `verify` passed is published. The head
    // recorded, `head_pending` false, `checks` set for it as `seen_checks` says (empty: a policy
    // with no required check here), then I16 selected by those checks: `merge`, gate opened.
    let sync = InputKind::Input(InputName::PullRequestSynchronized);
    let found = step_after(
        at_step(IssueStep::PullRequest),
        sync,
        |i, n| {
            // Recorded H1, heads {H1}, verified H2, the push at H2.
            Dim::Heads.set(6 + 8 + 2, i, n);
            Dim::Checks.set(0, i, n);
            Dim::Items.set(2, i, n);
            // After the `pull_request` step (#359).
            i.pull_request_pass_completed = true;
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I22);
    assert_eq!(found.state, at_step(IssueStep::Merge));
    assert_eq!(
        recorded(&found),
        ["pull_request_synchronized", "gate_opened"]
    );
    let pr = found.model.pull_request.as_ref().unwrap();
    assert_eq!(pr.head, super::model::H2);
    assert!(pr.heads.contains(&super::model::H1) && !pr.head_pending);
}

#[test]
fn a_reopened_pull_request_is_restored_and_its_checks_decide() {
    // I26 at `pull_request`, held with `pull_request_closed`: the pull request kept by I25 is
    // restored at its head, the hold removed, the state `pull_request`, then the row of the
    // checks (I16: `merge`, gate opened), and `issue_unblocked` last.
    let reopened = InputKind::Input(InputName::PullRequestReopened);
    let found = step_after(
        at_step(IssueStep::PullRequest),
        reopened,
        |i, n| {
            green_at(i, n);
            Dim::Items.set(2, i, n);
            Dim::Holds.set(2, i, n);
            Dim::Reopens.set(1, i, n);
            i.pull_request = None;
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I26);
    assert_eq!(found.state, at_step(IssueStep::Merge));
    assert_eq!(
        recorded(&found),
        [
            "pull_request_reopened",
            "checklist_items_defined",
            "checklist_item_checked",
            "checklist_item_confirmed",
            "gate_opened",
            "hold_removed",
            "issue_unblocked",
        ]
    );
    assert!(found.model.holds.is_empty() && found.model.closed_pull_request.is_none());
    assert_eq!(found.model.recorded_head(), Some(super::model::H1));
}

#[test]
fn the_answer_to_the_question_of_i46_moves_the_issue_to_pull_request() {
    // I32 and R49: the last hold, the question of I46, removed by its answer: `step_completed` of
    // `review`, the issue at `pull_request` with `pull_request_pass_completed` cleared, then
    // `issue_unblocked`.
    let answer = InputKind::HoldsInput;
    let found = step_after(
        at_step(IssueStep::Review),
        answer,
        |i, n| {
            Dim::Heads.set(6 + 4 + 1, i, n);
            Dim::Holds.set(1, i, n);
            i.pull_request_pass_completed = true;
            answer_the(QuestionCategory::NeedsValidation, n);
        },
        |m| {
            pending_question(m, true);
        },
    );
    assert_eq!(found.row, TransitionId::I32);
    assert_eq!(found.state, at_step(IssueStep::PullRequest));
    assert_eq!(
        recorded(&found),
        ["step_completed", "hold_removed", "issue_unblocked"]
    );
    assert!(found.model.holds.is_empty());
    assert!(!found.model.pull_request_pass_completed);
}

#[test]
fn small_changes_at_verified_head_skip_review_and_move_with_the_head() {
    // I48: the tier with the observed paths is `small`: `pull_request`, the changed paths
    // recorded at that head, `pull_request_pass_completed` cleared; while the question of I46
    // is pending it is withdrawn with its hold, and `issue_unblocked` comes last. When the pull
    // request moved after `verify`, the move of I39 at once leaves the issue at `verify`.
    let changes = InputKind::Input(InputName::BranchChangesObserved);
    let at = |heads: usize, pending: bool| {
        step_after(
            at_step(IssueStep::Review),
            changes,
            |i, n| {
                Dim::Heads.set(heads, i, n);
                Dim::TierSmall.set(1, i, n);
                i.pull_request_pass_completed = true;
                if pending {
                    Dim::Holds.set(1, i, n);
                }
            },
            |m| {
                pending_question(m, pending);
            },
        )
    };
    let found = at(6 + 4 + 1, true);
    assert_eq!(found.row, TransitionId::I48);
    assert_eq!(found.state, at_step(IssueStep::PullRequest));
    assert_eq!(
        recorded(&found),
        [
            "branch_changes_observed",
            "step_completed",
            "gate_withdrawn",
            "hold_removed",
            "issue_unblocked",
        ]
    );
    assert_eq!(found.model.changed_paths_at, Some(super::model::H1));
    assert!(found.model.holds.is_empty());
    assert!(!found.model.pull_request_pass_completed);
    // Recorded H1, heads {H1, H2}, verified H2, the observation at H2.
    let moved = at(6 + 16 + 8 + 2, false);
    assert_eq!(moved.row, TransitionId::I48);
    assert_eq!(moved.state, at_step(IssueStep::Verify));
    assert_eq!(
        recorded(&moved),
        ["branch_changes_observed", "step_completed"]
    );
    assert!(moved.model.verified_head.is_none());
}

#[test]
fn a_closed_pull_request_withdraws_a_pending_or_an_approved_merge_gate() {
    // I25 (#358, decided by the maintainer on 2026-12-18; R16 and R36, reading confirmed by the
    // orchestrator on 2026-12-24): the pull request cleared and kept, the hold
    // `pull_request_closed`, the checkout released; `gate_withdrawn` only at `merge` with the
    // merge gate pending (1) or approved (2), which it clears, and none for a waived gate (3),
    // which it keeps, or for no gate (0), which a withdrawal left (review of #515).
    use wayloop_schemas::state::HoldReason;
    let closed = InputKind::Input(InputName::PullRequestClosed);
    // Without a checkout, no `checkout_released`.
    let cases = [
        (IssueStep::Merge, 1, true, true),
        (IssueStep::Merge, 2, true, true),
        (IssueStep::Merge, 3, false, true),
        (IssueStep::Merge, 0, false, true),
        (IssueStep::PullRequest, 0, false, true),
        (IssueStep::PullRequest, 0, false, false),
    ];
    for (step, gate, withdrawn, checked_out) in cases {
        let found = step_after(
            at_step(step),
            closed,
            |i, n| {
                Dim::Heads.set(6 + 4 + 1, i, n);
                Dim::MergeGate.set(gate, i, n);
                i.checked_out = checked_out;
            },
            |_| {},
        );
        assert_eq!(found.row, TransitionId::I25);
        assert_eq!(found.state, at_step(step));
        let mut expected = vec!["pull_request_closed"];
        if withdrawn {
            expected.push("gate_withdrawn");
        }
        if checked_out {
            expected.push("checkout_released");
        }
        expected.push("issue_blocked");
        assert_eq!(recorded(&found), expected);
        let v = &found.model;
        assert!(v.pull_request.is_none() && !v.checked_out);
        assert!(v.holds.contains(&HoldReason::PullRequestClosed));
        assert!(found.model.closed_pull_request.is_some());
        assert_eq!(v.merge_gate_waived, gate == 3, "{gate}");
        assert_eq!(v.merge_gate_passed, gate == 3, "{gate}");
        assert!(!v.merge_gate_opened, "{gate}");
    }
}

#[test]
fn a_rejection_at_merge_records_the_review_only_when_it_is_the_input() {
    // I19: an approval that rejects the merge gate, or a review with `changes_requested` at the
    // recorded head: `build`; `pull_request_review_submitted` only for the review.
    let approval = InputKind::Input(InputName::Approval);
    let review = InputKind::Input(InputName::PullRequestReviewSubmitted);
    for (on, first) in [
        (approval, None),
        (review, Some("pull_request_review_submitted")),
    ] {
        let found = step_after(
            at_step(IssueStep::Merge),
            on,
            |i, n| {
                Dim::Heads.set(6 + 4 + 1, i, n);
                n.changes_requested = true;
            },
            |_| {},
        );
        assert_eq!(found.row, TransitionId::I19);
        assert_eq!(found.state, at_step(IssueStep::Build));
        let mut expected: Vec<&str> = first.into_iter().collect();
        expected.extend(["approval_recorded", "gate_resolved", "attempt_failed"]);
        assert_eq!(recorded(&found), expected);
    }
}

#[test]
fn a_failed_required_check_withdraws_the_gate_only_at_merge() {
    // I20: a required check failed at the recorded head, which the run reports (R27, decided by
    // the maintainer on 2026-12-24): `build`, `head_pending`; `gate_withdrawn` only at `merge`.
    let run = InputKind::Input(InputName::PullRequestChecksCompleted);
    for (step, withdrawn) in [(IssueStep::Merge, true), (IssueStep::PullRequest, false)] {
        let found = step_after(
            at_step(step),
            run,
            |i, n| {
                Dim::Heads.set(6 + 4 + 1, i, n);
                // `success` and `failure`, held after a run that reports the failure.
                Dim::Checks.set(6, i, n);
                Dim::RunFails.set(1, i, n);
                // The merge gate pending, opened by I16.
                Dim::MergeGate.set(1, i, n);
            },
            |_| {},
        );
        assert_eq!(found.row, TransitionId::I20, "{step:?}");
        assert_eq!(found.state, at_step(IssueStep::Build));
        let mut expected = vec!["pull_request_checks_completed"];
        if withdrawn {
            expected.push("gate_withdrawn");
        }
        expected.push("attempt_failed");
        assert_eq!(recorded(&found), expected);
        assert!(found.model.pull_request.as_ref().unwrap().head_pending);
    }
}

#[test]
fn an_observation_at_a_stale_head_is_ignored_and_a_run_kept() {
    // I23: at a head of `heads` other than the recorded head, a check run records its event
    // and `input_ignored`, its conclusions kept in `seen_checks` at that head; a review records
    // `input_ignored` only.
    use wayloop_schemas::event::kinds::CheckConclusion as K;
    let run = InputKind::Input(InputName::PullRequestChecksCompleted);
    let review = InputKind::Input(InputName::PullRequestReviewSubmitted);
    for (on, first) in [(run, Some("pull_request_checks_completed")), (review, None)] {
        let found = step_after(
            at_step(IssueStep::Build),
            on,
            |i, n| {
                // Recorded H1, heads {H1, H2}, the input at H2.
                Dim::Heads.set(6 + 16 + 2, i, n);
                Dim::Checks.set(5, i, n);
                n.set_run(vec![Some(K::Failure), None]);
            },
            |_| {},
        );
        assert_eq!(found.row, TransitionId::I23);
        let mut expected: Vec<&str> = first.into_iter().collect();
        expected.push("input_ignored");
        assert_eq!(recorded(&found), expected);
        let kept = found
            .model
            .pull_request
            .as_ref()
            .and_then(|pr| pr.seen_checks.get(&super::model::H2));
        assert_eq!(kept.is_some(), on == run);
    }
}

#[test]
fn a_merge_without_approval_ends_the_issue_with_its_reconciliation() {
    // I24 from `pull_request`: `done`, holds cleared, the checkout released since it is held,
    // `gate_bypassed`, `reconciliation_required`; no pending gate, so no `gate_withdrawn`.
    let merged = InputKind::Input(InputName::PullRequestMerged);
    let found = step_after(
        at_step(IssueStep::PullRequest),
        merged,
        |i, n| {
            Dim::Heads.set(6 + 4 + 1, i, n);
            i.checked_out = true;
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I24);
    assert_eq!(found.state, Source::Issue(IssueState::Done));
    assert_eq!(
        recorded(&found),
        [
            "pull_request_merged",
            "issue_done",
            "gate_bypassed",
            "checkout_released",
            "reconciliation_required",
            "artifact_status_changed",
            "coverage_stale",
            "issue_base_moved",
        ]
    );
    assert!(!found.model.checked_out && found.model.holds.is_empty());
}

#[test]
fn a_superseded_issue_withdraws_its_pending_gates() {
    // I34: `superseded`, the checkout released since it is held, `gate_withdrawn` for the
    // pending question; without a checkout or a pending gate, neither.
    let change = InputKind::Input(InputName::StatusChangeRequested);
    for held in [true, false] {
        let found = step_after(
            at_step(IssueStep::Build),
            change,
            |i, n| {
                if held {
                    Dim::Holds.set(1, i, n);
                    i.checked_out = true;
                }
            },
            |_| {},
        );
        assert_eq!(found.row, TransitionId::I34);
        assert_eq!(found.state, Source::Issue(IssueState::Superseded));
        let expected: &[&str] = if held {
            &["issue_superseded", "checkout_released", "gate_withdrawn"]
        } else {
            &["issue_superseded"]
        };
        assert_eq!(recorded(&found), expected);
    }
}

#[test]
fn a_green_run_without_required_checks_opens_the_merge_gate_with_no_checklist_event() {
    // I16 under a policy that lists no required check: `required_checks_green` holds, the merge
    // gate opens, and the checklist events, one per required check, are none.
    let run = InputKind::Input(InputName::PullRequestChecksCompleted);
    let found = step_after(
        at_step(IssueStep::PullRequest),
        run,
        |i, n| {
            green_at(i, n);
            Dim::Checks.set(0, i, n);
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I16);
    assert_eq!(found.state, at_step(IssueStep::Merge));
    assert_eq!(
        recorded(&found),
        ["pull_request_checks_completed", "gate_opened"]
    );
}

#[test]
fn a_reopen_at_a_new_head_records_the_checks_of_one_row_only() {
    // I26 (#358, decided by the maintainer on 2026-12-18): the reopen at the head `verify`
    // passed selects I22, which chains I54 for an item not confirmed; I26 chains no second row
    // of the checks, so `reconciliation_required` is recorded once.
    use wayloop_schemas::state::HoldReason;
    let reopened = InputKind::Input(InputName::PullRequestReopened);
    let found = step_after(
        at_step(IssueStep::PullRequest),
        reopened,
        |i, n| {
            Dim::Checks.set(0, i, n);
            Dim::Items.set(1, i, n);
            Dim::Holds.set(2, i, n);
            Dim::Reopens.set(1, i, n);
            i.pull_request = None;
            i.verified_head = Some(super::model::H2);
            n.head = Some(super::model::H2);
            i.pull_request_pass_completed = true;
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I26);
    let rows: Vec<TransitionId> = found.applied.iter().map(|a| a.row.id).collect();
    assert_eq!(
        rows,
        [TransitionId::I26, TransitionId::I22, TransitionId::I54]
    );
    assert_eq!(found.state, at_step(IssueStep::PullRequest));
    assert_eq!(
        recorded(&found),
        [
            "pull_request_reopened",
            "reconciliation_required",
            "issue_blocked",
            "hold_removed"
        ]
    );
    assert_eq!(
        found.model.holds,
        BTreeSet::from([HoldReason::ReconciliationRequired])
    );
}

#[test]
fn the_derived_items_of_review_are_defined_at_the_first_row_only() {
    // I13 at the last lens, every unit covered (section Checklists, Later passes; #358, decided
    // by the maintainer on 2026-12-18): with no item of the phase `review` the items are
    // defined, checked and confirmed; with one already, checked and confirmed only.
    let completed = InputKind::StepResult(crate::state::transitions::ResultOutcome::Completed);
    let at = |items: usize| {
        step_after(
            at_step(IssueStep::Review),
            completed,
            |i, n| {
                Dim::Dispatch.set(1, i, n);
                Dim::Heads.set(6 + 4 + 1, i, n);
                Dim::Items.set(items, i, n);
                // The last lens, the tally `covered`.
                Dim::Lens.set(3, i, n);
            },
            |_| {},
        )
    };
    let first = at(2);
    assert_eq!(first.row, TransitionId::I13);
    assert_eq!(first.state, at_step(IssueStep::PullRequest));
    assert_eq!(
        recorded(&first),
        [
            "executor_call_recorded",
            "ruling_recorded",
            "coverage_verdict",
            "checklist_items_defined",
            "checklist_item_checked",
            "checklist_item_confirmed",
            "step_completed",
        ]
    );
    assert!(crate::state::checklist::review_items_defined(
        &first.model,
        EvidenceKind::Requirement
    ));
    let later = at(0);
    assert_eq!(
        recorded(&later),
        [
            "executor_call_recorded",
            "ruling_recorded",
            "coverage_verdict",
            "checklist_item_checked",
            "checklist_item_confirmed",
            "step_completed",
        ]
    );
}

#[test]
fn a_conflict_of_changed_paths_enters_the_hold_of_each_rule() {
    // I53 (#358, decided by the maintainer on 2026-12-18): after the row the observation
    // selects without its conflict (I50 at `build`), R79 enters `reconciliation_required`, R85
    // the question `lane_overlap`, both when both hold, `issue_blocked` once; a waived question
    // records `gate_waived` and enters no hold.
    use wayloop_schemas::state::HoldReason;
    let changes = InputKind::Input(InputName::BranchChangesObserved);
    let case = |conflict: usize, waived: bool| {
        step_after(
            at_step(IssueStep::Build),
            changes,
            |i, n| {
                // No pull request, the observation at H1.
                Dim::Heads.set(1, i, n);
                Dim::Conflict.set(conflict, i, n);
                if waived {
                    i.person_gates
                        .remove(&GateClass::Question(QuestionCategory::LaneOverlap));
                }
            },
            |_| {},
        )
    };
    let cases: [(usize, bool, &[&str], &[HoldReason]); 4] = [
        (
            1,
            false,
            &[
                "branch_changes_observed",
                "reconciliation_required",
                "issue_blocked",
            ],
            &[HoldReason::ReconciliationRequired],
        ),
        (
            2,
            false,
            &["branch_changes_observed", "gate_opened", "issue_blocked"],
            &[HoldReason::Question],
        ),
        (
            3,
            false,
            &[
                "branch_changes_observed",
                "reconciliation_required",
                "gate_opened",
                "issue_blocked",
            ],
            &[HoldReason::Question, HoldReason::ReconciliationRequired],
        ),
        (2, true, &["branch_changes_observed", "gate_waived"], &[]),
    ];
    for (conflict, waived, events, holds) in cases {
        let found = case(conflict, waived);
        assert_eq!(found.row, TransitionId::I53, "{conflict} {waived}");
        let rows: Vec<TransitionId> = found.applied.iter().map(|a| a.row.id).collect();
        assert_eq!(rows, [TransitionId::I53, TransitionId::I50]);
        assert_eq!(recorded(&found), events, "{conflict} {waived}");
        let expected: BTreeSet<HoldReason> = holds.iter().copied().collect();
        assert_eq!(found.model.holds, expected, "{conflict} {waived}");
    }
}

#[test]
fn a_waived_overlap_after_the_last_hold_removed_records_issue_unblocked_last() {
    // I53 and R31: at `build`, held only with `reconciliation_required` for an unapproved status
    // change; an observation of a waived lane overlap selects I53, which chains I50: I50 removes
    // the hold, the waived question enters none, so `issue_unblocked` is recorded, last.
    use wayloop_schemas::state::HoldReason;
    let changes = InputKind::Input(InputName::BranchChangesObserved);
    let found = step_after(
        at_step(IssueStep::Build),
        changes,
        |i, n| {
            Dim::Heads.set(1, i, n);
            Dim::Conflict.set(2, i, n);
            i.holds = BTreeSet::from([HoldReason::ReconciliationRequired]);
            i.person_gates
                .remove(&GateClass::Question(QuestionCategory::LaneOverlap));
        },
        |m| m.status_change_hold = true,
    );
    assert_eq!(found.row, TransitionId::I53);
    assert_eq!(
        recorded(&found),
        [
            "branch_changes_observed",
            "gate_waived",
            "hold_removed",
            "issue_unblocked"
        ]
    );
    assert!(found.model.holds.is_empty());
}

#[test]
fn the_move_of_r49_after_an_answer_is_followed_by_the_shared_move_of_i39() {
    // I32 declares the shared move of I39 (#358, decided by the maintainer on 2026-12-18): the
    // answer to the question of I46 moves the issue to `pull_request`; the pull request moved
    // after `verify`, so the move of I39 takes it to `verify`, recording nothing of its own.
    let answer = InputKind::HoldsInput;
    let found = step_after(
        at_step(IssueStep::Review),
        answer,
        |i, n| {
            // Recorded H1, heads {H1, H2}, verified H2.
            Dim::Heads.set(6 + 16 + 8, i, n);
            Dim::Holds.set(1, i, n);
            answer_the(QuestionCategory::NeedsValidation, n);
        },
        |m| {
            pending_question(m, true);
        },
    );
    assert_eq!(found.row, TransitionId::I32);
    let rows: Vec<(TransitionId, Option<TransitionId>)> =
        found.applied.iter().map(|a| (a.row.id, a.by)).collect();
    assert_eq!(
        rows,
        [
            (TransitionId::I32, None),
            (TransitionId::I39, Some(TransitionId::I32))
        ]
    );
    assert_eq!(found.state, at_step(IssueStep::Verify));
    assert_eq!(
        recorded(&found),
        ["step_completed", "hold_removed", "issue_unblocked"]
    );
}

#[test]
fn a_return_to_build_or_to_verify_starts_a_later_pass() {
    // Section Checklists, Later passes: a failed verification returns to `build` (I11) and
    // reopens the items of `development` and `review`; a move out of `review` to `verify`
    // without an attempt (I43) sets the items that `verify` confirms back to `checked` and
    // reopens those of `review`. The item of `analysis_and_planning` keeps its confirmation.
    let verification = InputKind::Input(InputName::VerificationResult);
    let failed = step_after(
        at_step(IssueStep::Verify),
        verification,
        |i, n| {
            Dim::Dispatch.set(1, i, n);
            // No pull request, the result at H1.
            Dim::Heads.set(1, i, n);
            Dim::Items.set(0, i, n);
        },
        |_| {},
    );
    assert_eq!(failed.row, TransitionId::I11);
    assert_eq!(failed.state, at_step(IssueStep::Build));
    assert_eq!(
        item_states(&failed),
        [ItemState::Confirmed, ItemState::Open, ItemState::Open]
    );
    let changes = InputKind::Input(InputName::BranchChangesObserved);
    let left = step_after(
        at_step(IssueStep::Review),
        changes,
        |i, n| {
            Dim::Heads.set(6 + 4 + 2, i, n);
            Dim::Items.set(0, i, n);
        },
        |_| {},
    );
    assert_eq!(left.row, TransitionId::I43);
    assert_eq!(
        item_states(&left),
        [ItemState::Confirmed, ItemState::Checked, ItemState::Open]
    );
}

#[test]
fn an_input_of_the_table_holds_removes_the_hold_it_names() {
    // I32 (#358, review of the step of the effects, 2026-12-19): with a question and a closed
    // pull request held, an `unblock_requested` naming `pull_request_closed` removes that hold
    // only, with its target `build` and `closed_pull_request` dropped; the question remains,
    // so nothing is unblocked.
    use wayloop_schemas::state::HoldReason;
    let found = step_after(
        at_step(IssueStep::Review),
        InputKind::HoldsInput,
        |i, n| {
            Dim::Heads.set(6 + 4 + 1, i, n);
            i.pull_request = None;
            i.holds = BTreeSet::from([HoldReason::Question, HoldReason::PullRequestClosed]);
            n.hold = Some(HoldReason::PullRequestClosed);
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I32);
    assert_eq!(found.state, at_step(IssueStep::Build));
    assert_eq!(recorded(&found), ["hold_removed"]);
    assert_eq!(found.model.holds, BTreeSet::from([HoldReason::Question]));
    assert!(found.model.closed_pull_request.is_none());
}

#[test]
fn a_move_out_of_review_withdraws_the_question_of_i46_only_while_it_is_pending() {
    // I43, I48: the question that the task has no coverage unit is withdrawn with `review_left`
    // and its hold removed only while it is pending.
    let changes = InputKind::Input(InputName::BranchChangesObserved);
    for pending in [false, true] {
        let found = step_after(
            at_step(IssueStep::Review),
            changes,
            |i, n| {
                Dim::Heads.set(6 + 4 + 2, i, n);
                if pending {
                    i.holds.insert(wayloop_schemas::state::HoldReason::Question);
                }
            },
            |m| {
                pending_question(m, pending);
            },
        );
        assert_eq!(found.row, TransitionId::I43);
        assert_eq!(found.state, at_step(IssueStep::Verify));
        let expected: &[&str] = if pending {
            &[
                "branch_changes_observed",
                "gate_withdrawn",
                "hold_removed",
                "issue_unblocked",
            ]
        } else {
            &["branch_changes_observed"]
        };
        assert_eq!(recorded(&found), expected);
        assert!(found.model.holds.is_empty());
    }
}

/// The facts that the enumeration of the step varies beyond those of the selection, so that a
/// guard that the base views leave false holds in some state, every row is stepped and every
/// clause of the columns To and Recorded is seen both ways: the checkout of the session at its
/// end (S2, I30), the dispatch an expired lease closes and the limits it reaches (I31, I12), the
/// changed paths at `verified_head` for a request of `review` (I3, I46), the items a result
/// refutes (I52), the holds that an observation of changed paths removes (I43, I48, I50 under
/// I53), the tier and the changed paths under which `verify` skips `review` (I10), and a pull
/// request that does not close its issue (I15), and the category of a question that R83 counts
/// or not (I27).
fn step_reads(on: InputKind) -> &'static [Dim] {
    [
        (
            InputName::SessionEndRequested,
            &[Dim::SessionCheckout, Dim::Dispatch, Dim::Attempts][..],
        ),
        (InputName::StepRequested, &[Dim::MergeFacts, Dim::Heads]),
        (InputName::StepResult, &[Dim::Items, Dim::Raised]),
        (InputName::BranchChangesObserved, &[Dim::Holds]),
        (
            InputName::VerificationResult,
            &[Dim::MergeClass, Dim::MergeFacts, Dim::Items],
        ),
        (InputName::PullRequestOpened, &[Dim::ClosesIssue]),
    ]
    .into_iter()
    .find_map(|(name, dims)| (name == name_of(on)).then_some(dims))
    .unwrap_or_default()
}

#[test]
#[cfg_attr(debug_assertions, ignore = "full enumeration: uv run just explore")]
fn every_row_lands_in_its_to_and_records_its_recorded_in_order_on_every_model_state() {
    // On every model state of every pair, with the facts of the model that the views do not
    // hold false and then true, every row the step applies (the row of the input, a row it
    // chains, I12 in place of its failing row, the shared move of I39): its state after is in
    // its column To; every event it records is in its column Recorded; every event of that
    // column that no clause makes conditional is recorded, in its order, the observed event of a
    // chained row excepted; `issue_unblocked` is the last event; the state after is a model state;
    // and every row of the table is applied at least once.
    let mut wrong: BTreeMap<String, usize> = BTreeMap::new();
    let mut steps = 0_u64;
    let mut stepped: BTreeSet<TransitionId> = BTreeSet::new();
    let every: Vec<(TransitionId, Select)> = TRANSITIONS
        .iter()
        .flat_map(|r| r.clauses().into_iter().map(move |c| (r.id, c)))
        .collect();
    let mut seen = vec![[false; 2]; every.len()];
    for source in sources() {
        for on in alphabet(source) {
            visit_pair(
                source,
                on,
                &pair_dims(source, on, step_reads(on)),
                |issue, input| {
                    // The facts the views do not hold: all false, all true, and each alone.
                    let alone = Extra::ALL.into_iter().map(|e| (false, Some(e)));
                    for (all, flipped) in [(false, None), (true, None)].into_iter().chain(alone) {
                        let mut model = super::step::model_of(issue.clone());
                        super::step::set_extras(&mut model, |e| all || flipped == Some(e));
                        // A held question is removed by an answer of its category, as the
                        // environment of T16 produces it.
                        let mut input = input.clone();
                        let question = Some(wayloop_schemas::state::HoldReason::Question);
                        if on == InputKind::HoldsInput && input.hold == question {
                            let category = model
                                .questions
                                .iter()
                                .find_map(|q| match q {
                                    HeldQuestion::Of(c) => Some(*c),
                                    HeldQuestion::NoCoverageUnit => None,
                                })
                                .unwrap_or(QuestionCategory::NeedsValidation);
                            answer_the(category, &mut input);
                        }
                        let input = &input;
                        let Some(found) = super::step::step(source, on, &model, input) else {
                            continue;
                        };
                        steps += 1;
                        stepped.extend(found.applied.iter().map(|a| a.row.id));
                        for (id, clause, held) in &found.clauses {
                            if let Some(at) = every.iter().position(|k| *k == (*id, *clause)) {
                                seen[at][usize::from(*held)] = true;
                            }
                        }
                        // Every state the step produces is a model state (plan rule 10), from a
                        // state that the shared move of I39 has not already left.
                        if matches!(found.state, Source::Issue(_))
                            && !found.moved_before
                            && !possible(found.state, &found.model, input)
                        {
                            *wrong
                                .entry(format!("{source:?} {}: not possible after", on.id()))
                                .or_default() += 1;
                        }
                        for problem in super::step::check(&found) {
                            *wrong
                                .entry(format!("{source:?} {}: {problem}", on.id()))
                                .or_default() += 1;
                        }
                    }
                    false
                },
            );
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let never: Vec<TransitionId> = TRANSITIONS
        .iter()
        .map(|r| r.id)
        .filter(|id| !stepped.contains(id))
        .collect();
    assert!(never.is_empty(), "rows never stepped: {never:?}");
    // Each clause of the columns To and Recorded of every row is seen holding and not holding,
    // except where no model state reaches one way: a waived lane overlap, which the one
    // configuration that R65 enables never waives (I53, covered by its hand cases), and I22 at
    // `merge`, which needs a new head equal to `verified_head` while at `merge` the recorded head
    // is `verified_head` (an open question of #358, 2026-12-19). The answer `rebuild` to a
    // question `lane_overlap` is never held by this enumeration (a view holds a question
    // `decision`): its hand cases cover it (#359).
    let unreachable: &[(TransitionId, Select)] = &[
        (TransitionId::I32, Select::Is(SelectorId::Rebuilds)),
        (
            TransitionId::I22,
            Select::Is(SelectorId::MergeGateToWithdraw),
        ),
        (TransitionId::I53, ENTERS_A_HOLD),
        // The clause is read only under the unlinked pull request, and no view of this
        // enumeration at the sources of I15 holds `reconciliation_required`: the hand cases of
        // (cc) of T7a and the conformance, which reaches such a hold, cover it not holding.
        (
            TransitionId::I15,
            Select::Is(SelectorId::UnlinkedEntersHold),
        ),
        (TransitionId::I53, Select::Is(SelectorId::LaneOverlapWaived)),
        // The items of the model hold no `command` item of `review` (plan rule 10, E9): the
        // search reaches one after a first I16, and a hand case covers it.
        (
            TransitionId::I16,
            Select::Not(SelectorId::ReviewCommandsDefined),
        ),
        // While `head_pending` is true, `at_verified_head` does not hold at `pull_request`,
        // since I10 refuses to verify the recorded head while it is pending (Q23): the clause
        // of B5 is a safety net, and a hand case covers it.
        (TransitionId::I44, Select::Not(SelectorId::HeadPending)),
        // The enumeration refutes the first two items of the model, both checked before
        // `verify`; a hand case refutes an item checked at `review`.
        (
            TransitionId::I52,
            Select::Is(SelectorId::RefutedBeforeVerify),
        ),
    ];
    let one_way: Vec<String> = every
        .iter()
        .zip(&seen)
        .filter(|(key, both)| both.contains(&false) && !unreachable.contains(key))
        .map(|((id, clause), both)| format!("{id:?} {clause:?} {both:?}"))
        .collect();
    assert!(one_way.is_empty(), "seen one way only: {one_way:?}");
    assert!(steps > 100_000, "{steps}");
}

/// Sets the question of I46 pending in `model`, as the only question held, or none.
fn pending_question(model: &mut IssueView, pending: bool) {
    model.questions = if pending {
        BTreeSet::from([HeldQuestion::NoCoverageUnit])
    } else {
        BTreeSet::new()
    };
}

/// Makes `input` an answer to the question of `category`.
fn answer_the(category: QuestionCategory, input: &mut InputView) {
    input.input = InputName::Answer;
    if let Some(q) = input.question.as_mut() {
        q.category = category;
    }
}

/// The step of an answer of `option` to the question of `category`, the only question held by
/// an issue at `step` with its pull request at `verified_head`, after `change`.
fn answered(
    step: IssueStep,
    category: QuestionCategory,
    option: Option<crate::state::view::AnswerOption>,
    change: impl FnOnce(&mut IssueView, &mut InputView),
) -> super::step::Step {
    use wayloop_schemas::state::HoldReason;
    step_after(
        at_step(step),
        InputKind::HoldsInput,
        |i, n| {
            Dim::Heads.set(6 + 4 + 1, i, n);
            i.holds = BTreeSet::from([HoldReason::Question]);
            n.hold = Some(HoldReason::Question);
            n.option = option;
            answer_the(category, n);
            change(i, n);
        },
        |m| m.questions = BTreeSet::from([HeldQuestion::Of(category)]),
    )
}

#[test]
fn the_answers_to_a_repeated_failure_retry_at_build_or_stop() {
    // Table Holds: `retry` sets `attempt` to 1 and moves the issue to `build`; `stop` replaces
    // the hold with `stopped_by_person`, so nothing is unblocked.
    use crate::state::view::AnswerOption;
    use wayloop_schemas::state::HoldReason;
    let retry = answered(
        IssueStep::Build,
        QuestionCategory::RepeatedFailure,
        Some(AnswerOption::Retry),
        |i, _| i.counters.attempts_at_limit = true,
    );
    assert_eq!(retry.row, TransitionId::I32);
    assert_eq!(retry.state, at_step(IssueStep::Build));
    assert_eq!(recorded(&retry), ["hold_removed", "issue_unblocked"]);
    assert!(retry.model.holds.is_empty());
    assert!(!retry.model.counters.attempts_at_limit);
    let stop = answered(
        IssueStep::Build,
        QuestionCategory::RepeatedFailure,
        Some(AnswerOption::Stop),
        |_, _| {},
    );
    assert_eq!(recorded(&stop), ["hold_removed"]);
    assert_eq!(
        stop.model.holds,
        BTreeSet::from([HoldReason::StoppedByPerson])
    );
}

#[test]
fn the_answer_retry_before_build_restarts_the_step_the_issue_is_at() {
    // Table Holds: before `build`, `retry` resets the attempt and restarts the step the issue is
    // at, never skipping `checklist` or `counter_review` (#359, decided on 2026-12-19, following
    // the maintainer's decisions of that day on rebuild and on the limits).
    use crate::state::view::AnswerOption;
    let retry = answered(
        IssueStep::Claim,
        QuestionCategory::RepeatedFailure,
        Some(AnswerOption::Retry),
        |i, n| {
            Dim::Heads.set(1, i, n);
            i.counters.attempts_at_limit = true;
        },
    );
    assert_eq!(retry.row, TransitionId::I32);
    assert_eq!(retry.state, at_step(IssueStep::Claim));
    assert_eq!(recorded(&retry), ["hold_removed", "issue_unblocked"]);
    assert!(retry.model.holds.is_empty());
    assert!(!retry.model.counters.attempts_at_limit);
    let problems = super::step::check(&retry);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn g4_holds_only_for_an_option_of_the_question() {
    // G4 reads the options of the question from its category, the state of the issue and its
    // pull request (`AnswerOption::of`): `rebuild` only at `build` or later, `wait` only without
    // a pull request (#359, decided by the maintainer on 2026-12-19); free text otherwise.
    use crate::state::view::AnswerOption as O;
    use QuestionCategory as Q;
    let cases: [(IssueStep, bool, Q, Option<O>, bool); 12] = [
        (
            IssueStep::Build,
            false,
            Q::RepeatedFailure,
            Some(O::Retry),
            true,
        ),
        (
            IssueStep::Claim,
            false,
            Q::RepeatedFailure,
            Some(O::Stop),
            true,
        ),
        (
            IssueStep::Build,
            false,
            Q::RepeatedFailure,
            Some(O::Proceed),
            false,
        ),
        (IssueStep::Build, false, Q::RepeatedFailure, None, false),
        (
            IssueStep::Checklist,
            false,
            Q::LaneOverlap,
            Some(O::Proceed),
            true,
        ),
        (
            IssueStep::Checklist,
            false,
            Q::LaneOverlap,
            Some(O::Wait),
            true,
        ),
        (
            IssueStep::Checklist,
            false,
            Q::LaneOverlap,
            Some(O::Rebuild),
            false,
        ),
        (
            IssueStep::Review,
            true,
            Q::LaneOverlap,
            Some(O::Rebuild),
            true,
        ),
        (
            IssueStep::Review,
            true,
            Q::LaneOverlap,
            Some(O::Wait),
            false,
        ),
        (
            IssueStep::Build,
            false,
            Q::LaneOverlap,
            Some(O::Retry),
            false,
        ),
        (IssueStep::Build, false, Q::Decision, None, true),
        (IssueStep::Build, false, Q::NeedsValidation, None, true),
    ];
    for (step, with_pull_request, category, option, holds) in cases {
        let (issue, input) = views_after(at_step(step), InputKind::HoldsInput, |i, n| {
            Dim::Heads.set(if with_pull_request { 6 + 4 + 1 } else { 1 }, i, n);
            n.option = option;
            answer_the(category, n);
        });
        assert_eq!(
            GuardId::OptionKnown.holds(&issue, &input),
            holds,
            "{step:?} {with_pull_request} {category:?} {option:?}"
        );
    }
    // Only an answer chooses an option: a waiver takes the resolution of R62.
    let (issue, input) = views_after(at_step(IssueStep::Build), InputKind::HoldsInput, |_, n| {
        answer_the(Q::RepeatedFailure, n);
        n.input = InputName::UnblockRequested;
    });
    assert!(GuardId::OptionKnown.holds(&issue, &input));
}

#[test]
fn the_answers_to_a_lane_overlap_proceed_rebuild_or_wait() {
    // Table Holds, R85: `proceed` has no target; `rebuild` counts an attempt and moves the issue
    // to `build`, or at the limits of R27 holds it with the question `repeated_failure` (I12);
    // `wait` sets `awaited_lane`, with no target.
    use crate::state::view::AnswerOption;
    use wayloop_schemas::state::HoldReason;
    let overlap = QuestionCategory::LaneOverlap;
    let proceed = answered(
        IssueStep::Review,
        overlap,
        Some(AnswerOption::Proceed),
        |_, _| {},
    );
    assert_eq!(proceed.state, at_step(IssueStep::Review));
    assert_eq!(recorded(&proceed), ["hold_removed", "issue_unblocked"]);
    // `rebuild` records `attempt_failed` in I32; at the limits of R27, I12 with I32 its failing
    // row (#359, decided by the maintainer on 2026-12-19).
    let rebuild = answered(
        IssueStep::Review,
        overlap,
        Some(AnswerOption::Rebuild),
        |_, _| {},
    );
    assert_eq!(rebuild.row, TransitionId::I32);
    assert_eq!(rebuild.state, at_step(IssueStep::Build));
    assert_eq!(
        recorded(&rebuild),
        ["attempt_failed", "hold_removed", "issue_unblocked"]
    );
    assert!(rebuild.model.holds.is_empty());
    let at_limits = answered(
        IssueStep::Review,
        overlap,
        Some(AnswerOption::Rebuild),
        |i, _| {
            i.counters.attempts_at_limit = true;
        },
    );
    assert_eq!(at_limits.row, TransitionId::I12);
    assert_eq!(at_limits.state, at_step(IssueStep::Build));
    assert_eq!(
        recorded(&at_limits),
        ["attempt_failed", "gate_opened", "issue_blocked"]
    );
    assert_eq!(
        at_limits.model.holds,
        BTreeSet::from([HoldReason::Question])
    );
    assert_eq!(
        at_limits.model.questions,
        BTreeSet::from([HeldQuestion::Of(QuestionCategory::RepeatedFailure)])
    );
    let problems = super::step::check(&at_limits);
    assert!(problems.is_empty(), "{problems:?}");
    // Before `build`, `rebuild` is not an option of the question: G4 refuses it with
    // `option_unknown` (#359, decided by the maintainer on 2026-12-19).
    let early = outcome_after(
        at_step(IssueStep::Checklist),
        InputKind::HoldsInput,
        |i, n| {
            Dim::Heads.set(1, i, n);
            i.holds = BTreeSet::from([HoldReason::Question]);
            n.hold = Some(HoldReason::Question);
            n.option = Some(AnswerOption::Rebuild);
            answer_the(overlap, n);
        },
    );
    assert_eq!(early, Outcome::Ignored(crate::state::codes::OPTION_UNKNOWN));
    let wait = answered(
        IssueStep::Build,
        overlap,
        Some(AnswerOption::Wait),
        |i, n| {
            Dim::Heads.set(1, i, n);
        },
    );
    assert_eq!(wait.state, at_step(IssueStep::Build));
    assert!(wait.model.awaited_lane);
}

#[test]
fn the_answer_to_needs_validation_of_a_tally_runs_review_again() {
    // Table Holds: the question of I38 answered at `review` gives `review` again from its first
    // lens; at another state, no target.
    let found = answered(
        IssueStep::Review,
        QuestionCategory::NeedsValidation,
        None,
        |_, _| {},
    );
    assert_eq!(found.state, at_step(IssueStep::Review));
    assert_eq!(recorded(&found), ["hold_removed", "issue_unblocked"]);
    assert!(found.model.holds.is_empty());
}

#[test]
fn an_unblock_that_names_no_hold_removes_every_hold_a_person_may_remove() {
    // R31, table Holds: `executor_failure` and `pull_request_closed` removed, the target of the
    // latter `build` with `closed_pull_request` dropped; the question, which no person removes
    // with `unblock_requested`, remains.
    use wayloop_schemas::state::HoldReason;
    let found = step_after(
        at_step(IssueStep::Review),
        InputKind::HoldsInput,
        |i, n| {
            Dim::Heads.set(6 + 4 + 1, i, n);
            i.pull_request = None;
            i.holds = BTreeSet::from([
                HoldReason::Question,
                HoldReason::ExecutorFailure,
                HoldReason::PullRequestClosed,
            ]);
            n.hold = None;
        },
        |m| m.questions = BTreeSet::from([HeldQuestion::Of(QuestionCategory::Decision)]),
    );
    assert_eq!(found.row, TransitionId::I32);
    assert_eq!(found.state, at_step(IssueStep::Build));
    assert_eq!(found.model.holds, BTreeSet::from([HoldReason::Question]));
    assert!(found.model.closed_pull_request.is_none());
    assert!(found.problems.is_empty(), "{:?}", found.problems);
}

#[test]
fn an_expired_lease_of_a_dispatch_counts_a_failed_attempt() {
    // I31 (#359, decided by the maintainer on 2026-12-19): the end of a lease that closes a
    // dispatch counts a failed attempt toward the limits of R27; without a dispatch it counts
    // nothing; at the limits, I12 with I31 its failing row holds the issue with the question
    // `repeated_failure`.
    use wayloop_schemas::state::HoldReason;
    let lease = |dispatch: usize, at_limits: bool| {
        step_after(
            at_step(IssueStep::Claim),
            InputKind::LeaseEnded,
            |i, n| {
                Dim::Dispatch.set(dispatch, i, n);
                Dim::LeaseEnd.set(1, i, n);
                i.checked_out = true;
                i.counters.attempts_at_limit = at_limits;
            },
            |_| {},
        )
    };
    let counted = lease(1, false);
    assert_eq!(counted.row, TransitionId::I31);
    assert_eq!(
        recorded(&counted),
        [
            "checkout_released",
            "attempt_failed",
            "artifact_status_changed"
        ]
    );
    assert!(!counted.model.dispatch_open && !counted.model.checked_out);
    let idle = lease(0, false);
    assert_eq!(
        recorded(&idle),
        ["checkout_released", "artifact_status_changed"]
    );
    // At the limits in a step before `build`, I12 keeps the issue at its step (#359, decided by
    // the maintainer on 2026-12-19).
    let limits = lease(1, true);
    assert_eq!(limits.row, TransitionId::I12);
    assert_eq!(limits.state, at_step(IssueStep::Claim));
    assert_eq!(
        recorded(&limits),
        [
            "checkout_released",
            "attempt_failed",
            "gate_opened",
            "issue_blocked"
        ]
    );
    assert!(limits.model.holds.contains(&HoldReason::Question));
    assert_eq!(
        limits.model.questions,
        BTreeSet::from([HeldQuestion::Of(QuestionCategory::RepeatedFailure)])
    );
    let problems = super::step::check(&limits);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn an_unblock_of_a_closed_pull_request_closes_the_dispatch_with_its_items_due() {
    // Table Holds, `pull_request_closed` removed by an approver: the move to `build` closes the
    // open dispatch (R75), and with it `items_due`, which belongs to that dispatch (R70).
    use wayloop_schemas::state::HoldReason;
    let found = step_after(
        at_step(IssueStep::Review),
        InputKind::HoldsInput,
        |i, n| {
            Dim::Heads.set(6 + 4 + 1, i, n);
            i.pull_request = None;
            i.dispatch_open = true;
            i.items_due = BTreeSet::from([0]);
            i.holds = BTreeSet::from([HoldReason::PullRequestClosed]);
            n.hold = Some(HoldReason::PullRequestClosed);
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I32);
    assert_eq!(found.state, at_step(IssueStep::Build));
    assert!(!found.model.dispatch_open);
    assert!(found.model.items_due.is_empty());
}

#[test]
fn a_claim_clears_the_awaited_lane() {
    // The field `awaited_lane` is cleared by the next `checkout_acquired` of the issue (R85;
    // section Machines and state), for the first claim (I1) and a later one (I2) alike.
    for source in [Source::Issue(IssueState::Open), at_step(IssueStep::Build)] {
        let found = step_after(
            source,
            InputKind::Input(InputName::ClaimRequested),
            |_, _| {},
            |m| m.awaited_lane = true,
        );
        assert!(found.model.checked_out);
        assert!(!found.model.awaited_lane, "{source:?}");
    }
}

#[test]
fn the_derived_command_items_are_defined_by_the_first_merge_only() {
    // I16 with a required check (section Checklists, Later passes): while a `command` item of
    // `review` is defined, the items are checked and confirmed, not defined again.
    let run = InputKind::Input(InputName::PullRequestChecksCompleted);
    let found = step_after(
        at_step(IssueStep::PullRequest),
        run,
        |i, n| {
            green_at(i, n);
            i.items.push(ItemView {
                phase: CyclePhase::Review,
                kind: EvidenceKind::Command,
                state: ItemState::Checked,
                checked_by: None,
                checked_at: Some(IssueStep::Build),
            });
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I16);
    assert_eq!(
        recorded(&found),
        [
            "pull_request_checks_completed",
            "checklist_item_checked",
            "checklist_item_confirmed",
            "gate_opened"
        ]
    );
    let commands = found
        .model
        .items
        .iter()
        .filter(|i| i.phase == CyclePhase::Review && i.kind == EvidenceKind::Command)
        .count();
    assert_eq!(commands, 1);
}

#[test]
fn a_result_of_pull_request_with_a_head_pending_chains_no_row_of_the_checks() {
    // I44 (second counter-review B5): while `head_pending` is true, the result of the
    // `pull_request` step applies no row of the checks, even at `verified_head`.
    let completed = InputKind::StepResult(crate::state::transitions::ResultOutcome::Completed);
    let found = step_after(
        at_step(IssueStep::PullRequest),
        completed,
        |i, n| {
            green_at(i, n);
            i.pull_request_pass_completed = false;
            Dim::Dispatch.set(1, i, n);
            if let Some(pr) = i.pull_request.as_mut() {
                pr.head_pending = true;
            }
        },
        |_| {},
    );
    assert_eq!(found.row, TransitionId::I44);
    assert_eq!(found.state, at_step(IssueStep::PullRequest));
    assert_eq!(found.applied.len(), 1);
    // The clause of B5 is evaluated, at `verified_head`, and does not hold.
    assert!(found.clauses.contains(&(
        TransitionId::I44,
        Select::Not(SelectorId::HeadPending),
        false
    )));
}

#[test]
fn a_refutation_of_an_item_checked_at_review_keeps_the_verified_head() {
    // I52: a lens refutes an item that a lens checked at `review`: the issue stays at `review`
    // with `verified_head`, which only a return before `verify` clears, and no attempt is
    // counted.
    let found = refuted_at_review(2, |m| {
        if let Some(item) = m.items.get_mut(2) {
            item.checked_at = Some(IssueStep::Review);
        }
    });
    assert_eq!(found.row, TransitionId::I52);
    assert_eq!(found.state, at_step(IssueStep::Review));
    assert!(found.model.verified_head.is_some());
    assert_eq!(found.counted, []);
}

#[test]
fn verify_skips_review_by_the_tier_of_the_changed_paths_at_the_head_it_verified() {
    // R25 and I10: the skip of `review` reads the tier at the head that `verify` passed, from
    // the changed paths recorded there, and not the tier at the recorded head, which the merge
    // waiver reads; a tier the policy lets skip `review` skips it as `small` does.
    let verification = InputKind::Input(InputName::VerificationResult);
    let verified = |at_paths: RiskTier, at_recorded: RiskTier| {
        step_after(
            at_step(IssueStep::Verify),
            verification,
            |i, n| {
                Dim::Dispatch.set(1, i, n);
                Dim::VerificationPassed.set(1, i, n);
                // No pull request, the result at H1, the changed paths at H1.
                Dim::Heads.set(1, i, n);
                i.changed_paths_at = n.head;
                i.items.clear();
                i.tier = at_recorded;
                i.review_skipped_by_tier = at_paths == RiskTier::Small;
            },
            |_| {},
        )
    };
    let skipped = verified(RiskTier::Small, RiskTier::Substantial);
    assert_eq!(skipped.row, TransitionId::I10);
    assert_eq!(skipped.state, at_step(IssueStep::PullRequest));
    let kept = verified(RiskTier::Substantial, RiskTier::Small);
    assert_eq!(kept.row, TransitionId::I10);
    assert_eq!(kept.state, at_step(IssueStep::Review));
}

#[test]
fn an_unblock_of_a_closed_pull_request_never_moves_the_issue_forward() {
    // Table Holds, `pull_request_closed` removed by an approver (#48, decided by the orchestrator
    // under the rule of #359 on 2026-12-19): `build` from `build` or a later state, otherwise the
    // step the issue is at, as after I52 returned it to `checklist`.
    use wayloop_schemas::state::HoldReason;
    let unblock = |step: IssueStep| {
        step_after(
            at_step(step),
            InputKind::HoldsInput,
            |i, n| {
                Dim::Heads.set(6 + 4 + 1, i, n);
                i.holds = BTreeSet::from([HoldReason::PullRequestClosed]);
                n.hold = Some(HoldReason::PullRequestClosed);
            },
            |_| {},
        )
    };
    let back = unblock(IssueStep::Checklist);
    assert_eq!(back.row, TransitionId::I32);
    assert_eq!(back.state, at_step(IssueStep::Checklist));
    assert!(back.model.closed_pull_request.is_none());
    assert!(back.model.holds.is_empty());
    let later = unblock(IssueStep::Review);
    assert_eq!(later.state, at_step(IssueStep::Build));
}
