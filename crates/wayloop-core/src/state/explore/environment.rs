//! The environment of the explorer (plan rule 10, Environment; task T16): what the actors
//! outside the engine can produce in a state of the model, and only that.
//!
//! - The agent and the engine produce results of the open dispatch: a completed result that
//!   checks the items of its phase, confirms or refutes those a verifier may, a question, an
//!   executor failure, and a result that its schema refuses.
//! - The runtime produces the end of a lease of a checked-out issue.
//! - A person, a recorded approver, produces claims, requests of the current step, rejections and
//!   approvals of the merge gate, answers to the questions held with each of their options,
//!   unblocks (naming each hold, and naming none), stops and changes of status.
//! - The tracker produces observations only of heads that were pushed and of pull requests that
//!   were opened: the remote branch head ([`World::remote`]) is set by the `pull_request` step and
//!   by a push outside the engine, and only an observation records a head. The CI produces each
//!   required check at most once per pushed head.
//!
//! The head named by a `verification_result` and by the result of `pull_request` is a free
//! choice among the recorded head, an earlier head of `heads`, an unpublished head and the remote
//! branch head (item (a) of the last check of the critic).

use std::collections::BTreeSet;

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{HoldReason, IssueState, QuestionCategory};

use super::super::checklist::{checks_phase, confirmation};
use super::super::transitions::{InputClass, InputKind, ResultOutcome, Source, TransitionId};
use super::super::view::{Agent, Answer, AnswerOption, Head, InputView, ItemState, Tally};
use super::model::{AGENT, base_input};
use super::step::{Defect, ModelIssue, PERSON_REMOVES};

/// The agent of a verifier, other than [`AGENT`], who may confirm and refute what another agent
/// checked (R49, R71).
const VERIFIER: Agent = Agent(3);

/// The number of distinct heads the model names: `H1` to `H3`, so that the model states stay
/// finite; a fourth push is not offered.
const HEADS: u32 = 3;

/// A state of the explored world: the model of the issue and what the actors outside the engine
/// hold.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct World {
    /// The model of the issue.
    pub(crate) model: ModelIssue,
    /// The head of the remote branch of the issue on the tracker, apart from the recorded head.
    pub(crate) remote: Option<Head>,
    /// The heads at which the CI has run the required checks.
    pub(crate) ci_ran: BTreeSet<Head>,
    /// The push that the tracker last reported, by `pull_request_synchronized` and by
    /// `branch_changes_observed`: each push is reported once.
    pub(crate) reported: [Option<Head>; 2],
}

/// What an actor does: an input of the engine, a push outside the engine, or the approval of a
/// merge gate by a person (row G2 of the gate machine, which the model of one issue reads as
/// `merge_gate_passed`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    /// An input of the issue machine.
    Input(InputKind, InputView),
    /// A push of `Head` to the branch of the issue outside the engine: a new external head.
    Push(Head),
    /// The merge gate approved by a recorded approver.
    ApproveMerge,
}

impl Action {
    /// Whether a person produces the action: an approval, an answer, an unblock, a stop, a
    /// change of status, the approval of the merge gate; and the observations of what a person
    /// does on the tracker, which the tracker only reports: a pull request closed, reopened,
    /// reviewed or merged, an issue closed, a tracker block edited into an invalid one (#359,
    /// decided by the maintainer on 2026-12-19).
    pub(crate) fn by_person(&self) -> bool {
        match self {
            Self::ApproveMerge => true,
            Self::Push(_) => false,
            Self::Input(_, input) => matches!(
                input.input,
                InputName::Approval
                    | InputName::Answer
                    | InputName::UnblockRequested
                    | InputName::StopRequested
                    | InputName::StatusChangeRequested
                    | InputName::PullRequestClosed
                    | InputName::PullRequestReopened
                    | InputName::PullRequestReviewSubmitted
                    | InputName::PullRequestMerged
                    | InputName::IssueClosed
                    | InputName::TrackerBlockInvalid
            ),
        }
    }
}

impl Action {
    /// Whether the action is an observation that the tracker or the CI delivers, a webhook, as
    /// opposed to what a person does on the tracker.
    pub(crate) fn delivered(&self) -> bool {
        match self {
            Self::Input(on, input) => {
                on.class() == Some(InputClass::Observation)
                    && !self.by_person()
                    && input.input != InputName::UnblockRequested
            }
            Self::Push(_) | Self::ApproveMerge => false,
        }
    }

    /// Whether the action is a result of the open dispatch.
    pub(crate) fn is_result(&self) -> bool {
        matches!(self, Self::Input(on, _) if on.class() == Some(InputClass::Result))
    }
}

impl World {
    /// The state of the issue as a source of the table.
    pub(crate) fn source(&self) -> Source {
        Source::Issue(self.model.view.state)
    }

    /// Every head the world names, recorded, verified, remote, kept or seen.
    fn named_heads(&self) -> BTreeSet<Head> {
        let v = &self.model.view;
        let mut heads: BTreeSet<Head> = BTreeSet::new();
        if let Some(pr) = &v.pull_request {
            heads.extend(pr.heads.iter().copied());
        }
        if let Some(closed) = &self.model.closed {
            heads.extend(closed.pull_request.heads.iter().copied());
        }
        heads.extend(v.verified_head);
        heads.extend(v.changed_paths_at);
        heads.extend(self.remote);
        heads.extend(self.model.seen_checks.keys().copied());
        heads.extend(self.model.pending_checks.keys().copied());
        heads
    }

    /// A head no one has named yet, while the model has one left.
    fn fresh(&self) -> Option<Head> {
        let named = self.named_heads();
        (1..=HEADS).map(Head).find(|h| !named.contains(h))
    }

    /// The heads a result may name (item (a)): the recorded head, an earlier head of `heads`, an
    /// unpublished head and the remote branch head.
    fn result_heads(&self) -> Vec<Head> {
        let v = &self.model.view;
        let mut heads: BTreeSet<Head> = BTreeSet::new();
        if let Some(pr) = &v.pull_request {
            heads.extend(pr.heads.iter().copied());
        }
        heads.extend(self.remote);
        heads.extend(self.fresh());
        if heads.is_empty() {
            heads.extend(v.verified_head);
        }
        heads.into_iter().collect()
    }

    /// The heads the tracker can report: the remote branch head and the heads of the pull
    /// request, all of them pushed.
    fn pushed(&self) -> Vec<Head> {
        let mut heads: BTreeSet<Head> = BTreeSet::new();
        heads.extend(self.remote);
        if let Some(pr) = &self.model.view.pull_request {
            heads.extend(pr.heads.iter().copied());
        }
        heads.into_iter().collect()
    }
}

/// The input of `name` in `world`, every fact a guard reads holding, as [`base_input`] builds it,
/// except that the sender holds the checkout only while the issue is checked out.
fn input(world: &World, name: InputName) -> InputView {
    let mut input = base_input(name, world.source(), &world.model.view);
    input.sender_holds_checkout = world.model.view.checked_out;
    input
}

/// The kind and the input of `name`, taken as an input of its own name.
fn plain(world: &World, name: InputName) -> Action {
    Action::Input(InputKind::Input(name), input(world, name))
}

/// Every action of the modelled actors in `world`.
pub(crate) fn actions(world: &World, defect: Defect) -> Vec<Action> {
    let mut out = Vec::new();
    let v = &world.model.view;
    if v.state.is_terminal() {
        return out;
    }
    people(world, &mut out);
    if v.dispatch_open {
        results(world, &mut out);
    }
    tracker(world, defect, &mut out);
    if v.checked_out {
        let mut ended = input(world, InputName::SessionEndRequested);
        ended.lease_end_reached = true;
        out.push(Action::Input(InputKind::LeaseEnded, ended));
    }
    out
}

/// The actions of a person: a claim, a request of the current step, the merge gate approved or
/// rejected, the answers to the questions held, the unblocks, a stop and a change of status.
fn people(world: &World, out: &mut Vec<Action>) {
    let v = &world.model.view;
    out.push(plain(world, InputName::ClaimRequested));
    if v.step().is_some() {
        out.push(plain(world, InputName::StepRequested));
    }
    if v.state == IssueState::Step(IssueStep::Merge) && !v.merge_gate_passed {
        out.push(Action::ApproveMerge);
        out.push(plain(world, InputName::Approval));
    }
    for category in &world.model.questions {
        let built = v.state >= IssueState::Step(IssueStep::Build);
        for option in options(*category, v.pull_request.is_some(), built) {
            out.push(answer(world, *category, option));
        }
    }
    if world.model.no_unit_question_pending {
        out.push(answer(world, QuestionCategory::NeedsValidation, None));
    }
    for hold in &v.holds {
        if *hold != HoldReason::Question {
            let mut unblock = input(world, InputName::UnblockRequested);
            unblock.hold = Some(*hold);
            out.push(Action::Input(InputKind::HoldsInput, unblock));
        }
    }
    if v.holds.iter().any(|h| PERSON_REMOVES.contains(h)) {
        let mut unblock = input(world, InputName::UnblockRequested);
        unblock.hold = None;
        out.push(Action::Input(InputKind::HoldsInput, unblock));
    }
    out.push(plain(world, InputName::StopRequested));
    out.push(plain(world, InputName::StatusChangeRequested));
}

/// The options of an answer to a question of `category` (table Questions): `retry` or `stop` for
/// `repeated_failure`; `proceed`, `rebuild` at `build` or later (#359, decided by the maintainer
/// on 2026-12-19) and, while the issue has no pull request, `wait` for `lane_overlap`; free text
/// for the others.
fn options(
    category: QuestionCategory,
    has_pull_request: bool,
    built: bool,
) -> Vec<Option<AnswerOption>> {
    match category {
        QuestionCategory::RepeatedFailure => {
            vec![Some(AnswerOption::Retry), Some(AnswerOption::Stop)]
        }
        QuestionCategory::LaneOverlap => {
            let mut options = vec![Some(AnswerOption::Proceed)];
            if built {
                options.push(Some(AnswerOption::Rebuild));
            }
            if !has_pull_request {
                options.push(Some(AnswerOption::Wait));
            }
            options
        }
        QuestionCategory::Decision
        | QuestionCategory::IrreversibleAction
        | QuestionCategory::SecuritySensitiveAction
        | QuestionCategory::OutsideWorktree
        | QuestionCategory::BrokenPlan
        | QuestionCategory::MethodologyChoice
        | QuestionCategory::NeedsValidation
        | QuestionCategory::InvalidTrackerBlock => vec![None],
    }
}

/// An answer of `option` to the question of `category`, by a recorded approver.
fn answer(world: &World, category: QuestionCategory, option: Option<AnswerOption>) -> Action {
    let mut answer = input(world, InputName::Answer);
    answer.hold = Some(HoldReason::Question);
    answer.option = option;
    if let Some(q) = answer.question.as_mut() {
        q.category = category;
    }
    Action::Input(InputKind::HoldsInput, answer)
}

/// The results of the open dispatch of the current step.
fn results(world: &World, out: &mut Vec<Action>) {
    let v = &world.model.view;
    let Some(step) = v.step() else {
        return;
    };
    match step {
        IssueStep::Verify => {
            for head in world.result_heads() {
                for passed in [true, false] {
                    let mut result = input(world, InputName::VerificationResult);
                    result.dispatch_current = true;
                    result.head = Some(head);
                    result.verification_passed = passed;
                    result.checklist.answers = confirmations(world, TransitionId::I10);
                    out.push(Action::Input(
                        InputKind::Input(InputName::VerificationResult),
                        result,
                    ));
                }
            }
        }
        IssueStep::PullRequest => {
            for head in world.result_heads() {
                let mut result = completed(world, step);
                result.head = Some(head);
                out.push(Action::Input(
                    InputKind::StepResult(ResultOutcome::Completed),
                    result,
                ));
            }
        }
        IssueStep::Review => {
            for (last_lens, tally) in [
                (false, Tally::Covered),
                (true, Tally::Covered),
                (true, Tally::NeedsValidation),
                (true, Tally::Uncovered),
            ] {
                let mut result = completed(world, step);
                result.last_lens = last_lens;
                result.tally = Some(tally);
                result.agent = Some(VERIFIER);
                result
                    .checklist
                    .answers
                    .extend(confirmations(world, TransitionId::I13));
                out.push(Action::Input(
                    InputKind::StepResult(ResultOutcome::Completed),
                    result,
                ));
            }
        }
        IssueStep::Claim
        | IssueStep::Reanalysis
        | IssueStep::CounterReview
        | IssueStep::Checklist
        | IssueStep::Build
        | IssueStep::Merge => {
            out.push(Action::Input(
                InputKind::StepResult(ResultOutcome::Completed),
                completed(world, step),
            ));
        }
    }
    refutations(world, step, out);
    let mut question = completed(world, step);
    question.checklist.answers.clear();
    out.push(Action::Input(
        InputKind::StepResult(ResultOutcome::QuestionRaised),
        question,
    ));
    let mut failure = input(world, InputName::ExecutorFailure);
    failure.dispatch_current = true;
    out.push(Action::Input(
        InputKind::Input(InputName::ExecutorFailure),
        failure,
    ));
    let mut refused = completed(world, step);
    refused.schema_valid = false;
    let kind = if step == IssueStep::Verify {
        InputKind::Input(InputName::VerificationResult)
    } else {
        InputKind::StepResult(ResultOutcome::Completed)
    };
    if step == IssueStep::Verify {
        refused.input = InputName::VerificationResult;
    }
    out.push(Action::Input(kind, refused));
}

/// A completed result of the dispatch of `step` that checks every open item of the phases that
/// `step` checks (R69).
fn completed(world: &World, step: IssueStep) -> InputView {
    let mut result = input(world, InputName::StepResult);
    result.dispatch_current = true;
    result.agent = Some(AGENT);
    result.checklist.answers = world
        .model
        .view
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.state == ItemState::Open && checks_phase(step, i.phase))
        .map(|(at, _)| (at, Answer::Check))
        .collect();
    result
}

/// The items a result confirms at row `at`: the checked items whose confirmation is at that
/// row (table Evidence kinds, column Confirmed by).
fn confirmations(world: &World, at: TransitionId) -> Vec<(usize, Answer)> {
    world
        .model
        .view
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| {
            i.state == ItemState::Checked
                && confirmation(i.kind, i.phase).is_some_and(|c| c.at.contains(&at))
        })
        .map(|(at, _)| (at, Answer::Confirm))
        .collect()
}

/// The results of a verifier that refute one item another agent checked (R71), one per item.
fn refutations(world: &World, step: IssueStep, out: &mut Vec<Action>) {
    if !matches!(
        step,
        IssueStep::CounterReview | IssueStep::Checklist | IssueStep::Build | IssueStep::Review
    ) {
        return;
    }
    for (at, item) in world.model.view.items.iter().enumerate() {
        if matches!(item.state, ItemState::Checked | ItemState::Confirmed) {
            let mut result = completed(world, step);
            result.agent = Some(VERIFIER);
            result.checklist.answers.push((at, Answer::Refute));
            out.push(Action::Input(
                InputKind::StepResult(ResultOutcome::Completed),
                result,
            ));
        }
    }
}

/// The observations of the tracker, of pushed heads only, and the pushes outside the engine.
fn tracker(world: &World, defect: Defect, out: &mut Vec<Action>) {
    let v = &world.model.view;
    let recorded = v.recorded_head();
    // The branch of the issue exists from its first checkout (I1); before it nothing is pushed.
    let branch = v.state != IssueState::Open;
    if let Some(head) = world.remote.filter(|_| branch) {
        if v.pull_request.is_none() && world.model.closed.is_none() {
            for closes in [true, false] {
                let mut opened = input(world, InputName::PullRequestOpened);
                opened.head = Some(head);
                opened.closes_issue = closes;
                out.push(Action::Input(
                    InputKind::Input(InputName::PullRequestOpened),
                    opened,
                ));
            }
        }
        if (v.pull_request.is_some() || world.model.closed.is_some())
            && world.reported[0] != Some(head)
        {
            let mut sync = input(world, InputName::PullRequestSynchronized);
            sync.head = Some(head);
            out.push(Action::Input(
                InputKind::Input(InputName::PullRequestSynchronized),
                sync,
            ));
        }
        let changes_reported = world.reported[1] == Some(head);
        for (small, conflict) in [(true, 0), (false, 0), (false, 1), (false, 2)] {
            if changes_reported {
                break;
            }
            let mut changes = input(world, InputName::BranchChangesObserved);
            changes.head = Some(head);
            changes.tier_small = small;
            changes.status_change_unapproved = conflict == 1;
            changes.lane_overlap = conflict == 2;
            out.push(Action::Input(
                InputKind::Input(InputName::BranchChangesObserved),
                changes,
            ));
        }
    }
    for head in world.pushed() {
        if world.ci_ran.contains(&head) {
            continue;
        }
        for run in runs(v.checks.len()) {
            let mut checks = input(world, InputName::PullRequestChecksCompleted);
            checks.head = Some(head);
            checks.run = run;
            out.push(Action::Input(
                InputKind::Input(InputName::PullRequestChecksCompleted),
                checks,
            ));
        }
    }
    if let Some(head) = recorded {
        let mut review = input(world, InputName::PullRequestReviewSubmitted);
        review.head = Some(head);
        review.changes_requested = true;
        out.push(Action::Input(
            InputKind::Input(InputName::PullRequestReviewSubmitted),
            review,
        ));
        let mut merged = input(world, InputName::PullRequestMerged);
        merged.head = Some(head);
        out.push(Action::Input(
            InputKind::Input(InputName::PullRequestMerged),
            merged,
        ));
        out.push(plain(world, InputName::PullRequestClosed));
    }
    if let Some(closed) = &world.model.closed {
        let mut reopened = input(world, InputName::PullRequestReopened);
        reopened.head = world.remote.or(Some(closed.pull_request.head));
        reopened.reopens_closed_pull_request = true;
        out.push(Action::Input(
            InputKind::Input(InputName::PullRequestReopened),
            reopened,
        ));
    }
    out.push(plain(world, InputName::IssueClosed));
    out.push(plain(world, InputName::TrackerBlockInvalid));
    if defect == Defect::NothingPushed || !branch {
        return;
    }
    if let Some(head) = world.fresh() {
        out.push(Action::Push(head));
    }
    if let Some(pr) = &v.pull_request {
        for head in &pr.heads {
            if Some(*head) != world.remote {
                out.push(Action::Push(*head));
            }
        }
    }
}

/// The runs of the CI over `n` required checks: every check `success`, or one `failure`.
fn runs(n: usize) -> Vec<Vec<Option<CheckConclusion>>> {
    if n == 0 {
        return vec![Vec::new()];
    }
    let green = vec![Some(CheckConclusion::Success); n];
    let mut red = green.clone();
    if let Some(first) = red.first_mut() {
        *first = Some(CheckConclusion::Failure);
    }
    vec![green, red]
}
