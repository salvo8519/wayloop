//! The environment of the explorer (plan rule 10, Environment; task T16): what the actors
//! outside the engine can produce in a state of the model, and only that.
//!
//! - The agent and the engine produce results of the open dispatch: a completed result that
//!   checks the items of its phase, confirms or refutes those a verifier may, a question, an
//!   executor failure, and a result that its schema refuses; a verification passes, fails, or
//!   fails without reporting one of its checks (R27).
//! - The runtime produces the end of a lease of a checked-out issue; with the two sessions of the
//!   model ([`World::sessions`], task T16b), the runtime and the agents start sessions, end them
//!   with a hand-over or without one, renew and end their leases and submit late hand-overs
//!   (`sessions`), and a claim names the session that makes it.
//! - A person, a recorded approver, produces claims, requests of the current step, rejections and
//!   approvals of the merge gate, answers to the questions held with each of their options,
//!   unblocks (naming each hold, and naming none), stops and changes of status; an actor who is
//!   no recorded approver also approves the merge gate and answers each question, which E6 reads
//!   (task T16b). The approval of the merge gate and the answers to the questions are inputs of
//!   the gate machine beside the issue (`gates`): G2 or G4 resolves the gate, or G6 records
//!   `input_ignored`, and an answer that resolves its question is then the input of the issue
//!   (I32).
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
use super::super::holds;
use super::super::profiles::GateClass;
use super::super::transitions::{
    InputClass, InputKind, ResultOutcome, SessionPhase, Source, TransitionId,
};
use super::super::view::{
    Agent, Answer, AnswerOption, Head, HeldQuestion, InputView, ItemState, Tally,
};
use super::super::view::{IssueView, covered_by_reserve};
use super::model::{AGENT, RAISED, base_input};
use super::sessions::Sessions;
use super::step::Defect;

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
    pub(crate) model: IssueView,
    /// The head of the remote branch of the issue on the tracker, apart from the recorded head.
    pub(crate) remote: Option<Head>,
    /// The heads at which the CI has run the required checks.
    pub(crate) ci_ran: BTreeSet<Head>,
    /// The push that the tracker last reported, by `pull_request_synchronized` and by
    /// `branch_changes_observed`: each push is reported once.
    pub(crate) reported: [Option<Head>; 2],
    /// The two sessions of the model and the one holding the checkout; none for the model of
    /// T16, in which a session is always open and its lease ends on the issue alone.
    pub(crate) sessions: Option<Sessions>,
}

/// What an actor does: an input of the engine, a push outside the engine, an approval or an
/// answer on the gate machine beside the issue (G2 or G4, or G6 for an input that fails their
/// guards; the model of the issue reads the resolution of its merge gate as `merge_gate_passed`,
/// and takes a resolved answer as its own input), a claim by a session, or an input of a
/// session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    /// An input of the issue machine.
    Input(InputKind, InputView),
    /// A push of `Head` to the branch of the issue outside the engine: a new external head.
    Push(Head),
    /// An approval of the merge gate or an answer to a question of the issue, by a recorded
    /// approver or not.
    Gate(InputView),
    /// A claim of the issue by the session of a slot.
    Claim(usize, InputView),
    /// An input of the session of a slot.
    Session(usize, InputKind, InputView),
}

impl Action {
    /// Whether a person produces the action: an approval, an answer, an unblock, a stop, a
    /// change of status, the approval of the merge gate; and the observations of what a person
    /// does on the tracker, which the tracker only reports: a pull request closed, reopened,
    /// reviewed or merged, an issue closed, a tracker block edited into an invalid one (#359,
    /// decided by the maintainer on 2026-12-19).
    pub(crate) fn by_person(&self) -> bool {
        match self {
            Self::Gate(_) => true,
            Self::Push(_) | Self::Claim(..) | Self::Session(..) => false,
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
            Self::Push(_) | Self::Gate(_) | Self::Claim(..) | Self::Session(..) => false,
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
        Source::Issue(self.model.state)
    }

    /// Every head the world names, recorded, verified, remote, kept or seen.
    fn named_heads(&self) -> BTreeSet<Head> {
        let v = &self.model;
        let mut heads: BTreeSet<Head> = BTreeSet::new();
        if let Some(pr) = &v.pull_request {
            heads.extend(pr.heads.iter().copied());
        }
        if let Some(closed) = &v.closed_pull_request {
            heads.extend(closed.pull_request.heads.iter().copied());
            heads.extend(closed.pull_request.seen_checks.keys().copied());
        }
        heads.extend(v.verified_head);
        heads.extend(v.changed_paths_at);
        heads.extend(self.remote);
        if let Some(pr) = &v.pull_request {
            heads.extend(pr.seen_checks.keys().copied());
        }
        heads.extend(v.pending_checks.keys().copied());
        heads
    }

    /// A head no one has named yet, while the model has one left.
    fn fresh(&self) -> Option<Head> {
        let named = self.named_heads();
        (1..=HEADS).map(Head).find(|h| !named.contains(h))
    }

    /// The heads a result may name (item (a)): the recorded head, an earlier head of `heads`, an
    /// unpublished head and the remote branch head.
    fn result_heads(&self) -> BTreeSet<Head> {
        let mut heads = self.pushed();
        heads.extend(self.fresh());
        if heads.is_empty() {
            heads.extend(self.model.verified_head);
        }
        heads
    }

    /// The heads the tracker can report: the remote branch head and the heads of the pull
    /// request, all of them pushed.
    fn pushed(&self) -> BTreeSet<Head> {
        let mut heads: BTreeSet<Head> = BTreeSet::new();
        heads.extend(self.remote);
        if let Some(pr) = &self.model.pull_request {
            heads.extend(pr.heads.iter().copied());
        }
        heads
    }
}

/// The input of `name` in `world`, every fact a guard reads holding, as [`base_input`] builds it,
/// except that the sender holds the checkout only while the issue is checked out.
fn input(world: &World, name: InputName) -> InputView {
    let mut input = base_input(name, world.source(), &world.model);
    input.sender_holds_checkout = world.model.checked_out;
    input
}

/// The kind and the input of `name`, taken as an input of its own name.
fn plain(world: &World, name: InputName) -> Action {
    observed(input(world, name))
}

/// `input` taken as an input of its own name.
fn observed(input: InputView) -> Action {
    Action::Input(InputKind::Input(input.input), input)
}

/// Every action of the modelled actors in `world`.
pub(crate) fn actions(world: &World, defect: Defect) -> Vec<Action> {
    let mut out = Vec::new();
    let v = &world.model;
    if v.state.is_terminal() {
        return out;
    }
    people(world, &mut out);
    if v.dispatch_open {
        results(world, &mut out);
    }
    tracker(world, defect, &mut out);
    match &world.sessions {
        None => {
            if v.checked_out {
                out.push(Action::Input(InputKind::LeaseEnded, lease_ended(world)));
            }
        }
        Some(sessions) => sessions_inputs(world, sessions, &mut out),
    }
    out
}

/// The end of the lease of the session that holds the checkout, as the issue takes it (I31).
fn lease_ended(world: &World) -> InputView {
    let mut ended = input(world, InputName::SessionEndRequested);
    ended.lease_end_reached = true;
    ended
}

/// The inputs of the sessions: for each distinct slot, a start when its session is not open;
/// an end with a hand-over and one without, a renewal of its lease and the end of its lease when
/// it is open; a late hand-over when it is abandoned, allowed while no session holds the issue.
fn sessions_inputs(world: &World, sessions: &Sessions, out: &mut Vec<Action>) {
    for slot in sessions.distinct() {
        let holds = sessions.holder == Some(slot);
        let of_session = |name: InputName| {
            let mut i = input(world, name);
            i.session_holds_checkout = holds;
            i.sender_holds_checkout = holds;
            i
        };
        let phase = sessions.phases[slot];
        if phase == SessionPhase::Open {
            for carried in [true, false] {
                let mut end = of_session(InputName::SessionEndRequested);
                end.handover_carried = carried;
                out.push(Action::Session(
                    slot,
                    InputKind::Input(InputName::SessionEndRequested),
                    end,
                ));
            }
            let renewal = of_session(InputName::LeaseRenewalRequested);
            out.push(Action::Session(
                slot,
                InputKind::Input(InputName::LeaseRenewalRequested),
                renewal,
            ));
            let mut ended = lease_ended(world);
            ended.session_holds_checkout = holds;
            ended.sender_holds_checkout = holds;
            out.push(Action::Session(slot, InputKind::LeaseEnded, ended));
        } else {
            out.push(Action::Session(
                slot,
                InputKind::Input(InputName::SessionStartRequested),
                of_session(InputName::SessionStartRequested),
            ));
        }
        if phase == SessionPhase::Abandoned {
            let mut late = of_session(InputName::HandoverSubmitted);
            late.late_handover_allowed = sessions.holder.is_none();
            out.push(Action::Session(
                slot,
                InputKind::Input(InputName::HandoverSubmitted),
                late,
            ));
        }
    }
}

/// The actions of a person: a claim, a request of the current step, the merge gate approved or
/// rejected, the answers to the questions held, the unblocks, a stop and a change of status.
fn people(world: &World, out: &mut Vec<Action>) {
    let v = &world.model;
    match &world.sessions {
        None => out.push(plain(world, InputName::ClaimRequested)),
        Some(sessions) => {
            for slot in sessions.distinct() {
                let mut claim = input(world, InputName::ClaimRequested);
                claim.session_open = sessions.phases[slot] == SessionPhase::Open;
                out.push(Action::Claim(slot, claim));
            }
        }
    }
    if v.step().is_some() {
        let mut request = input(world, InputName::StepRequested);
        // The rule of the core (R28, R29; section Limits and budgets, Units).
        request.covered_by_reserve =
            covered_by_reserve(v.step(), v.state, v.counters.review_reserve_at_limit);
        out.push(observed(request));
    }
    if v.state == IssueState::Step(IssueStep::Merge) && !v.merge_gate_passed {
        for approver in [true, false] {
            let mut approval = input(world, InputName::Approval);
            approval.decision_approve = true;
            approval.actor_is_approver = approver;
            approval.gate = Some(GateClass::Merge(v.tier));
            out.push(Action::Gate(approval));
        }
        out.push(plain(world, InputName::Approval));
    }
    for category in v.questions.iter().filter_map(|q| match q {
        HeldQuestion::Of(category) => Some(category),
        HeldQuestion::NoCoverageUnit => None,
    }) {
        // Every option of every question with options: G4 refuses those outside its options.
        let options = AnswerOption::of(*category, v);
        if options.is_empty() {
            out.push(answer(world, *category, None));
        } else {
            for option in AnswerOption::ALL {
                out.push(answer(world, *category, Some(option)));
            }
        }
        // The answer of an actor who is no recorded approver (E6).
        let mut stranger = answer(world, *category, options.first().copied());
        if let Action::Gate(i) = &mut stranger {
            i.actor_is_approver = false;
        }
        out.push(stranger);
    }
    if v.no_unit_question_pending() {
        let mut no_unit = answer(world, QuestionCategory::NeedsValidation, None);
        if let Action::Gate(i) = &mut no_unit {
            i.gate = Some(GateClass::NoCoverageUnit);
        }
        out.push(no_unit);
    }
    for hold in &v.holds {
        if *hold != HoldReason::Question {
            let mut unblock = input(world, InputName::UnblockRequested);
            unblock.hold = Some(*hold);
            out.push(Action::Input(InputKind::HoldsInput, unblock));
        }
    }
    if v.holds
        .iter()
        .any(|h| holds::row_of(*h).is_some_and(|r| r.person_may_remove))
    {
        let mut unblock = input(world, InputName::UnblockRequested);
        unblock.hold = None;
        out.push(Action::Input(InputKind::HoldsInput, unblock));
    }
    out.push(plain(world, InputName::StopRequested));
    out.push(plain(world, InputName::StatusChangeRequested));
}

/// An answer of `option` to the question of `category`, by a recorded approver, on the gate of
/// the question.
fn answer(world: &World, category: QuestionCategory, option: Option<AnswerOption>) -> Action {
    let mut answer = input(world, InputName::Answer);
    answer.hold = Some(HoldReason::Question);
    answer.option = option;
    answer.gate = Some(GateClass::Question(category));
    if let Some(q) = answer.question.as_mut() {
        q.category = category;
    }
    Action::Gate(answer)
}

/// The results of the open dispatch of the current step.
fn results(world: &World, out: &mut Vec<Action>) {
    let v = &world.model;
    let Some(step) = v.step() else {
        return;
    };
    match step {
        IssueStep::Verify => {
            // A passing result, a failing one that reports every check, and a failing one that
            // omits a check, whose count R27 keeps (#505, decided by the orchestrator on
            // 2026-12-23).
            for head in world.result_heads() {
                for (passed, reports_every_check) in [(true, true), (false, true), (false, false)] {
                    let mut result = input(world, InputName::VerificationResult);
                    result.dispatch_current = true;
                    result.head = Some(head);
                    result.verification_passed = passed;
                    result.reports_every_check = reports_every_check;
                    result.checklist.answers = confirmations(world, TransitionId::I10);
                    out.push(observed(result));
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
    // A question of a category that R83 counts in `agent_questions`, and one of a category an
    // agent raises that it does not count (I27).
    for category in RAISED {
        let mut question = completed(world, step);
        question.checklist.answers.clear();
        if let Some(q) = question.question.as_mut() {
            q.category = category;
        }
        out.push(Action::Input(
            InputKind::StepResult(ResultOutcome::QuestionRaised),
            question,
        ));
    }
    let mut failure = input(world, InputName::ExecutorFailure);
    failure.dispatch_current = true;
    out.push(observed(failure));
    let mut refused = completed(world, step);
    refused.schema_valid = false;
    out.push(if step == IssueStep::Verify {
        refused.input = InputName::VerificationResult;
        observed(refused)
    } else {
        Action::Input(InputKind::StepResult(ResultOutcome::Completed), refused)
    });
}

/// A completed result of the dispatch of `step` that checks every open item of the phases that
/// `step` checks (R69).
fn completed(world: &World, step: IssueStep) -> InputView {
    let mut result = input(world, InputName::StepResult);
    result.dispatch_current = true;
    result.agent = Some(AGENT);
    result.checklist.answers = world
        .model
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

/// The results of a verifier that refute one item another agent checked (R71), one per item, each
/// completed and raising a question: I52 takes both before the row of its outcome.
fn refutations(world: &World, step: IssueStep, out: &mut Vec<Action>) {
    if !matches!(
        step,
        IssueStep::CounterReview | IssueStep::Checklist | IssueStep::Build | IssueStep::Review
    ) {
        return;
    }
    for (at, item) in world.model.items.iter().enumerate() {
        if matches!(item.state, ItemState::Checked | ItemState::Confirmed) {
            let mut result = completed(world, step);
            result.agent = Some(VERIFIER);
            result.checklist.answers.push((at, Answer::Refute));
            for outcome in [ResultOutcome::Completed, ResultOutcome::QuestionRaised] {
                out.push(Action::Input(
                    InputKind::StepResult(outcome),
                    result.clone(),
                ));
            }
        }
    }
}

/// The observations of the tracker, of pushed heads only, and the pushes outside the engine.
fn tracker(world: &World, defect: Defect, out: &mut Vec<Action>) {
    let v = &world.model;
    let recorded = v.recorded_head();
    // The branch of the issue exists from its first checkout (I1); before it nothing is pushed.
    let branch = v.state != IssueState::Open;
    if let Some(head) = world.remote.filter(|_| branch) {
        if v.pull_request.is_none() && v.closed_pull_request.is_none() {
            for closes in [true, false] {
                let mut opened = input(world, InputName::PullRequestOpened);
                opened.head = Some(head);
                opened.closes_issue = closes;
                out.push(observed(opened));
            }
        }
        if (v.pull_request.is_some() || v.closed_pull_request.is_some())
            && world.reported[0] != Some(head)
        {
            let mut sync = input(world, InputName::PullRequestSynchronized);
            sync.head = Some(head);
            out.push(observed(sync));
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
            out.push(observed(changes));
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
            out.push(observed(checks));
        }
    }
    if let Some(head) = recorded {
        let mut review = input(world, InputName::PullRequestReviewSubmitted);
        review.head = Some(head);
        review.changes_requested = true;
        out.push(observed(review));
        let mut merged = input(world, InputName::PullRequestMerged);
        merged.head = Some(head);
        out.push(observed(merged));
        out.push(plain(world, InputName::PullRequestClosed));
    }
    if let Some(closed) = &v.closed_pull_request {
        let mut reopened = input(world, InputName::PullRequestReopened);
        reopened.head = world.remote.or(Some(closed.pull_request.head));
        reopened.reopens_closed_pull_request = true;
        out.push(observed(reopened));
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
