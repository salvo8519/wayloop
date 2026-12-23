//! The counterexamples of the search (plan rule 10, Counterexamples; task T16): each a
//! regression test with the sequence the explorer printed: it asserts the counterexample until the
//! maintainer decides the rule it shows, and the property once the table follows the decision.

#[cfg(test)]
mod tests {
    // A test stops at the line that failed.
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use wayloop_schemas::IssueStep;
    use wayloop_schemas::event::machine::InputName;
    use wayloop_schemas::state::IssueState;

    use super::super::environment::{Action, World};
    use super::super::model::H1;
    use super::super::properties::e2;
    use super::super::search::{Configuration, at_h1, successors};
    use super::super::step::Defect;
    use crate::state::transitions::{InputKind, TransitionId};

    #[test]
    fn a_merge_observed_while_a_dispatch_is_open_cancels_the_dispatch() {
        // Counterexample of #359 (2026-12-19): at `pull_request` with the dispatch of its step
        // open and the pull request opened at H1, `pull_request_merged` at H1 took the issue to
        // `done` with the dispatch still open, against invariant 1. The maintainer decided on
        // 2026-12-19 that the merge cancels the open dispatch, as I34 does (R75).
        let world = at_h1(Configuration::all()[0], IssueStep::PullRequest, |w| {
            w.model.dispatch_open = true;
            w.model.checked_out = true;
        });
        let mut merged = super::super::model::base_input(
            InputName::PullRequestMerged,
            world.source(),
            &world.model,
        );
        merged.head = Some(H1);
        let action = Action::Input(InputKind::Input(InputName::PullRequestMerged), merged);
        let next = successors(&world, &action, Defect::None);
        assert_eq!(next[0].row, Some(TransitionId::I24));
        assert_eq!(next[0].world.model.state, IssueState::Done);
        assert!(!next[0].world.model.dispatch_open);
        let failures = e2(&next[0].world);
        assert!(failures.is_empty(), "{failures:?}");
    }

    /// The world of the first configuration with two required checks at `pull_request`, the
    /// pull request at `verified_head` H1, pushed, the checklist empty, after `change`.
    fn waiting(change: impl FnOnce(&mut World)) -> World {
        let configuration = Configuration::all().into_iter().find(|c| c.checks).unwrap();
        at_h1(configuration, IssueStep::PullRequest, |w| {
            w.model.items.clear();
            change(w);
        })
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "a search: uv run just explore")]
    fn a_lost_check_run_leaves_a_way_out_without_any_webhook() {
        // Interruption (b) of #359 (2026-12-19): after its step, the issue waits for two required
        // checks at H1, whose run the CI made and whose webhook was lost. Without any later
        // delivery of the tracker or the CI, a way out remains: the issue is claimed again, its
        // step dispatched, and each expired lease counts an attempt until I12 opens the question
        // `repeated_failure` for a person. A duplicated delivery and a restart in the middle of a
        // step leave no state stuck either (`search`).
        use super::super::search::explore;
        let world = waiting(|w| {
            w.model.pull_request_pass_completed = true;
            w.ci_ran.insert(H1);
        });
        let report = explore(world, 8, Defect::None);
        let stuck: Vec<&str> = report
            .failures
            .keys()
            .map(|f| f.property)
            .filter(|p| p.starts_with("E4"))
            .collect();
        assert!(stuck.is_empty(), "{stuck:?}");
    }

    #[test]
    fn green_checks_before_the_pull_request_step_wait_for_that_step() {
        // Counterexample of #359 (2026-12-19): after I10 the issue is at `pull_request`, still
        // checked out, no dispatch; green checks at `verified_head` took it to `merge` through
        // I16 before its `pull_request` step ran, with its checkout held, against invariant 1.
        // The maintainer decided on 2026-12-19 that I16 and I17 open the merge gate only after
        // that step: I51 records the conclusions and the issue waits for the step.
        use wayloop_schemas::event::kinds::CheckConclusion;
        let world = waiting(|w| w.model.checked_out = true);
        let mut run = super::super::model::base_input(
            InputName::PullRequestChecksCompleted,
            world.source(),
            &world.model,
        );
        run.head = Some(H1);
        run.run = vec![Some(CheckConclusion::Success); 2];
        let action = Action::Input(InputKind::Input(InputName::PullRequestChecksCompleted), run);
        let next = successors(&world, &action, Defect::None);
        assert_eq!(next[0].row, Some(TransitionId::I51));
        let v = &next[0].world.model;
        assert_eq!(v.state, IssueState::Step(IssueStep::PullRequest));
        assert_eq!(v.checks, vec![Some(CheckConclusion::Success); 2]);
        let failures = e2(&next[0].world);
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn wait_is_not_an_option_while_a_closed_pull_request_is_kept() {
        // Found by task T16b (#514, 2026-12-23): R85 offers `wait` only while the issue has no
        // pull request, recorded or kept in `closed_pull_request`; the options of G4 read only
        // the pull request recorded, so `wait` was offered while the hold
        // `pull_request_closed` kept one.
        use super::super::super::view::{AnswerOption, ClosedPullRequest, PullRequestView};
        use wayloop_schemas::state::{HoldReason, QuestionCategory};
        let mut world = Configuration::all()[0].initial();
        world.model.state = IssueState::Step(IssueStep::Build);
        world.model.holds.insert(HoldReason::PullRequestClosed);
        world.model.closed_pull_request = Some(ClosedPullRequest {
            pull_request: PullRequestView::opened_at(H1),
            checks: Vec::new(),
        });
        let options = AnswerOption::of(QuestionCategory::LaneOverlap, &world.model);
        assert_eq!(options, [AnswerOption::Proceed, AnswerOption::Rebuild]);
        world.model.closed_pull_request = None;
        let options = AnswerOption::of(QuestionCategory::LaneOverlap, &world.model);
        assert!(options.contains(&AnswerOption::Wait));
    }

    #[test]
    fn a_lane_overlap_waived_records_its_waiver_and_no_effect_of_its_resolution() {
        // Exploration of the automatic waiver (G7) of a question `lane_overlap` for task T16b
        // (#514, 2026-12-23), under the effective set of `delegated`, which R65 does not enable
        // yet: in every state from `claim` to `verify`, I53 records `gate_waived` and the group of
        // the events of its resolution, and applies no effect of its resolution: no attempt
        // counted, the issue in its state. Before `build`, `rebuild` is not an option of the
        // question (G4, #359). The maintainer decided on 2026-12-23 (#514) that the waiver answers
        // `wait` before `build` and `rebuild` at `build` or later (SPEC-0002 R62, row I53); T7a
        // builds I53 with it and replaces this snapshot of the table as written by the property.
        use super::super::super::profiles::effective_set;
        use super::super::super::view::AnswerOption;
        use super::super::step::step;
        use wayloop_schemas::event::Payload;
        use wayloop_schemas::event::machine::GateWaived;
        use wayloop_schemas::state::{AutonomyProfile, QuestionCategory};
        let delegated = effective_set(AutonomyProfile::Delegated, &[], &[]);
        for at in [
            IssueStep::Claim,
            IssueStep::Reanalysis,
            IssueStep::CounterReview,
            IssueStep::Checklist,
            IssueStep::Build,
            IssueStep::Verify,
        ] {
            let mut world = Configuration::all()[0].initial();
            world.model.state = IssueState::Step(at);
            world.model.checked_out = true;
            world.model.items.clear();
            world.model.person_gates.clone_from(&delegated);
            world.remote = Some(H1);
            let mut changes = super::super::model::base_input(
                InputName::BranchChangesObserved,
                world.source(),
                &world.model,
            );
            changes.head = Some(H1);
            changes.lane_overlap = true;
            let on = InputKind::Input(InputName::BranchChangesObserved);
            let found = step(world.source(), on, &world.model, &changes).unwrap();
            assert_eq!(found.row, TransitionId::I53);
            assert_eq!(found.model.state, IssueState::Step(at), "{at:?}");
            assert_eq!(found.counted, [], "{at:?}");
            let waived = found
                .records
                .iter()
                .any(|l| l.event == Some(<GateWaived as Payload>::KIND));
            assert!(waived, "{at:?}");
            let rebuild = AnswerOption::of(QuestionCategory::LaneOverlap, &world.model)
                .contains(&AnswerOption::Rebuild);
            assert_eq!(rebuild, at >= IssueStep::Build, "{at:?}");
            let next = successors(&world, &Action::Input(on, changes), Defect::None);
            let failures = e2(&next[0].world);
            assert_eq!(failures, []);
        }
    }
}
