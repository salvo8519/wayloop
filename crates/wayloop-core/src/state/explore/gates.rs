//! The model of the gate machine beside the issue (plan rule 10, Model; task T16b): rows G1 to
//! G7 on a gate of every gate class that the table Profiles and the floor hold, under every
//! effective set of person gates, with property E6 and invariant 8 on every step.
//!
//! A gate world is the state of one gate, `none`, `pending`, `resolved` (approved, or rejected
//! and answered) or `withdrawn`; its class and the facts of its issue are fixed for one search.
//! The actors are those of plan rule 10, Environment: the engine brings a subject to its approval
//! state, with its subject guards holding or not; a person, a recorded approver or not, approves,
//! rejects or answers with every option; the engine withdraws a gate that G5 lets it withdraw, a
//! pending gate and an approved merge gate. The issue of the gate is the issue of the
//! configuration at `merge`, its pull request at the head `verify` passed with the changed paths
//! recorded there, so that the facts of R66 and R78 decide the waiver of a merge as on the issue.
//!
//! The merge gate of the issue model goes through this machine too: its approval is a step of G2,
//! or of G6 when the actor is no recorded approver (`search`).

use std::collections::{BTreeMap, BTreeSet};

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{AutonomyProfile, RiskTier};

use super::super::profiles::{GateClass, classes, effective_set};
use super::super::selection::Outcome;
use super::super::selectors::SelectorId;
use super::super::transitions::{GatePhase, InputKind, Source};
use super::super::view::{AnswerOption, InputView, IssueView};
use super::model::{Dim, H1, PERSON_GATES, base_input, possible};
use super::properties::{Checked, Failure, checked_step, last_event_applied};
use super::search::{Configuration, at_h1};
use super::step::Defect;

/// The effective sets of person gates of the gate machine: those of the configurations of plan
/// rule 10, and those of each profile without an override, `critical` and `delegated` included,
/// so that E6 is seen to hold for a class of the floor even under the widest profile, which R65
/// does not enable yet.
pub(crate) fn effective_sets() -> Vec<BTreeSet<GateClass>> {
    let mut sets: Vec<BTreeSet<GateClass>> = PERSON_GATES.iter().cloned().collect();
    for profile in AutonomyProfile::ALL {
        let set = effective_set(profile, &[], &[]);
        if !sets.contains(&set) {
            sets.push(set);
        }
    }
    sets
}

/// The issue of a gate: the issue of `configuration` at `merge` under `gates`, its pull request
/// at H1, verified there, its changed paths recorded at H1, every required check `success`, and a
/// rule waiver that no recorded approver gave when `unapproved_waiver` is set.
pub(crate) fn issue_of(
    configuration: Configuration,
    gates: &BTreeSet<GateClass>,
    unapproved_waiver: bool,
) -> IssueView {
    let world = at_h1(configuration, IssueStep::Merge, |w| {
        let v = &mut w.model;
        v.person_gates.clone_from(gates);
        v.changed_paths_at = Some(H1);
        v.unapproved_rule_waiver = unapproved_waiver;
        v.checks.fill(Some(CheckConclusion::Success));
    });
    world.model
}

/// The input of `name` to a gate of `class` in `phase`, by a recorded approver when `approver`
/// is set, every subject guard holding.
fn gate_input(
    name: InputName,
    phase: GatePhase,
    class: GateClass,
    issue: &IssueView,
    approver: bool,
) -> InputView {
    let mut input = base_input(name, Source::Gate(phase), issue);
    input.gate = Some(class);
    if let (GateClass::Question(category), Some(question)) = (class, input.question.as_mut()) {
        question.category = category;
    }
    input.actor_is_approver = approver;
    input
}

/// Every input of the actors to a gate of `class` in `phase`, each as the kind a row takes, that
/// the narrowing of the model keeps (`possible`): in `none`, the subject at its approval state
/// with its subject guards holding and not; in `pending`, an approval that approves and one that
/// rejects, an answer with no option and with each option, each by a recorded approver and by
/// another actor, and a withdrawal; in `resolved` with the resolution `resolved`, the withdrawal
/// that the selector of G5 admits, of an approved merge gate (review of #515), and with
/// [`Defect::WithdrawsRejectedGate`] any withdrawal. A gate `withdrawn` takes no input.
pub(crate) fn gate_actions(
    phase: GatePhase,
    resolved: Option<bool>,
    class: GateClass,
    issue: &IssueView,
    defect: Defect,
) -> Vec<(InputKind, InputView)> {
    let mut out = Vec::new();
    match phase {
        GatePhase::None => {
            for subject in 0..Dim::Subject.size() {
                let mut input = gate_input(InputName::Approval, phase, class, issue, true);
                let mut scratch = issue.clone();
                Dim::Subject.set(subject, &mut scratch, &mut input);
                out.push((InputKind::ApprovalState, input));
            }
        }
        GatePhase::Pending => {
            for approver in [true, false] {
                for approve in [true, false] {
                    let mut approval =
                        gate_input(InputName::Approval, phase, class, issue, approver);
                    approval.decision_approve = approve;
                    out.push((InputKind::Input(InputName::Approval), approval));
                }
                let options = std::iter::once(None).chain(AnswerOption::ALL.map(Some));
                for option in options {
                    let mut answer = gate_input(InputName::Answer, phase, class, issue, approver);
                    answer.option = option;
                    out.push((InputKind::Input(InputName::Answer), answer));
                }
            }
            out.push((
                InputKind::WithdrawalTrigger,
                gate_input(InputName::Approval, phase, class, issue, true),
            ));
        }
        // An approved merge gate is withdrawn by a new head, a failed required check or the close
        // of its pull request (G5; (p) of T7a, decided by the maintainer on 2026-12-23), by the
        // one selector of G5 that the table reads.
        GatePhase::Resolved => {
            let mut withdrawal = gate_input(InputName::Approval, phase, class, issue, true);
            withdrawal.gate_resolved = resolved;
            if defect == Defect::WithdrawsRejectedGate
                || SelectorId::WithdrawableGate.holds(issue, &withdrawal)
            {
                out.push((InputKind::WithdrawalTrigger, withdrawal));
            }
        }
        GatePhase::Withdrawn => {}
    }
    out.retain(|(_, input)| possible(Source::Gate(phase), issue, input));
    out
}

/// What the search of one gate found: the phases reached and each failure with the inputs that
/// reach it.
#[derive(Debug, Default)]
pub(crate) struct GateReport {
    /// The steps explored.
    pub(crate) steps: usize,
    /// Each failure with the sequence that reaches it, one per kind of failure.
    pub(crate) failures: BTreeMap<Failure, Vec<String>>,
}

/// One step of a gate in `phase` by `input` taken as `on`, checked ([`checked_step`]): the phase
/// it reaches and the step with its failures.
pub(crate) fn gate_step(
    phase: GatePhase,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
    defect: Defect,
) -> (GatePhase, Checked) {
    let checked = checked_step(Source::Gate(phase), on, issue, input, defect);
    let reached = match checked.step.as_ref().map(|s| s.state) {
        Some(Source::Gate(p)) => p,
        Some(Source::Issue(_) | Source::Session(_)) | None => phase,
    };
    (reached, checked)
}

/// The search of a gate of `class` on `issue` from `none`, every input of [`gate_actions`] in
/// every phase reached, each phase once.
pub(crate) fn explore_gate(class: GateClass, issue: &IssueView, defect: Defect) -> GateReport {
    let mut report = GateReport::default();
    // Each phase with its resolution once resolved: approved by an approval that approves (G2),
    // otherwise rejected or answered (G3, G4).
    let mut reached: Vec<(GatePhase, Option<bool>, Vec<String>)> =
        vec![(GatePhase::None, None, Vec::new())];
    let mut at = 0;
    while let Some((phase, resolved, path)) = reached.get(at).cloned() {
        at += 1;
        for (on, input) in gate_actions(phase, resolved, class, issue, defect) {
            let (next, checked) = gate_step(phase, on, issue, &input, defect);
            let resolution = match next {
                GatePhase::Resolved if phase == GatePhase::Pending => {
                    Some(input.input == InputName::Approval && input.decision_approve)
                }
                GatePhase::Resolved => resolved,
                GatePhase::None | GatePhase::Pending | GatePhase::Withdrawn => None,
            };
            let mut failures = checked.failures.clone();
            failures.extend(last_event_applied(next != phase, checked.recorded()));
            // E1 for the engine: a withdrawal it triggers is one that G5 takes, never of a
            // rejected gate or an answered question (review of #515).
            if on == InputKind::WithdrawalTrigger && checked.outcome == Outcome::NotApplicable {
                failures.push(Failure {
                    property: "E1",
                    what: "a withdrawal that G5 does not take".to_owned(),
                });
            }
            report.steps += 1;
            let mut here = path.clone();
            here.push(format!(
                "{} {} approver {} {:?}",
                on.id(),
                input.input.id(),
                input.actor_is_approver,
                input.option
            ));
            for f in failures {
                report.failures.entry(f).or_insert_with(|| here.clone());
            }
            if !reached
                .iter()
                .any(|(p, r, _)| *p == next && *r == resolution)
            {
                reached.push((next, resolution, here));
            }
        }
    }
    report
}

/// The gate classes of the search: every class of the table Profiles and of the floor, the
/// merge of the tier `contract` aside, which the model of plan rule 10 does not reach (its
/// waiver is tested on the state, AC17 and AC90).
pub(crate) fn gate_classes() -> Vec<GateClass> {
    classes()
        .filter(|c| *c != GateClass::Merge(RiskTier::Contract))
        .collect()
}

/// The search of every gate class under every effective set of [`effective_sets`], each tier,
/// with two required checks or none, a security-sensitive changed path or none, and a rule
/// waiver that no recorded approver gave or none; for a merge, the tier of the issue is the tier
/// of its class.
pub(crate) fn explore_gates(defect: Defect) -> GateReport {
    let mut report = GateReport::default();
    let base = Configuration::all()[0];
    for gates in effective_sets() {
        for checks in [false, true] {
            for security_sensitive in [false, true] {
                for unapproved in [false, true] {
                    for class in gate_classes() {
                        let tier = match class {
                            GateClass::Merge(tier) => tier,
                            GateClass::Kind(_)
                            | GateClass::Question(_)
                            | GateClass::NoCoverageUnit => RiskTier::Small,
                        };
                        let configuration = Configuration {
                            tier,
                            checks,
                            security_sensitive,
                            ..base
                        };
                        let issue = issue_of(configuration, &gates, unapproved);
                        let found = explore_gate(class, &issue, defect);
                        report.steps += found.steps;
                        for (f, path) in found.failures {
                            report.failures.entry(f).or_insert_with(|| {
                                let mut p = vec![format!(
                                    "{class:?} under {} person gates, checks {checks}, \
                                     security-sensitive {security_sensitive}, \
                                     unapproved waiver {unapproved}",
                                    gates.len()
                                )];
                                p.extend(path);
                                p
                            });
                        }
                    }
                }
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    // A test stops at the line that failed.
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use wayloop_schemas::state::QuestionCategory;

    use super::super::properties::e6;
    use super::*;

    /// The properties that fail in `report`.
    fn failed(report: &GateReport) -> BTreeSet<&'static str> {
        report.failures.keys().map(|f| f.property).collect()
    }

    #[test]
    fn e1_fails_on_a_withdrawal_of_a_rejected_gate() {
        // G5 withdraws a resolved gate only when it is an approved merge gate (review of #515):
        // the engine offers no other withdrawal, and the table takes none, so the defect that
        // withdraws a rejected merge gate or an answered question selects no row (E1).
        let issue = issue_of(Configuration::all()[0], &effective_sets()[0], false);
        for class in [
            GateClass::Merge(RiskTier::Substantial),
            GateClass::Question(QuestionCategory::RepeatedFailure),
        ] {
            assert!(!failed(&explore_gate(class, &issue, Defect::None)).contains("E1"));
            let planted = explore_gate(class, &issue, Defect::WithdrawsRejectedGate);
            assert!(
                failed(&planted).contains("E1"),
                "{class:?} {:?}",
                planted.failures
            );
        }
    }

    #[test]
    fn e6_fails_on_a_waiver_of_security_sensitive_action() {
        // A question `security_sensitive_action` reaches its approval state under the widest
        // effective set: the floor keeps its gate (G1). With the defect, G7 waives it.
        let class = GateClass::Question(QuestionCategory::SecuritySensitiveAction);
        let widest = effective_sets()
            .into_iter()
            .min_by_key(BTreeSet::len)
            .unwrap();
        let issue = issue_of(Configuration::all()[0], &widest, false);
        assert!(!failed(&explore_gate(class, &issue, Defect::None)).contains("E6"));
        let planted = explore_gate(class, &issue, Defect::WaivesFloor);
        assert!(failed(&planted).contains("E6"), "{:?}", planted.failures);
    }

    #[test]
    fn e6_fails_on_a_waiver_of_a_merge_in_the_floor_by_its_facts() {
        // The merge of the tier `small` under the effective set that waives it: G7 waives it only
        // while no changed path is security-sensitive and the policy lists a required check (R66,
        // R78). With the defect, G7 waives it with a security-sensitive path, and with no
        // required check.
        let class = GateClass::Merge(RiskTier::Small);
        for (security_sensitive, checks) in [(true, true), (false, false)] {
            let configuration = Configuration {
                checks,
                security_sensitive,
                ..Configuration::all()[0]
            };
            let issue = issue_of(configuration, &PERSON_GATES[1], false);
            assert!(!failed(&explore_gate(class, &issue, Defect::None)).contains("E6"));
            let planted = explore_gate(class, &issue, Defect::WaivesMergeInFloor);
            assert!(failed(&planted).contains("E6"), "{:?}", planted.failures);
        }
    }

    #[test]
    fn e6_fails_on_an_approval_recorded_without_a_recorded_approver() {
        // The approval of a pending gate by an actor who is no recorded approver is G6, which
        // records `input_ignored`; the records of G2 read with that actor fail E6.
        let class = GateClass::Merge(RiskTier::Small);
        let issue = issue_of(Configuration::all()[0], &PERSON_GATES[0], false);
        let on = InputKind::Input(InputName::Approval);
        let mut approver = gate_input(InputName::Approval, GatePhase::Pending, class, &issue, true);
        approver.decision_approve = true;
        let mut stranger = approver.clone();
        stranger.actor_is_approver = false;
        let (phase, checked) = gate_step(GatePhase::Pending, on, &issue, &stranger, Defect::None);
        assert_eq!(phase, GatePhase::Pending);
        assert!(checked.recorded());
        assert_eq!(checked.failures, []);
        let g2 = super::super::step::step(Source::Gate(GatePhase::Pending), on, &issue, &approver)
            .unwrap();
        assert_eq!(e6(&issue, &approver, &g2), []);
        assert!(
            e6(&issue, &stranger, &g2)
                .iter()
                .any(|f| f.property == "E6")
        );
    }

    #[test]
    fn the_gate_machine_holds_e1_e6_and_invariant_8_under_every_effective_set() {
        let report = explore_gates(Defect::None);
        assert!(report.steps > 1_000, "{} steps", report.steps);
        assert_eq!(report.failures, BTreeMap::new());
    }
}
