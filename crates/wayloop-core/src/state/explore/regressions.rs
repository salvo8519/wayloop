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
}
