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
    use super::super::model::{H1, opened_at};
    use super::super::properties::e2;
    use super::super::search::{Configuration, successors};
    use super::super::step::Defect;
    use crate::state::transitions::{InputKind, TransitionId};

    #[test]
    fn a_merge_observed_while_a_dispatch_is_open_cancels_the_dispatch() {
        // Counterexample of #359 (2026-12-19): at `pull_request` with the dispatch of its step
        // open and the pull request opened at H1, `pull_request_merged` at H1 took the issue to
        // `done` with the dispatch still open, against invariant 1. The maintainer decided on
        // 2026-12-19 that the merge cancels the open dispatch, as I34 does (R75).
        let mut world: World = Configuration::all()[0].initial();
        let v = &mut world.model.view;
        v.state = IssueState::Step(IssueStep::PullRequest);
        v.dispatch_open = true;
        v.checked_out = true;
        v.pull_request = Some(opened_at(H1));
        v.verified_head = Some(H1);
        world.remote = Some(H1);
        let mut merged = super::super::model::base_input(
            InputName::PullRequestMerged,
            world.source(),
            &world.model.view,
        );
        merged.head = Some(H1);
        let action = Action::Input(InputKind::Input(InputName::PullRequestMerged), merged);
        let next = successors(&world, &action, Defect::None);
        assert_eq!(next[0].row, Some(TransitionId::I24));
        assert_eq!(next[0].world.model.view.state, IssueState::Done);
        assert!(!next[0].world.model.view.dispatch_open);
        let failures = e2(&next[0].world);
        assert!(failures.is_empty(), "{failures:?}");
    }

    /// The world of the first configuration with two required checks at `pull_request`, the
    /// pull request at `verified_head` H1, pushed, the checklist empty, after `change`.
    fn waiting(change: impl FnOnce(&mut World)) -> World {
        let configuration = Configuration::all().into_iter().find(|c| c.checks).unwrap();
        let mut world: World = configuration.initial();
        let v = &mut world.model.view;
        v.state = IssueState::Step(IssueStep::PullRequest);
        v.pull_request = Some(opened_at(H1));
        v.verified_head = Some(H1);
        v.items.clear();
        world.model.item_steps.clear();
        world.remote = Some(H1);
        change(&mut world);
        world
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
            w.model.view.pull_request_pass_completed = true;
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
    fn green_checks_before_the_pull_request_step_reach_merge_checked_out() {
        // Counterexample of #359 (2026-12-19), open for the maintainer. Shortest sequence from
        // the search: push H2, `pull_request_synchronized` at H2 (I39, back to `verify`),
        // `claim_requested`, `step_requested`, `verification_result` at H2 (I10, `pull_request`,
        // still checked out, no dispatch), `branch_changes_observed` at H2, then
        // `pull_request_checks_completed` at H2, all green: I16 takes the issue to `merge`
        // before its `pull_request` step ran, with its checkout held, against invariant 1 (no
        // checkout at `merge`). I44 releases the checkout; I16 and I17 do not.
        use wayloop_schemas::event::kinds::CheckConclusion;
        let world = waiting(|w| w.model.view.checked_out = true);
        let mut run = super::super::model::base_input(
            InputName::PullRequestChecksCompleted,
            world.source(),
            &world.model.view,
        );
        run.head = Some(H1);
        run.run = vec![Some(CheckConclusion::Success); 2];
        let action = Action::Input(InputKind::Input(InputName::PullRequestChecksCompleted), run);
        let next = successors(&world, &action, Defect::None);
        assert_eq!(next[0].row, Some(TransitionId::I16));
        assert_eq!(
            next[0].world.model.view.state,
            IssueState::Step(IssueStep::Merge)
        );
        assert!(
            e2(&next[0].world)
                .iter()
                .any(|f| f.what.starts_with("invariant 1"))
        );
    }
}
