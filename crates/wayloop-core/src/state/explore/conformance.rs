//! The conformance of `decide` and `apply` to the explored model (plan rule 10, Conformance;
//! tasks T6a to T7c): on the sequences that the actors of the explorer produce, `decide` on the
//! state, then `apply` of its events, then the projection of the state equals the view that the
//! model step gives for the same input, and the events recorded are those of the model step.
//!
//! The search runs breadth first from seed states on the state of the engine, not on the model:
//! at each state reached, every action of the environment of the explorer ([`actions`]) is
//! realised as a concrete input and decided. An action whose row is not built yet ends its
//! sequence; the rows built so far are those of [`BUILT`](super::super::decide::BUILT), and the
//! tasks that follow extend the set. Two checks per action:
//!
//! - the realised input means what the action of the explorer means: the selection of the core
//!   gives the same outcome on the projection of the realised input as on the view of the action;
//! - for a row, `decide` then `apply` give the projection that the model step gives on the
//!   projection of the state before, and the events in the order of the model step; for a
//!   refusal, `decide` refuses with the codes of the selection, in order, and records nothing.
//!
//! The seeds are states that the rows of later tasks reach, recorded with the events those rows
//! record: an issue released after its claim (I2), and an issue at `counter_review` after its
//! `reanalysis`, below and at the limit of turns (I3, I4). Every observation of the environment is
//! also realised with an `external_id` already recorded (I0), and an observation of a pull request
//! whose rows are built also with its payload and an `external_id` not recorded (T7a); an
//! observation that the table ignores with a code that `decide` builds is checked to record that
//! `input_ignored` alone, the issue unchanged.

use std::collections::BTreeSet;

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::event::values::SortedSet;
use wayloop_schemas::event::{Event, EventKind, EventPayload};
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::{ActorId, IssueNumber, ToolName};

use super::super::apply::apply;
use super::super::config::LimitKey;
use super::super::decide::tests::pull_request::{GateAt, merge_gate_at};
use super::super::decide::tests::refutations::{CHECKER, review_with_c1, with_c1};
use super::super::decide::tests::reports::at_step;
use super::super::decide::tests::steps::at_review;
use super::super::decide::tests::{
    BRANCH, ISSUE, Ledger, SESSION_A, SESSION_B, WORKTREE, at, at_counter_review, claim, command,
    configuration, items, ledger_of, number, ready, recorded_observation, release,
};
use super::super::decide::{BUILT, Decision, Input, Request, decide, is_built};
use super::super::model::State;
use super::super::selection::{Outcome, evaluate};
use super::super::transitions::{InputClass, InputKind, Record, Source, TransitionId};
use super::super::view::{InputView, IssueView, project_input, view_of};
use super::environment::{Action, World, actions};
use super::step::{Defect, step};

/// The decision under test: `decide`, or a decision with a planted defect.
type Decider = fn(&State, &Input, &Timestamp) -> Decision<Event<EventPayload>>;

/// What the conformance search found.
#[derive(Debug, Default)]
struct Report {
    /// The distinct states of the engine expanded.
    states: usize,
    /// The actions decided and compared.
    checked: usize,
    /// The rows taken, each once.
    rows: BTreeSet<TransitionId>,
    /// The refusals compared.
    refusals: usize,
    /// The observations ignored that were compared.
    ignored: usize,
    /// The differences, each with the sequence of inputs that reaches it.
    failures: Vec<String>,
    /// The observations left out because the class of the question `lane_overlap` is waived
    /// ([`LeftOut::Waived`]).
    waived: usize,
    /// The observations left out because their overlap is already asked
    /// ([`LeftOut::AlreadyAsked`]).
    already_asked: usize,
}

/// A seed: a ledger, and the session from which its commands are sent.
struct Seed {
    ledger: Ledger,
    session: &'static str,
}

/// The ledger at `verify` of the seeds: [`at_verify`](super::super::decide::tests::verify::at_verify)
/// with the `verify_checks` `docs` and `rust`, each counted once under R27, below a
/// `limits.same_failure` of 5 that the search does not reach.
fn counted_at_verify() -> Ledger {
    use super::super::decide::tests::verify::{at_verify, docs_and_rust};
    let mut ledger = at_verify(&[(LimitKey::SameFailure, 5)]);
    docs_and_rust(&mut ledger);
    if let Some(issue) = ledger.state.issues.get_mut(&number(ISSUE)) {
        for name in ["docs", "rust"] {
            let _before = issue.failures.insert(ToolName::new(name), 1);
        }
    }
    ledger
}

/// The seeds of the search.
fn seeds() -> Vec<Seed> {
    use wayloop_schemas::state::RiskTier;
    let mut released = ready();
    let first = claim(&mut released, SESSION_A);
    for event in decide(&released.state, &first, &at()).events {
        released.state = apply(released.state.clone(), &event);
        released.events.push(event);
    }
    release(&mut released);
    released.session(SESSION_B, "agent-2", "codex");
    // An issue at `review` whose task lost its coverage units after the claim (I46, AC103).
    let mut without_units = at_review(RiskTier::Substantial, &[]);
    without_units.state.plan.units.clear();
    vec![
        // An issue at `reanalysis`, `checklist` and `build` with no dispatch, so that the results
        // of I6, I8 and I9 are within the depth of the search; first, since a state is expanded
        // once, from the first seed that reaches it.
        Seed {
            ledger: at_step(IssueStep::Reanalysis, RiskTier::Substantial, &[]),
            session: SESSION_A,
        },
        Seed {
            ledger: at_step(IssueStep::Checklist, RiskTier::Substantial, &[]),
            session: SESSION_A,
        },
        Seed {
            ledger: at_step(IssueStep::Build, RiskTier::Substantial, &[]),
            session: SESSION_A,
        },
        // At `verify` with a `file`, a `test` and a `command` item checked, so that a passing
        // verification confirms items (I10); with the checks `docs` and `rust`, each failed once,
        // so that a verification that omits one keeps its count and one that passes it resets it
        // (R27; #505, decided by the maintainer on 2026-12-22).
        Seed {
            ledger: counted_at_verify(),
            session: SESSION_A,
        },
        // At the limit of the attempts, so that a failing verification takes I12 (R27).
        Seed {
            ledger: at_step(
                IssueStep::Build,
                RiskTier::Substantial,
                &[(LimitKey::Attempts, 1)],
            ),
            session: SESSION_A,
        },
        Seed {
            ledger: ready(),
            session: SESSION_A,
        },
        Seed {
            ledger: released,
            session: SESSION_B,
        },
        Seed {
            ledger: at_counter_review(&[]),
            session: SESSION_A,
        },
        Seed {
            ledger: at_counter_review(&[(LimitKey::TurnsPerIssue, 1)]),
            session: SESSION_A,
        },
        Seed {
            ledger: without_units,
            session: SESSION_A,
        },
        // An item checked at `reanalysis` by the agent of the session, refuted by the verifier of
        // `counter_review` (I52, back to `reanalysis`); an item checked at `build` by another
        // agent, refuted by the agent of `build`, below and at the limit of the attempts (I52
        // counting an attempt, and I12 in its place).
        Seed {
            ledger: with_c1(IssueStep::CounterReview, &[], ("claude", "agent-1")),
            session: SESSION_A,
        },
        // An item checked at `reanalysis` by another agent, refuted by the agent of `checklist`
        // (I52 from `checklist`, back to `reanalysis`).
        Seed {
            ledger: with_c1(IssueStep::Checklist, &[], CHECKER),
            session: SESSION_A,
        },
        Seed {
            ledger: with_c1(IssueStep::Build, &[], CHECKER),
            session: SESSION_A,
        },
        Seed {
            ledger: with_c1(IssueStep::Build, &[(LimitKey::Attempts, 1)], CHECKER),
            session: SESSION_A,
        },
        // An item checked at `checklist`, refuted by a verifier of `review` that raises a
        // question (I52 through I27, back to `checklist`).
        Seed {
            ledger: review_with_c1(),
            session: SESSION_A,
        },
        // No retry allowed, so that the first failure of a step holds the issue (I29).
        Seed {
            ledger: ledger_of(&configuration(&[(LimitKey::ExecutorRetries, 0)]), &items()),
            session: SESSION_A,
        },
        // A task whose `branch_type` the recorded policy does not hold, so that its first claim
        // is held at `open` (I56; #529, decided by the maintainer on 2026-12-26). A task without
        // `branch_type` under types that lack `feat` gives the same view (the fact
        // `Dim::BranchType` is one bit of the effective type), so a seed of it would reach no
        // state this one does not, since each view is expanded once; the case of `decide` is
        // `ac64_a_task_without_branch_type_is_held_when_the_recorded_types_lack_feat`.
        Seed {
            ledger: ledger_of(&configuration(&[]), &outside_the_policy()),
            session: SESSION_A,
        },
    ]
    .into_iter()
    .chain(pull_request_seeds())
    .collect()
}

/// The seeds with a pull request recorded, with the required checks `docs` and `rust` (T7a): at
/// `build` at its first head, for a push observed (I41), a run at the recorded head (I42) and at
/// a head not yet observed (I47); at `build` with an earlier head in `heads`, for a run at a stale
/// head (I23); at `pull_request` with its dispatch open and `verified_head` pushed and not yet
/// observed (I21, I49); at `pull_request` with no dispatch while `verified_head` is not in
/// `heads` (I51); at `review` at `verified_head`, for the changed paths and a push of another
/// head (I43); at `review` of the tier `small`, waiting for the changed paths at `verified_head`
/// (I48); at `pull_request` with no pull request recorded yet (I15).
fn pull_request_seeds() -> Vec<Seed> {
    use super::super::decide::tests::pull_request::with_pull_request_limited;
    use super::super::decide::tests::pull_request::{
        pull_request_dispatched, verified_at, with_pull_request,
    };
    let mut unpublished = with_pull_request(IssueStep::PullRequest, &['a']);
    verified_at(&mut unpublished, 'b');
    // At `pull_request` with no dispatch at `verified_head`, `docs` and `rust` each failed once
    // below a `limits.same_failure` of 5, so that a failed run counts one and resets the other
    // (I20, R27); and at the limit of the attempts, so that it takes I12.
    let mut counted = with_pull_request_limited(
        IssueStep::PullRequest,
        &['a'],
        &[(LimitKey::SameFailure, 5)],
    );
    verified_at(&mut counted, 'a');
    if let Some(issue) = counted.state.issues.get_mut(&number(ISSUE)) {
        for name in ["docs", "rust"] {
            let _before = issue.failures.insert(ToolName::new(name), 1);
        }
    }
    let mut at_limit =
        with_pull_request_limited(IssueStep::PullRequest, &['a'], &[(LimitKey::Attempts, 1)]);
    verified_at(&mut at_limit, 'a');
    // At `review` at `verified_head`, so that the changed paths and a push of another head
    // return the issue to `verify` (I43).
    let mut reviewed = with_pull_request(IssueStep::Review, &['a']);
    verified_at(&mut reviewed, 'a');
    // At `review` of the tier `small` with no dispatch, waiting for the changed paths at
    // `verified_head`, the head `a`, which is pushed and not yet observed on the pull request
    // recorded at the head `c`: the paths skip `review` (I48).
    let mut waiting = super::super::decide::tests::branch_changes::waiting_for_paths(
        wayloop_schemas::state::RiskTier::Small,
    );
    super::super::decide::tests::pull_request::pull_request_at(&mut waiting, &['c']);
    // At `pull_request` with its step completed and no pull request recorded yet, under a
    // policy with no required check: the pull request opened at `verified_head` is recorded,
    // linked or not (I15).
    let unopened =
        super::super::decide::tests::pull_request_opened::verified_without_a_pull_request(
            wayloop_schemas::state::RiskTier::Substantial,
            &[],
        );
    [
        unopened,
        reviewed,
        waiting,
        with_pull_request(IssueStep::Build, &['a']),
        with_pull_request(IssueStep::Build, &['a', 'b']),
        pull_request_dispatched(&['a'], 'b'),
        unpublished,
        counted,
        at_limit,
    ]
    .into_iter()
    .map(|ledger| Seed {
        ledger,
        session: SESSION_A,
    })
    .collect()
}

/// The concrete inputs of an action of the explorer in `ledger`, sent from `session`: one, or for
/// an observation that the rows built so far decide on its payload, the observation with its
/// payload and the same observation already recorded (I0); none for an action that the rows
/// built so far do not take as an input of its own name.
fn realise(ledger: &mut Ledger, session: &str, action: &Action) -> Vec<Input> {
    let Action::Input(_, view) = action else {
        return Vec::new();
    };
    let mut out: Vec<Input> = realise_one(ledger, session, action).into_iter().collect();
    out.extend(realise_observation(ledger, view));
    out
}

/// The concrete input of an action of the explorer in `ledger`, sent from `session`, or for an
/// observation the observation already recorded (I0); none for an action that the rows built so
/// far do not take as an input of its own name.
fn realise_one(ledger: &mut Ledger, session: &str, action: &Action) -> Option<Input> {
    let Action::Input(kind, view) = action else {
        return None;
    };
    if kind.class() == Some(InputClass::Result) {
        return realise_result(ledger, *kind, view);
    }
    let InputKind::Input(name) = kind else {
        return None;
    };
    match super::super::transitions::class(*name) {
        InputClass::Command if *name == InputName::ClaimRequested => Some(claim(ledger, session)),
        InputClass::Command if *name == InputName::StepRequested => {
            // A verifier that R49 and R81 admit, as the action of the explorer takes it: one that
            // has verified no lens of the issue yet, so that a second dispatch of `review` is not
            // refused for a verifier the first one used.
            let fresh = ledger
                .state
                .issues
                .get(&number(ISSUE))
                .map_or(0, |i| i.verifiers.len());
            let verifier = match view.step {
                Some(IssueStep::CounterReview | IssueStep::Review) => {
                    Some(wayloop_schemas::event::checklist::AgentIdentity {
                        executor: wayloop_schemas::value::ExecutorName::new("codex"),
                        holder: ActorId::new(format!("agent-{}", 9 + fresh)),
                    })
                }
                Some(_) | None => None,
            };
            // The lens that R49 expects of a dispatch of `review` (R8, R11), which the action of
            // the explorer takes as given: the order of the lenses and their refusal with
            // `lens_not_expected` are covered by the unit tests of `decide/tests/steps.rs`.
            let lens = (view.step == Some(IssueStep::Review))
                .then(|| {
                    let n = number(ISSUE);
                    let issue = ledger.state.issues.get(&n)?;
                    let tier = super::super::view::tiers(&ledger.state, n, issue).1;
                    super::super::view::expected_lens(tier, issue.lenses_completed)
                })
                .flatten();
            let request = Request {
                step: view.step,
                verifier,
                lens,
            };
            Some(command(ledger, *name, session, request))
        }
        InputClass::Command | InputClass::Result => None,
        // The approval of the merge gate, which the environment offers at `merge` only, is by a
        // recorded approver, which the tracker of a recorded observation is not: its rows (G2,
        // G3, I19) are built by T7b, which realises it.
        InputClass::Observation if *name == InputName::Approval => None,
        InputClass::Observation => Some(recorded_observation(*name)),
    }
}

/// The observation with its payload that means the observation action `view` of the explorer in
/// `ledger`, for the observations whose rows the first part of T7a builds (R37, R38): a
/// `pull_request_synchronized` at the head of the action, from the recorded head or, at the
/// recorded head, from a commit the issue never met; a `pull_request_checks_completed` at its head
/// with the conclusion of each required check the action reports; a review at its head that asks
/// for changes; the changed paths of the branch at its head ([`realise_changes`]); the reopen of
/// the pull request kept in `closed_pull_request` at its head (I26). Each with an
/// `external_id` not recorded; none for another observation, whose rows come later (I15, I53 and
/// the merge, T7b).
fn realise_observation(ledger: &Ledger, view: &super::super::view::InputView) -> Option<Input> {
    use super::super::decide::tests::pull_request::observation;
    use serde_json::json;
    use wayloop_schemas::event::EventPayload;
    let issue = ledger.state.issues.get(&number(ISSUE))?;
    // I25: the close of the recorded pull request, at its recorded head, which the model does
    // not name as a head of the input.
    if view.input == InputName::PullRequestClosed {
        let pr = issue.pull_request.as_ref()?;
        let recorded = commit_of(issue, pr.head)?;
        let payload = EventPayload::PullRequestClosed(
            serde_json::from_value(json!({"number": pr.number,
                "branch": BRANCH, "head_sha": recorded,
                "closed_at": "2027-01-15T17:41:00Z", "occurrence": 1}))
            .ok()?,
        );
        let id = format!("observation:closed:{}", ledger.events.len());
        return Some(observation(view.input, &id, payload));
    }
    let head = commit_of(issue, view.head?)?;
    let id = format!(
        "observation:{}:{}:{}",
        view.input.id(),
        ledger.events.len(),
        head.as_str()
    );
    // I15, I39: a pull request opened on the branch of the issue, whose body closes the issue
    // alone when the action says so, and no issue otherwise (`closing_issues`; (o) of T7a; Q1
    // of #515, decided by the maintainer on 2026-12-24).
    if view.input == InputName::PullRequestOpened {
        let closes: &[u64] = if view.closes_issue { &[ISSUE] } else { &[] };
        let payload = EventPayload::PullRequestOpened(
            serde_json::from_value(json!({"number": 32, "branch": BRANCH,
                "head_sha": head, "title": "Record a time entry", "closing_issues": closes}))
            .ok()?,
        );
        return Some(observation(view.input, &id, payload));
    }
    if view.input == InputName::BranchChangesObserved {
        return realise_changes(ledger, view, &id, &head);
    }
    // I26: the reopen of the pull request kept in `closed_pull_request`, at the head of the
    // action, the head of the branch on the tracker.
    if view.input == InputName::PullRequestReopened {
        let closed = issue.closed_pull_request.as_ref()?;
        let payload = super::super::decide::tests::pull_request::reopened_payload(
            closed.pull_request.number.get().get(),
            head.as_str(),
        )?;
        return Some(observation(view.input, &id, payload));
    }
    let pr = issue.pull_request.as_ref()?;
    let recorded = commit_of(issue, pr.head)?;
    let payload = if view.input == InputName::PullRequestSynchronized {
        let previous = if head == recorded {
            wayloop_schemas::hash::CommitSha::parse(&format!("{:040x}", 0xdead_u32))?
        } else {
            recorded
        };
        EventPayload::PullRequestSynchronized(
            serde_json::from_value(json!({"number": pr.number,
                "branch": BRANCH, "head_sha": head,
                "previous_head_sha": previous}))
            .ok()?,
        )
    } else if view.input == InputName::PullRequestChecksCompleted {
        let checks: Vec<serde_json::Value> = ledger
            .state
            .required_checks()
            .iter()
            .zip(&view.run)
            .filter_map(|(name, c)| c.map(|c| json!({"name": name, "conclusion": c})))
            .collect();
        EventPayload::PullRequestChecksCompleted(
            serde_json::from_value(json!({"number": pr.number, "head_sha": head,
                "suite": "ci", "checks": checks}))
            .ok()?,
        )
    } else if view.input == InputName::PullRequestReviewSubmitted
        && view.changes_requested
        // At `merge` the review is I19, whose guard reads the reviewer as a recorded approver,
        // which T7b realises with the approvals of the merge gate.
        && issue.state() != wayloop_schemas::state::IssueState::Step(IssueStep::Merge)
    {
        EventPayload::PullRequestReviewSubmitted(
            serde_json::from_value(json!({"number": pr.number, "head_sha": head,
                "reviewer": "maintainer", "state": "changes_requested"}))
            .ok()?,
        )
    } else {
        return None;
    };
    Some(observation(view.input, &id, payload))
}

/// The `branch_changes_observed` that means the action `view` of the explorer in `ledger`, at the
/// commit `head`, with the `external_id` `id` (I43, I48, I50, I53): one part, the path
/// `src/lib.rs` of the area of the task and no status change; for an action that R79 holds, an
/// unapproved status change, and for one that R85 holds, a path of another lane. None for an
/// action whose tier the policy of the ledger does not give to that path: the tier of the action
/// is a fact of the policy, read here by the projection of the realised input.
fn realise_changes(
    ledger: &Ledger,
    view: &super::super::view::InputView,
    id: &str,
    head: &wayloop_schemas::hash::CommitSha,
) -> Option<Input> {
    use super::super::decide::tests::branch_changes::changes_part;
    // R79: `SPEC-0003` of the plan superseded on the branch, a person transition that no
    // approval of the ledger allows. R85: a path of the lane `docs`, which the check of the
    // action gives an occupant ([`beside_an_occupied_lane`]).
    let status_changes = if view.status_change_unapproved {
        serde_json::json!([{"artifact": "SPEC-0003", "from": "approved", "to": "superseded"}])
    } else {
        serde_json::json!([])
    };
    let path = if view.lane_overlap {
        "docs/x.md"
    } else {
        "src/lib.rs"
    };
    let input = changes_part(id, head, (1, 1), &[path], &status_changes);
    let issue = ledger.state.issues.get(&number(ISSUE))?;
    let realised = project_input(&ledger.state, &input, issue);
    (realised.tier_small == view.tier_small).then_some(input)
}

/// The concrete result of a result action of the explorer for the open dispatch of the issue in
/// `ledger`, for the results that the rows built so far decide: an executor failure, a result
/// that fails its schema, a result of `claim` that reports the names of its checkout, and the
/// step report of an executor step other than `verify` and `review` (I6 to I9), a question of any
/// step (I27), a `verification_result` (I10 to I12) and a refutation that R71 admits for the agent
/// of the dispatch (I52); none for another result, whose rows come later (I13, I14, I38).
fn realise_result(
    ledger: &Ledger,
    kind: InputKind,
    view: &super::super::view::InputView,
) -> Option<Input> {
    use super::super::decide::tests::steps::{call, invalid, result_of};
    use super::super::results::Body;
    use super::super::transitions::ResultOutcome;
    let issue = ledger.state.issues.get(&number(ISSUE))?;
    let dispatch = issue.stage.dispatch()?;
    let at = dispatch.at.clone();
    let step = dispatch.step;
    if view.input == InputName::ExecutorFailure {
        let failure = Body::Failure(wayloop_schemas::event::machine::ExecutorError::Timeout);
        return Some(result_of(at, view.input, failure, Some(call(step.id()))));
    }
    if view.input == InputName::VerificationResult {
        let body = if view.schema_valid {
            realise_verification(issue, view)?
        } else {
            invalid()
        };
        return Some(result_of(at, view.input, body, None));
    }
    if view.input != InputName::StepResult {
        return None;
    }
    let outcome = if let InputKind::StepResult(outcome) = kind {
        outcome
    } else {
        ResultOutcome::Completed
    };
    let refutes = super::super::checklist::refutes_an_item(view);
    let body = if !view.schema_valid {
        invalid()
    } else if step == IssueStep::Claim && outcome == ResultOutcome::Completed {
        if !view.checkout_names_match {
            return None;
        }
        let checkout = issue.stage.checkout()?;
        Body::Claim {
            branch: checkout.branch.clone(),
            worktree: checkout.worktree.clone(),
        }
    } else if step == IssueStep::PullRequest && outcome == ResultOutcome::Completed {
        // I44: the result names the head the action names, required by its schema (T2b).
        let head = commit_of(issue, view.head?)?;
        Body::PullRequest(Box::new(
            serde_json::from_value(serde_json::json!({"schema_version": 1,
                "number": issue.pull_request.as_ref()?.number, "head_sha": head}))
            .ok()?,
        ))
    } else if outcome == ResultOutcome::Completed
        && (step == IssueStep::Review || !super::super::results::REPORTED_STEPS.contains(&step))
    {
        // A completed result of `review` is judged by the guards of I13, which read the votes of
        // SPEC-0008 (Q73), a refutation included; a result of `review` that raises a question
        // is judged by those of I27, which read none (I52 through I27).
        return None;
    } else {
        realise_report(ledger, issue, outcome, view)?
    };
    let carried = matches!(body, Body::Report(_)).then(|| call(step.id()));
    let input = result_of(at, view.input, body, carried);
    (!refutes || refutation_realisable(ledger, issue, &input)).then_some(input)
}

/// Whether the refutations of the realised result `input` are admitted by R71 for the agent of
/// the open dispatch of `issue`, as the verifier of the explorer's action always is: the dispatch
/// of a seed may be by the agent that checked an item, who may not refute it. The one rule of the
/// guard of I52 ([`refutations_admitted`](super::super::checklist::refutations_admitted)) on the
/// projection of the realised input.
fn refutation_realisable(
    ledger: &Ledger,
    issue: &super::super::model::Issue,
    input: &Input,
) -> bool {
    let realised = project_input(&ledger.state, input, issue);
    let view = view_of(&ledger.state, number(ISSUE), issue);
    super::super::checklist::refutations_admitted(&view, &realised)
}

/// The commit of the head `head` of the explorer in `issue`: the commit the issue met at that
/// index, or, for a head it has not met, a commit it never met, which the projection reads as the
/// next head it would meet (a fresh head of the explorer is named by no recorded fact either).
fn commit_of(
    issue: &super::super::model::Issue,
    head: super::super::view::Head,
) -> Option<wayloop_schemas::hash::CommitSha> {
    issue.sha_of(head).cloned().or_else(|| {
        wayloop_schemas::hash::CommitSha::parse(&format!("{:040x}", 0xfeed_u32 + head.0))
    })
}

/// The `verification_result` that means the action `view` of the explorer for the open dispatch
/// of `verify` of `issue` (R96): the head it names, every item due reported and passing, and the
/// checks of the dispatch: every one passing for a passing action; for a failing one that
/// reports every check, the first failing and the others passing; for a failing one that omits
/// a check (R27), the first omitted, the last failing and the others passing, which needs two
/// checks. None when the guards of R96 that the action reads do not hold, which the environment
/// never produces, or for an omission from a dispatch of one check.
fn realise_verification(
    issue: &super::super::model::Issue,
    view: &super::super::view::InputView,
) -> Option<super::super::results::Body> {
    use serde_json::json;
    use wayloop_schemas::state::EvidenceKind;
    // A passing verification that omits a check has no realisation: R78 refuses it.
    if !((view.reports_every_check || !view.verification_passed)
        && view.names_only_dispatch_checks
        && view.names_only_items_due)
    {
        return None;
    }
    let omits = !view.reports_every_check;
    let lists = issue.stage.dispatch()?.verify.as_ref()?;
    let names = lists.checks.items();
    if omits && names.len() < 2 {
        return None;
    }
    let failing_at = if omits { names.len() - 1 } else { 0 };
    let checks: Vec<serde_json::Value> = names
        .iter()
        .enumerate()
        .filter(|(at, _)| !(omits && *at == 0))
        .map(|(at, name)| {
            let failing = at == failing_at && !view.verification_passed;
            json!({"name": name, "conclusion": if failing { "failure" } else { "success" }})
        })
        .collect();
    let items: Vec<serde_json::Value> = lists
        .items_due
        .items()
        .iter()
        .map(|id| {
            let kind = issue
                .items
                .get(wayloop_schemas::state::document::item_index(*id))?
                .kind;
            Some(if kind == EvidenceKind::File {
                json!({"item": id.to_string(), "kind": "file", "present": true})
            } else {
                json!({"item": id.to_string(), "kind": "test",
                    "red_commit_ancestor_of_head": true, "red_commit_ancestor_of_base": false,
                    "at_red_commit": "failed", "at_head": "passed"})
            })
        })
        .collect::<Option<_>>()?;
    let head = commit_of(issue, view.head?)?;
    let result = serde_json::from_value(json!({"schema_version": 1, "head_sha": head,
        "checks": checks, "items": items}))
    .ok()?;
    Some(super::super::results::Body::Verification(Box::new(result)))
}

/// The step report that means the result action `view` of the explorer with `outcome`, for the
/// open dispatch of `issue`: its context, one ruling (the model records `ruling_recorded` once),
/// its marks, the question it raises, the objections of `counter_review`, and for a completed
/// `checklist` the items of `development` that cover the task (R24, R97), declared unchecked.
fn realise_report(
    ledger: &Ledger,
    issue: &super::super::model::Issue,
    outcome: super::super::transitions::ResultOutcome,
    view: &super::super::view::InputView,
) -> Option<super::super::results::Body> {
    use super::super::decide::tests::reports::{evidence, reported, ruling};
    use super::super::transitions::ResultOutcome;
    use super::super::view::Answer;
    use serde_json::{Value, json};
    let dispatch = issue.stage.dispatch()?;
    let step = dispatch.step;
    let context = if view.context_fresh {
        dispatch.at.clone()
    } else {
        wayloop_schemas::hash::DispatchRef::new(wayloop_schemas::hash::Sha256::from_digest(
            &[9; 32],
        ))
    };
    let mut answers = view.checklist.answers.clone();
    answers.sort_unstable();
    let marks: Vec<Value> = answers
        .iter()
        .map(|(at, answer)| {
            let item = format!("C{}", at + 1);
            match answer {
                Answer::Check => {
                    let kind = issue.items.get(*at).map_or("file", |i| i.kind.id());
                    json!({"item": item, "mark": "checked", "evidence": evidence(kind)})
                }
                Answer::Confirm => json!({"item": item, "mark": "confirmed"}),
                Answer::Refute => json!({"item": item, "mark": "refuted", "reason": "Wrong."}),
            }
        })
        .collect();
    let mut document = json!({"marks": marks});
    let counter_review = step == IssueStep::CounterReview;
    let objections = counter_review.then(|| {
        let mut objection = json!({"text": "The store is not named."});
        if view.objections_ruled {
            objection["ruling"] = ruling("K2");
        }
        json!([objection])
    });
    if !(counter_review && view.objections_ruled) {
        document["rulings"] = json!([ruling("K1")]);
    }
    if outcome == ResultOutcome::QuestionRaised {
        document["question"] = realise_question(ledger, view)?;
    } else if step == IssueStep::Checklist && view.cited_requirements_listed {
        document["declared"] = covering(ledger);
    }
    Some(reported(&context, outcome, &document, objections))
}

/// The question of the result action `view`: of its category, valid or not, its `redo_turns` at
/// the threshold of R83 or below it; none when no count is below a threshold of 0.
fn realise_question(
    ledger: &Ledger,
    view: &super::super::view::InputView,
) -> Option<serde_json::Value> {
    use super::super::decide::tests::reports::question;
    let asked = view.question?;
    let min = ledger
        .state
        .settings
        .as_ref()?
        .limits
        .question_min_redo_turns
        .get();
    let turns = if asked.redo_turns_at_threshold {
        min
    } else {
        min.checked_sub(1)?
    };
    let mut q = question(
        asked.category.id(),
        asked.category.takes_redo_turns().then_some(turns),
    );
    if !asked.valid {
        q["options"] = serde_json::json!([]);
        if let Some(q) = q.as_object_mut() {
            q.remove("recommendation");
        }
    }
    Some(q)
}

/// The items of `development` that a result of `checklist` declares, unchecked, so that the
/// checklist covers the task (R24, R97): one `test` item covering every unit of the task, and
/// one `requirement` item for each cited requirement without acceptance criteria.
fn covering(ledger: &Ledger) -> serde_json::Value {
    use serde_json::json;
    let Some(coverage) = task_coverage(&ledger.state) else {
        return json!([]);
    };
    let mut declared = Vec::new();
    if !coverage.units.is_empty() {
        declared.push(json!({"phase": "development", "kind": "test",
            "test": {"file": "tests/entries.rs", "name": "records_an_entry"},
            "covers": coverage.units}));
    }
    for requirement in coverage.bare() {
        declared.push(
            json!({"phase": "development", "kind": "requirement", "requirement": requirement}),
        );
    }
    json!(declared)
}

/// The coverage of the task of the issue of the tests.
fn task_coverage(state: &State) -> Option<super::super::view::Coverage> {
    let id = state.plan.tasks.get(&number(ISSUE))?;
    let task = state.plan.items.get(id)?;
    Some(super::super::view::coverage(state, task))
}

/// The target of an item of the world as its definition gives it: a check of `verify_checks`, a
/// path, a test covering every unit of the task, or a requirement the task cites.
fn target_of(
    state: &State,
    item: &super::super::view::ItemView,
) -> wayloop_schemas::event::checklist::ItemTarget {
    use wayloop_schemas::state::EvidenceKind;
    let coverage = task_coverage(state).unwrap_or_default();
    let mut target = serde_json::json!({"phase": item.phase, "kind": item.kind});
    let member = match item.kind {
        EvidenceKind::Command => serde_json::json!({"check": state
            .policy
            .as_ref()
            .and_then(|p| p.rules.verify_checks.items().first().cloned())}),
        EvidenceKind::File => serde_json::json!({"path": "src/lib.rs"}),
        EvidenceKind::Test => serde_json::json!({"test": {"file": "tests/entries.rs",
            "name": "records_an_entry"}, "covers": coverage.units}),
        EvidenceKind::Requirement => {
            serde_json::json!({"requirement": coverage.requirements.first()})
        }
    };
    if let (Some(target), Some(member)) = (target.as_object_mut(), member.as_object()) {
        for (key, value) in member {
            target.insert(key.clone(), value.clone());
        }
    }
    // A state built by hand, not a contract: a task without a unit gives its tests an empty
    // `covers`, which no definition could carry and which covers nothing.
    serde_json::from_value(target.clone()).unwrap_or_else(|_| {
        let mut without = target;
        if let Some(t) = without.as_object_mut() {
            t.insert("covers".to_owned(), serde_json::json!(["0003/R1/AC1"]));
        }
        serde_json::from_value(without).unwrap_or_else(|e| panic!("{e}"))
    })
}

/// Whether the kinds `found` are the events of the model step `expected`, in order: an event
/// the model records once, a group the model does not hold as any number of its events (the
/// artifact transitions as `artifact_status_changed`, the checklist events of a result as the
/// four kinds of R92), and `executor_call_recorded` only when the input carries a call ("when
/// carried", I28, I29), which the model does not hold.
fn same_events(expected: &[super::step::Leaf], found: &[EventKind], call_carried: bool) -> bool {
    use wayloop_schemas::event::Payload;
    use wayloop_schemas::event::checklist::{
        ChecklistItemChecked, ChecklistItemConfirmed, ChecklistItemRefuted, ChecklistItemsDefined,
    };
    let changed = <wayloop_schemas::event::machine::ArtifactStatusChanged as Payload>::KIND;
    let call = <wayloop_schemas::event::kinds::ExecutorCallRecorded as Payload>::KIND;
    let checklist = [
        ChecklistItemsDefined::KIND,
        ChecklistItemChecked::KIND,
        ChecklistItemConfirmed::KIND,
        ChecklistItemRefuted::KIND,
    ];
    let mut rest = found;
    for leaf in expected {
        if !call_carried && leaf.event.as_ref() == Some(&call) {
            continue;
        }
        // An event recorded for each item (`checklist_item_confirmed` of I10, by item
        // identifier): any number of it, none included, which the projection after `apply`
        // compares item by item.
        if let Some(kind) = leaf.event.as_ref().filter(|k| checklist.contains(k)) {
            while let Some((first, tail)) = rest.split_first() {
                if first != kind {
                    break;
                }
                rest = tail;
            }
            continue;
        }
        match &leaf.event {
            Some(kind) => match rest.split_first() {
                Some((first, tail)) if first == kind => rest = tail,
                Some(_) | None => return false,
            },
            None if *leaf.record == Record::ArtifactTransitions => {
                while let Some((first, tail)) = rest.split_first() {
                    if *first != changed {
                        break;
                    }
                    rest = tail;
                }
            }
            // The checklist events of a result (R92), or of another row that this row records
            // as its own (I17 of I16, the derived `command` items of `review`, R70).
            None if matches!(
                leaf.record,
                Record::ChecklistEvents | Record::ChecklistEventsOf(_)
            ) =>
            {
                while let Some((first, tail)) = rest.split_first() {
                    if !checklist.contains(first) {
                        break;
                    }
                    rest = tail;
                }
            }
            None => return false,
        }
    }
    rest.is_empty()
}

/// The view `found` with the counters of `model` where the model step leaves them to the search
/// (plan rule 10, Model): a counter that the input grew, a turn of an executor step or a counter
/// effect of the row, may stand at its limit or below it; every other counter is compared.
fn counters_left_to_the_search(
    mut found: IssueView,
    model: &super::step::Step,
    input: &Input,
) -> IssueView {
    use super::super::transitions::{Effect, counts_a_turn};
    let turn = model.applied.iter().any(|a| a.row.id == TransitionId::I3)
        && input.request.step.is_some_and(counts_a_turn);
    let expected = model.model.counters;
    let c = &mut found.counters;
    if turn {
        c.turns_at_limit = expected.turns_at_limit;
    }
    if dispatches_review(model, input) {
        c.review_reserve_at_limit = expected.review_reserve_at_limit;
    }
    if model.counted.contains(&Effect::AttemptPlusOne) {
        c.attempts_at_limit = expected.attempts_at_limit;
    }
    // A `step_completed` resets the retries (R23): whether 0 retries stand at the limit depends on
    // the limit, which the model does not hold; `counters_grown` compares the count itself.
    if model.counted.contains(&Effect::RetriesPlusOne) || completes(model) {
        c.retries_at_limit = expected.retries_at_limit;
    }
    if model.counted.contains(&Effect::AgentQuestionsPlusOne) {
        c.agent_questions_at_limit = expected.agent_questions_at_limit;
    }
    found
}

/// The counters of the issue that `decide` and `apply` grew otherwise than the model step counts
/// them: one turn for a dispatch of an executor step, one attempt, retry or question for each
/// counter effect of the row; none when they agree.
fn counters_grown(
    before: &super::super::model::Issue,
    after: &super::super::model::Issue,
    model: &super::step::Step,
    input: &Input,
) -> Option<String> {
    use super::super::transitions::{Effect, counts_a_turn};
    let turn = model.applied.iter().any(|a| a.row.id == TransitionId::I3)
        && input.request.step.is_some_and(counts_a_turn);
    let counted = |effect: Effect| u64::from(model.counted.contains(&effect));
    // R23: every `step_completed` resets the retries of the step.
    let retries_before = if completes(model) { 0 } else { before.retries };
    // A later pass of `review` starts its reserve again (section Limits and budgets, Units).
    let dispatches_before = if before.state() == after.state() {
        before.review_dispatches
    } else {
        0
    };
    let expected = [
        ("turns", before.turns + u64::from(turn), after.turns),
        (
            "review_dispatches",
            dispatches_before + u64::from(dispatches_review(model, input)),
            after.review_dispatches,
        ),
        (
            "attempt",
            before.attempt + counted(Effect::AttemptPlusOne),
            after.attempt,
        ),
        (
            "retries",
            retries_before + counted(Effect::RetriesPlusOne),
            after.retries,
        ),
        (
            "agent_questions",
            before.agent_questions + counted(Effect::AgentQuestionsPlusOne),
            after.agent_questions,
        ),
    ];
    expected
        .iter()
        .find(|(_, want, got)| want != got)
        .map(|(name, want, got)| format!("{name} is {got}, the model counts {want}"))
}

/// The counts of R27 by check after `apply` when they differ from those that the effects of the
/// model step give on the checks the realised input reports, in order: `failures_reset` resets
/// the checks reported `success`, `failures_counted` adds one to those reported otherwise, a check
/// not reported keeps its count, and `attempts_reset` resets every count (R27; #505, decided by
/// the maintainer on 2026-12-22). The checks are read from the input itself, not from the
/// verdict of the core, so that the reading of the core is compared with an independent one.
fn counts_by_check(
    before: &super::super::model::Issue,
    after: &super::super::model::Issue,
    model: &super::step::Step,
    input: &Input,
) -> Option<String> {
    use super::super::transitions::Effect;
    let reported = reported_checks(before, input);
    let mut want = before.failures.clone();
    for effect in &model.recounted {
        if *effect == Effect::AttemptsReset {
            want.clear();
        }
        for (name, passed) in &reported {
            if *effect == Effect::FailuresReset && *passed {
                let _reset = want.remove(name);
            } else if *effect == Effect::FailuresCounted && !*passed {
                *want.entry(name.clone()).or_insert(0) += 1;
            }
        }
    }
    (want != after.failures).then(|| {
        format!(
            "the counts of R27 are {:?}, the model counts {want:?}",
            after.failures
        )
    })
}

/// The checks that the realised input reports for the counts of R27, each with whether it passed,
/// read from the input itself, independently of the readings of the core: every check of a
/// `verification_result`, passing when `success`; for a run of the required checks, a required
/// check the run reports `success` passes and one it reports `failure` or `timed_out` fails
/// (R27, R38); a check it does not report or reports `cancelled` is in neither. For another
/// input, the conclusions recorded at the head of arrival before the input, which a chained row
/// of the checks reads as its run ([`arrival_checks`]); never the state after `apply`, the output
/// of the core.
fn reported_checks(before: &super::super::model::Issue, input: &Input) -> Vec<(ToolName, bool)> {
    use wayloop_schemas::event::EventPayload;
    use wayloop_schemas::event::kinds::CheckConclusion as K;
    if let Some(verified) = input.result.as_ref().and_then(|r| r.body.verification()) {
        return verified
            .checks
            .items()
            .iter()
            .map(|run| (run.name.clone(), run.conclusion == K::Success))
            .collect();
    }
    // A run reports its own conclusions; a row of the checks chained by another row (I22, I44)
    // reads the conclusions recorded at the head as its run (decided by the maintainer on
    // 2026-12-24). The runs of the explorer report only required checks, so `checks` holds only
    // those.
    let conclusions: Vec<(ToolName, K)> = match &input.payload {
        Some(EventPayload::PullRequestChecksCompleted(run)) => run
            .checks
            .items()
            .iter()
            .map(|c| (c.name.clone(), c.conclusion))
            .collect(),
        _chained => arrival_checks(before, input)
            .iter()
            .map(|(n, c)| (n.clone(), *c))
            .collect(),
    };
    conclusions
        .into_iter()
        .filter_map(|(name, c)| match c {
            K::Success => Some((name, true)),
            K::Failure | K::TimedOut => Some((name, false)),
            K::Cancelled => None,
        })
        .collect()
}

/// The conclusions recorded before the input at the head the issue arrives at: for a
/// `pull_request_synchronized` (I22), those kept at that head, in `seen_checks` when it was the
/// recorded head before, otherwise in `pending_checks`, none when neither holds it; for a
/// `pull_request_reopened` (I26), those of the pull request kept at the close: its `checks` at the
/// head of the close, and at another head as for a synchronisation of that pull request; for any
/// other input (I44), `checks` at the recorded head. Read from the state before the input, so
/// that the oracle of R27 stays independent of `apply`.
fn arrival_checks(
    before: &super::super::model::Issue,
    input: &Input,
) -> super::super::model::Checks {
    use wayloop_schemas::event::EventPayload;
    let kept_at = |pr: Option<&super::super::model::PullRequest>,
                   sha: &wayloop_schemas::hash::CommitSha| {
        let Some(head) = before.head_index.get(sha) else {
            return super::super::model::Checks::new();
        };
        pr.and_then(|pr| pr.seen_checks.get(head))
            .or_else(|| before.pending_checks.get(head))
            .cloned()
            .unwrap_or_default()
    };
    match &input.payload {
        Some(EventPayload::PullRequestSynchronized(sync)) => {
            kept_at(before.pull_request.as_ref(), &sync.head_sha)
        }
        Some(EventPayload::PullRequestReopened(reopened)) => {
            let Some(closed) = before.closed_pull_request.as_ref() else {
                return super::super::model::Checks::new();
            };
            if before.head_index.get(&reopened.head_sha) == Some(&closed.pull_request.head) {
                closed.checks.clone()
            } else {
                kept_at(Some(&closed.pull_request), &reopened.head_sha)
            }
        }
        _other => before.checks.clone(),
    }
}

/// Whether the model step dispatches `review`, which counts against the verification reserve.
fn dispatches_review(model: &super::step::Step, input: &Input) -> bool {
    model.applied.iter().any(|a| a.row.id == TransitionId::I3)
        && input.request.step == Some(IssueStep::Review)
}

/// Whether the model step records a `step_completed`.
fn completes(model: &super::step::Step) -> bool {
    let completed =
        <wayloop_schemas::event::machine::StepCompleted as wayloop_schemas::event::Payload>::KIND;
    model
        .records
        .iter()
        .any(|leaf| leaf.event.as_ref() == Some(&completed))
}

/// The head of the remote branch of the issue of `ledger` as the sequences take it, so that its
/// observations are within the search: none without a pull request; the verified head when it is
/// not in `heads`, as the step `pull_request` pushes it (I21); otherwise a head the issue has not
/// met, as after a push outside the engine (I41, I47).
fn remote_of(ledger: &Ledger) -> Option<super::super::view::Head> {
    let issue = ledger.state.issues.get(&number(ISSUE))?;
    // With no pull request recorded, the branch is at the head that `verify` verified, where
    // its pull request is opened (I15).
    let Some(pr) = issue.pull_request.as_ref() else {
        return issue.verified_head;
    };
    match issue.verified_head {
        Some(verified) if !pr.heads.contains(verified) => Some(verified),
        Some(_) | None => Some(issue.next_head()),
    }
}

/// The search of conformance from every seed, with `decider`, to `depth` inputs.
fn conform(decider: Decider, depth: usize) -> Report {
    let mut report = Report::default();
    let mut seen: BTreeSet<IssueView> = BTreeSet::new();
    for seed in seeds() {
        let mut frontier: Vec<(Ledger, Vec<String>)> = vec![(seed.ledger, Vec::new())];
        for _ in 0..depth {
            let mut next = Vec::new();
            for (mut ledger, path) in frontier {
                let n = number(ISSUE);
                let Some(view) = ledger.state.view(n) else {
                    continue;
                };
                if !seen.insert(view.clone()) {
                    continue;
                }
                report.states += 1;
                let world = World {
                    model: view.clone(),
                    remote: remote_of(&ledger),
                    ci_ran: BTreeSet::new(),
                    reported: [None; 2],
                    sessions: None,
                };
                for action in actions(&world, Defect::None) {
                    for input in realise(&mut ledger, seed.session, &action) {
                        let mut path = path.clone();
                        path.push(input.name.id().to_owned());
                        if let Some(reached) =
                            check(decider, &ledger, &input, &action, &mut report, &path)
                        {
                            next.push((reached, path));
                        }
                    }
                }
            }
            frontier = next;
        }
    }
    report
}

/// `ledger` with an active sprint whose other lane, `docs`, an issue occupies
/// ([`beside_the_lane_docs`](super::super::decide::tests::conflicts::beside_the_lane_docs)), so
/// that a changed path under `docs/` overlaps it (R85).
fn beside_an_occupied_lane(ledger: &Ledger) -> Ledger {
    let mut beside = ledger.clone();
    super::super::decide::tests::conflicts::beside_the_lane_docs(&mut beside, true);
    beside
}

/// The row of `found` and the input kind it takes the input as: a rejected result is taken by
/// I28 or I29 as a refused result, as the search takes it; none for an outcome of no row.
fn taken_as(found: &Outcome, input: &Input, on: InputKind) -> Option<(TransitionId, InputKind)> {
    match found {
        Outcome::Row(id) => Some((*id, on)),
        Outcome::Rejected { row, .. } => Some((
            *row,
            InputKind::Refused(super::super::transitions::ResultInput::of(input.name)),
        )),
        Outcome::Refused(_)
        | Outcome::Ignored(_)
        | Outcome::Reconciliation
        | Outcome::Unselected
        | Outcome::NotApplicable
        | Outcome::Ambiguous(_) => None,
    }
}

/// The two checks of one action in `ledger`; the ledger reached when a built row applied.
fn check(
    decider: Decider,
    ledger: &Ledger,
    input: &Input,
    action: &Action,
    report: &mut Report,
    path: &[String],
) -> Option<Ledger> {
    // R85: an action whose paths overlap another lane is decided beside a lane that another
    // issue occupies.
    let prepared;
    let ledger = if matches!(action, Action::Input(_, v) if v.lane_overlap) {
        prepared = beside_an_occupied_lane(ledger);
        &prepared
    } else {
        ledger
    };
    let Action::Input(_, explored) = action else {
        return None;
    };
    {
        match left_out(ledger, input, explored) {
            LeftOut::Waived => {
                report.waived += 1;
                return None;
            }
            LeftOut::AlreadyAsked => {
                report.already_asked += 1;
                return None;
            }
            LeftOut::Compared => {}
        }
    }
    check_in(decider, ledger, input, action, report, path)
}

/// Whether the conformance compares an observation, or why it leaves it out.
enum LeftOut {
    /// Compared.
    Compared,
    /// The class of the question `lane_overlap` is waived for the issue (G7, R62): `decide`
    /// refuses the observation until T7b builds the resolutions ((z) of T7a).
    Waived,
    /// The action of the explorer overlaps another lane, and the issue already holds a pending
    /// question for that lane and those paths, which the engine does not ask again ((bb) of
    /// T7a): the realised observation is not the action, whose model holds no lane and no path.
    AlreadyAsked,
}

/// Whether the conformance leaves the observation `input`, realised for the action `explored`,
/// out in `ledger`, and why; an observation it cannot judge is compared, never skipped. The predicates are written here, on the facts of the state and of
/// the action, and not read from `decide`: an observation that `decide` refuses for any other
/// reason is compared, and fails.
fn left_out(ledger: &Ledger, input: &Input, explored: &InputView) -> LeftOut {
    use super::super::model::GateStanding;
    use super::super::profiles::GateClass;
    use wayloop_schemas::state::QuestionCategory;
    let n = number(ISSUE);
    let (true, Some(issue), Some(EventPayload::BranchChangesObserved(observed))) = (
        explored.lane_overlap,
        ledger.state.issues.get(&n),
        &input.payload,
    ) else {
        return LeftOut::Compared;
    };
    // (bb): a pending question of the issue names a lane of the sprint and exactly the paths of
    // the observation under the path patterns of that lane.
    let lanes = ledger.state.plan.sprint.iter().flat_map(|s| &s.lanes);
    let under = |name: &ToolName| -> Vec<&wayloop_schemas::value::ProjectPath> {
        let patterns: Vec<&str> = lanes
            .clone()
            .filter(|lane| lane.name == *name)
            .flat_map(|lane| {
                lane.paths
                    .iter()
                    .map(wayloop_schemas::value::PathPattern::as_str)
            })
            .collect();
        observed
            .paths
            .items()
            .iter()
            .filter(|path| patterns.iter().any(|p| path.as_str().starts_with(p)))
            .collect()
    };
    let already_asked = issue
        .holds
        .keys()
        .filter_map(|(_, gate)| gate.as_ref())
        .filter_map(|gate| ledger.state.gates.get(gate))
        .filter(|gate| gate.standing == GateStanding::Pending)
        .filter_map(|gate| gate.overlap.as_ref())
        .any(|overlap| overlap.paths.iter().collect::<Vec<_>>() == under(&overlap.lane));
    if already_asked {
        return LeftOut::AlreadyAsked;
    }
    let view = view_of(&ledger.state, n, issue);
    let class = GateClass::Question(QuestionCategory::LaneOverlap);
    if view.person_gates.contains(&class) {
        LeftOut::Compared
    } else {
        LeftOut::Waived
    }
}

/// [`check`] of `input` in the ledger it is decided in.
fn check_in(
    decider: Decider,
    ledger: &Ledger,
    input: &Input,
    action: &Action,
    report: &mut Report,
    path: &[String],
) -> Option<Ledger> {
    let n: IssueNumber = number(ISSUE);
    let issue = ledger.state.issues.get(&n)?.clone();
    let view = view_of(&ledger.state, n, &issue);
    let realised = project_input(&ledger.state, input, &issue);
    let source = Source::Issue(view.state);
    let on = super::super::results::kind_of(input);
    let found = evaluate(source, on, &view, &realised);
    let Action::Input(_, explored) = action else {
        return None;
    };
    let mut explored = explored.clone();
    explored.external_id_recorded = realised.external_id_recorded;
    let meant = evaluate(source, on, &view, &explored);
    if found != meant {
        note(
            report,
            path,
            &format!("the realised input selects {found:?}, the action {meant:?}"),
        );
        return None;
    }
    let taken = taken_as(&found, input, on);
    // I12 is built only with the failing row it replaces (`is_built`).
    let failing = match super::super::selection::select(source, on, &view, &realised).as_slice() {
        [one] => one.failing,
        _none_or_more => None,
    };
    match found {
        Outcome::Row(_) | Outcome::Rejected { .. }
            if taken.is_some_and(|(id, _)| is_built(id, failing)) =>
        {
            let (id, kind) = taken?;
            let Some(model) = step(source, kind, &view, &realised) else {
                note(
                    report,
                    path,
                    &format!("the model step takes no row for {id:?}"),
                );
                return None;
            };
            if chains_a_row_not_built(&model) {
                return None;
            }
            let decision = decider(&ledger.state, input, &at());
            let events = match decision.refusal {
                None => decision.events,
                Some(refusal) => {
                    note(
                        report,
                        path,
                        &format!("decide refused the row {id:?}: {refusal:?}"),
                    );
                    return None;
                }
            };
            report.checked += 1;
            report.rows.insert(id);
            let kinds: Vec<EventKind> = events.iter().map(|e| e.kind.clone()).collect();
            let carried = input.result.as_ref().is_some_and(|r| r.call.is_some());
            if !same_events(&model.records, &kinds, carried) {
                note(
                    report,
                    path,
                    &format!("{id:?} recorded {kinds:?}, the model {:?}", model.records),
                );
            }
            let state = events.iter().fold(ledger.state.clone(), apply);
            if let Some(grown) = counters_grown(&issue, state.issues.get(&n)?, &model, input) {
                note(report, path, &format!("{id:?}: {grown}"));
            }
            if let Some(counts) = counts_by_check(&issue, state.issues.get(&n)?, &model, input) {
                note(report, path, &format!("{id:?}: {counts}"));
            }
            let after = state.view(n)?;
            if counters_left_to_the_search(after, &model, input) != model.model {
                note(
                    report,
                    path,
                    &format!("{id:?}: the projection after apply differs from the model step"),
                );
            }
            let mut events_after = ledger.events.clone();
            events_after.extend(events);
            Some(Ledger {
                state,
                commands: ledger.commands,
                events: events_after,
            })
        }
        other @ (Outcome::Row(_)
        | Outcome::Refused(_)
        | Outcome::Rejected { .. }
        | Outcome::Ignored(_)
        | Outcome::Reconciliation
        | Outcome::Unselected
        | Outcome::NotApplicable
        | Outcome::Ambiguous(_)) => {
            check_no_row(decider, ledger, input, other, report, path);
            None
        }
    }
}

/// The check of an action that takes no built row: a command that the table refuses, and an
/// observation that it ignores with a code that `decide` builds; nothing for another outcome.
fn check_no_row(
    decider: Decider,
    ledger: &Ledger,
    input: &Input,
    found: Outcome,
    report: &mut Report,
    path: &[String],
) {
    let class = super::super::transitions::class(input.name);
    match found {
        Outcome::Refused(codes) if class == InputClass::Command => {
            check_refusal(decider, ledger, input, &codes, report, path);
        }
        Outcome::Ignored(code)
            if super::super::pull_request::IGNORED_CODES.contains(&code)
                && class == InputClass::Observation =>
        {
            check_ignored(decider, ledger, input, &code, report, path);
        }
        Outcome::Row(_)
        | Outcome::Refused(_)
        | Outcome::Rejected { .. }
        | Outcome::Ignored(_)
        | Outcome::Reconciliation
        | Outcome::Unselected
        | Outcome::NotApplicable
        | Outcome::Ambiguous(_) => {}
    }
}

/// Whether the model step chains a row that `decide` does not build yet: a row chained by the row
/// taken is built too, the shared move of I39 apart, which is the step of `apply` after every
/// event (I22, I44).
fn chains_a_row_not_built(model: &super::step::Step) -> bool {
    model
        .applied
        .iter()
        .any(|a| a.by.is_some() && a.row.id != TransitionId::I39 && !is_built(a.row.id, None))
}

/// The check of a command that the table refuses: `decide` refuses it with the codes of the
/// selection, in order.
fn check_refusal(
    decider: Decider,
    ledger: &Ledger,
    input: &Input,
    codes: &[crate::Code],
    report: &mut Report,
    path: &[String],
) {
    report.checked += 1;
    report.refusals += 1;
    let decision = decider(&ledger.state, input, &at());
    if !decision.events.is_empty() {
        note(
            report,
            path,
            &format!(
                "decide recorded {:?} for a refused command",
                decision.events
            ),
        );
    }
    match decision.refusal {
        None => note(
            report,
            path,
            &format!("decide accepted an input the table refuses with {codes:?}"),
        ),
        Some(refusal) => {
            let given: Vec<_> = refusal.errors().map(|e| e.code().clone()).collect();
            if given != codes {
                note(
                    report,
                    path,
                    &format!("decide refused with {given:?}, the table with {codes:?}"),
                );
            }
        }
    }
}

/// The check of an observation that the table ignores (section Input classes): `decide` records
/// one `input_ignored` with the code of the selection and nothing else, and the issue after
/// `apply` projects to the view before it.
fn check_ignored(
    decider: Decider,
    ledger: &Ledger,
    input: &Input,
    code: &crate::Code,
    report: &mut Report,
    path: &[String],
) {
    report.checked += 1;
    report.ignored += 1;
    let decision = decider(&ledger.state, input, &at());
    if let Some(refusal) = decision.refusal {
        note(
            report,
            path,
            &format!("decide refused an observation the table ignores with {code}: {refusal:?}"),
        );
        return;
    }
    let ignored =
        <wayloop_schemas::event::machine::InputIgnored as wayloop_schemas::event::Payload>::KIND;
    let recorded = match decision.events.as_slice() {
        [one] if one.kind == ignored => {
            if let EventPayload::InputIgnored(p) = &one.payload {
                Some(p.code.clone())
            } else {
                None
            }
        }
        _none_or_more => None,
    };
    if recorded.as_ref() != Some(code) {
        note(
            report,
            path,
            &format!(
                "an observation ignored with {code} recorded {:?}",
                decision
                    .events
                    .iter()
                    .map(|e| e.kind.id())
                    .collect::<Vec<_>>()
            ),
        );
        return;
    }
    let n = number(ISSUE);
    let state = decision.events.iter().fold(ledger.state.clone(), apply);
    if state.view(n) != ledger.state.view(n) {
        note(
            report,
            path,
            &format!("an observation ignored with {code} changed the issue"),
        );
    }
}

/// Records the difference `what` with the sequence `path` that reaches it.
fn note(report: &mut Report, path: &[String], what: &str) {
    report.failures.push(format!("{what} after {path:?}"));
}

/// The depth of the search: deep enough for every built row from every seed.
const DEPTH: usize = 4;

/// The rows named by a list of failures: the identifier that leads each failure.
fn rows_of(failures: &[String]) -> BTreeSet<String> {
    failures
        .iter()
        .filter_map(|f| f.split([' ', ':']).next().map(str::to_owned))
        .collect()
}

/// The rows whose conformance fails at [`DEPTH`] under `decider`.
fn failing_rows(decider: Decider) -> BTreeSet<String> {
    rows_of(&conform(decider, DEPTH).failures)
}

#[test]
fn decide_and_apply_conform_to_the_model_on_the_explored_sequences() {
    let report = conform(decide, DEPTH);
    assert_eq!(report.failures, Vec::<String>::new());
    // I17 needs a profile that waives the merge, which no seed of the sequences holds; the
    // conformance on the explored worlds takes it under every configuration.
    let mut built = reachable_built();
    built.remove(&TransitionId::I17);
    assert_eq!(report.rows, built, "every built row is taken");
    assert!(report.refusals > 0);
    assert!(report.ignored > 0);
    // The measure of the search, kept here so that a change of the coverage is seen: the
    // distinct states expanded, the inputs compared, the refusals and the ignored observations
    // among them; one input more on 2026-12-23, the failed verification that omits a check
    // (#505); on 2026-12-23, the observations of a pull request from the seeds that record one
    // (T7a, first part): 350 states and 10,368 inputs more; on 2026-12-23, a failed required
    // check at `pull_request` below and at the limits of R27 (T7a, second part): 119 states and
    // 3,008 inputs more; the result of `pull_request` (I44) and the row of the checks it chains:
    // 23 states and 709 inputs more; a new head and a pull request opened at `pull_request`
    // (I22, I39, T7a part 2b): 106 states and 3,371 inputs more; the close of the pull request
    // (I25, with R16 and R36): 149 states, 1,816 inputs and 298 refusals more, the commands
    // refused while the hold `pull_request_closed` holds; on 2026-12-25, the rows of the merge
    // gate (I16, I54; T7a, third part, #515), whose `command` items of `review` and merge gate
    // the projection now compares: 3 states, 101 inputs and 6 refusals more; on 2026-12-26,
    // the seed of a task whose `branch_type` the policy does not hold (I56, #529): 2 states,
    // 10 inputs and 1 refusal more, the claim refused while the issue is held; on 2026-12-27,
    // the changed paths of the branch recorded from the seeds with a pull request (I50; T7a,
    // pull request 3c of #515), which reach the states with the paths at a head: 417 states,
    // 11,937 inputs, 559 refusals and 365 ignored observations more; the seed at `review` with
    // a pull request, whose changed paths and whose push of another head return it to `verify`
    // (I43): 80 states, 1,831 inputs, 148 refusals and 61 ignored observations more; the seed
    // at `review` of the tier `small` that waits for the changed paths at `verified_head`
    // (I48): 37 states, 770 inputs, 58 refusals and 27 ignored observations more; on
    // 2026-12-27, the conflicts of the changed paths (I53; T7a, pull request 3d of #515), an
    // unapproved status change and an overlap of another occupied lane, and the held states
    // they reach: 1,014 states, 30,935 inputs, 2,020 refusals and 887 ignored observations
    // more; on 2026-12-28, with the answers to (v) to (bb) of T7a: 478 observations whose
    // overlap is already asked are left out and counted, and none is left out for a waiver,
    // which no seed holds; on 2026-12-28, the pull request opened at `verified_head` (I15), from
    // the seed with none recorded and from every state whose branch is at its verified head: 162
    // states, 4,927 inputs, 315 refusals and 39 ignored observations more, 88 more overlaps
    // already asked; then, with the answer to (cc) of T7a (#515, decided by the maintainer on
    // 2026-12-28), the unlinked pull request of an issue already held for a reconciliation is
    // compared, and the held states it reaches: 7 states, 160 inputs, 14 refusals, 6 ignored
    // observations and 2 overlaps already asked more; on 2026-12-28, the reopen of a closed pull
    // request (I26; T7a, #515) and the states it reaches: 79 states, 2,864 inputs, 107 refusals,
    // 79 ignored observations and 10 overlaps already asked more.
    assert_eq!(
        (
            report.states,
            report.checked,
            report.refusals,
            report.ignored,
            report.waived,
            report.already_asked
        ),
        (2_625, 72_930, 4_452, 2_062, 0, 578)
    );
}

/// The plan of [`items`] with the `branch_type` `wip` on the task of the issue, a type that the
/// default policy recorded by `genesis` does not hold.
fn outside_the_policy() -> serde_json::Value {
    let mut plan = items();
    if let Some(task) = plan
        .as_array_mut()
        .and_then(|all| all.iter_mut().find(|i| i["issue"] == ISSUE))
    {
        task["branch_type"] = serde_json::json!("wip");
    }
    plan
}

/// `decide` with a planted defect: the claim reads no `branch_type` from the plan, so that a
/// task outside the policy falls back to `feat` and is checked out.
fn ignores_the_branch_type(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut state = state.clone();
    for item in state.plan.items.values_mut() {
        item.branch_type = None;
    }
    decide(&state, input, at)
}

#[test]
fn the_conformance_of_the_claim_outside_the_policy_fails_on_a_planted_defect() {
    // I56 (#529): a claim that falls back to `feat` records `checkout_acquired` where the model
    // holds the issue with `branch_type_outside_policy`.
    let found = failing_rows(ignores_the_branch_type);
    assert!(found.contains("I56"), "{found:?}");
}

/// `decide` with a planted defect: the last event of a claim is not recorded.
fn drops_the_last_event(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    if input.name == InputName::ClaimRequested {
        decision.events.pop();
    }
    decision
}

#[test]
fn the_conformance_fails_on_a_planted_defect() {
    let report = conform(drops_the_last_event, DEPTH);
    assert_ne!(report.failures, Vec::<String>::new());
}

/// `decide` with a planted defect: a question is opened without the hold that waits on it.
fn opens_a_question_without_its_hold(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    let blocked =
        <wayloop_schemas::event::machine::IssueBlocked as wayloop_schemas::event::Payload>::KIND;
    decision.events.retain(|e| e.kind != blocked);
    decision
}

/// `decide` with a planted defect: the first event of a result is not recorded.
fn drops_the_first_event_of_a_result(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    if input.result.is_some() && !decision.events.is_empty() {
        decision.events.remove(0);
    }
    decision
}

#[test]
fn the_conformance_of_the_rows_of_t6b_fails_on_a_planted_defect() {
    let unheld = failing_rows(opens_a_question_without_its_hold);
    assert!(
        unheld.contains("I46") && unheld.contains("I29"),
        "{unheld:?}"
    );
    let dropped = failing_rows(drops_the_first_event_of_a_result);
    assert!(
        dropped.contains("I5") && dropped.contains("I28") && dropped.contains("I29"),
        "{dropped:?}"
    );
    for row in [
        "I6", "I7", "I8", "I9", "I10", "I11", "I12", "I27", "I44", "I52",
    ] {
        assert!(dropped.contains(row), "{row}: {dropped:?}");
    }
    assert!(
        unheld.contains("I27") && unheld.contains("I12"),
        "{unheld:?}"
    );
    // I52 opens no question of its own: a question without its hold is seen on I52 only where I12
    // decides in its place, a refutation of an item checked at `build` at the limits of R27.
    assert!(unheld.contains("I52"), "{unheld:?}");
    // The checklist events are a group the model does not hold event by event: dropping them is
    // seen in the projection after `apply`, through the items that the result of `checklist`
    // declares (I8).
    let unlisted = failing_rows(drops_the_checklist_events);
    assert!(unlisted.contains("I8"), "{unlisted:?}");
    // The confirmations of a passing verification are events by item, any number of which the
    // events compare: dropping them is seen in the items after `apply` (I10).
    assert!(unlisted.contains("I10"), "{unlisted:?}");
    // The refutation is the one checklist event of a result that refutes an item: dropping it
    // leaves the issue where it was, which the projection after `apply` shows (I52).
    assert!(unlisted.contains("I52"), "{unlisted:?}");
    // The outcome `changes_requested` returns the issue to the step that checked the refuted
    // item; recorded as `completed`, it moves the issue forward instead (I52).
    assert!(
        failing_rows(completes_a_refuted_step).contains("I52"),
        "a refutation recorded as a completed step"
    );
}

/// `decide` with a planted defect: the `step_completed` of a refutation records the outcome
/// `completed`, so that the issue moves forward instead of returning to the work (I52).
fn completes_a_refuted_step(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    let completed =
        <wayloop_schemas::event::machine::StepCompleted as wayloop_schemas::event::Payload>::KIND;
    for event in &mut decision.events {
        if event.kind == completed
            && let EventPayload::StepCompleted(payload) = &mut event.payload
            && payload.outcome == wayloop_schemas::event::machine::StepOutcome::ChangesRequested
        {
            payload.outcome = wayloop_schemas::event::machine::StepOutcome::Completed;
        }
    }
    decision
}

/// `decide` with the lists of checks of each `attempt_failed` rewritten by `rewrite`, given the
/// checks of the open dispatch of `verify`: a planted defect of the counts of R27.
fn with_checks_rewritten(
    state: &State,
    input: &Input,
    at: &Timestamp,
    rewrite: fn(&mut wayloop_schemas::event::machine::AttemptFailed, &[ToolName]),
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    let dispatched: Vec<ToolName> = input
        .issue
        .and_then(|n| state.issues.get(&n))
        .and_then(|issue| issue.stage.dispatch())
        .and_then(|d| d.verify.as_ref())
        .map(|lists| lists.checks.items().to_vec())
        .unwrap_or_default();
    for event in &mut decision.events {
        if let EventPayload::AttemptFailed(payload) = &mut event.payload {
            rewrite(payload, &dispatched);
        }
    }
    decision
}

/// `decide` with a planted defect: the check that a failed verification omits is named as
/// passing, so that `apply` resets its count, as before #505.
fn resets_an_omitted_check(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    with_checks_rewritten(state, input, at, |payload, dispatched| {
        let failing = payload.failing_checks.items();
        let passing: Vec<ToolName> = dispatched
            .iter()
            .filter(|c| failing.binary_search(c).is_err())
            .cloned()
            .collect();
        payload.passing_checks = SortedSet::new(passing).expect("dispatch checks are sorted");
    })
}

/// `decide` with a planted defect: no check is named as passing, so no count is reset.
fn keeps_a_passing_check(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    with_checks_rewritten(state, input, at, |payload, _| {
        payload.passing_checks = SortedSet::default();
    })
}

/// `decide` with a planted defect: no check is named as failing, so no count grows.
fn counts_no_failing_check(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    with_checks_rewritten(state, input, at, |payload, _| {
        payload.failing_checks = SortedSet::default();
    })
}

#[test]
fn the_conformance_of_the_counts_of_r27_fails_on_a_planted_defect() {
    // R27 (#505, decided by the maintainer on 2026-12-22; the model, decided by the orchestrator
    // on 2026-12-23): an omitted check reset, a passing check kept and a failing check not
    // counted are each seen on I11.
    for decider in [
        resets_an_omitted_check as Decider,
        keeps_a_passing_check,
        counts_no_failing_check,
    ] {
        let failures = conform(decider, DEPTH).failures;
        assert!(
            failures
                .iter()
                .any(|f| f.starts_with("I11") && f.contains("the counts of R27")),
            "{failures:?}"
        );
    }
    // The same for a failed run of the required checks (I20; note (j) of T6b, the same meaning
    // decided by the maintainer on 2026-12-23): a passing check kept and a failing check not
    // counted are each seen on I20.
    for decider in [keeps_a_passing_check as Decider, counts_no_failing_check] {
        let failures = conform(decider, DEPTH).failures;
        assert!(
            failures
                .iter()
                .any(|f| f.starts_with("I20") && f.contains("the counts of R27")),
            "{failures:?}"
        );
    }
}

/// `decide` with a planted defect: the observed event of an observation is not recorded.
fn drops_the_observed_event(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    decision.events.retain(|e| e.kind.id() != input.name.id());
    decision
}

/// `decide` with a planted defect: an observation that skips a step does not record the skip.
fn drops_the_skip(state: &State, input: &Input, at: &Timestamp) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    if super::super::transitions::class(input.name) == InputClass::Observation {
        let skip = <wayloop_schemas::event::machine::StepCompleted as wayloop_schemas::event::Payload>::KIND;
        decision.events.retain(|e| e.kind != skip);
    }
    decision
}

/// `decide` with a planted defect: no `reconciliation_required` is recorded, so that a hold
/// `reconciliation_required` keeps no code.
fn drops_the_reconciliation(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    use wayloop_schemas::event::Payload;
    use wayloop_schemas::event::machine::ReconciliationRequired;
    let mut decision = decide(state, input, at);
    decision
        .events
        .retain(|e| e.kind != ReconciliationRequired::KIND);
    decision
}

/// `decide` with a planted defect: no `input_ignored` is recorded.
fn drops_input_ignored(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    let ignored =
        <wayloop_schemas::event::machine::InputIgnored as wayloop_schemas::event::Payload>::KIND;
    decision.events.retain(|e| e.kind != ignored);
    decision
}

/// `decide` with a planted defect: a check run records the conclusions of every check as
/// `success`, so that `checks` holds what the run did not report.
fn reports_every_check_green(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    for event in &mut decision.events {
        if let EventPayload::PullRequestChecksCompleted(run) = &mut event.payload {
            let green: Vec<wayloop_schemas::event::kinds::CheckRun> = state
                .required_checks()
                .into_iter()
                .map(|name| wayloop_schemas::event::kinds::CheckRun {
                    name,
                    conclusion: wayloop_schemas::event::kinds::CheckConclusion::Success,
                })
                .collect();
            run.checks = SortedSet::new(green).expect("the required checks are sorted");
        }
    }
    decision
}

#[test]
fn the_conformance_of_the_rows_of_t7a_fails_on_a_planted_defect() {
    // T7a, first part: each row of an observation of the pull request records its observed
    // event, which carries the head and the conclusions that `apply` reads.
    let dropped = failing_rows(drops_the_observed_event);
    for row in [
        "I15", "I20", "I21", "I22", "I23", "I39", "I41", "I42", "I43", "I47", "I48", "I49", "I50",
        "I51", "I53",
    ] {
        assert!(dropped.contains(row), "{row}: {dropped:?}");
    }
    // A run whose conclusions are rewritten is seen in the projection after `apply`, through
    // `checks` (I42, I49, I51), `seen_checks` (I23) or `pending_checks` (I47).
    let green = failing_rows(reports_every_check_green);
    for row in ["I23", "I42", "I47", "I49", "I51"] {
        assert!(green.contains(row), "{row}: {green:?}");
    }
    // I53 names each unapproved status change with `reconciliation_required`, whose code the
    // hold keeps (R79), and asks the question `lane_overlap` with `gate_opened` (R85).
    let unnamed = failing_rows(drops_the_reconciliation);
    assert!(unnamed.contains("I53"), "{unnamed:?}");
    // I15 names the pull request that does not close its issue (`pull_request_unlinked`).
    assert!(unnamed.contains("I15"), "{unnamed:?}");
    let unasked = failing_rows(drops_the_merge_gate_event);
    assert!(unasked.contains("I53"), "{unasked:?}");
    // I48 records the skip of `review` as `step_completed`, which moves the issue to
    // `pull_request`.
    let unskipped = failing_rows(drops_the_skip);
    assert!(unskipped.contains("I48"), "{unskipped:?}");
    // I23 records `input_ignored` after the run, and an ignored observation records it alone.
    let unignored = conform(drops_input_ignored, DEPTH).failures;
    assert!(
        unignored.iter().any(|f| f.starts_with("I23")),
        "{unignored:?}"
    );
    assert!(
        unignored
            .iter()
            .any(|f| f.starts_with("an observation ignored with no_effect recorded []")),
        "{unignored:?}"
    );
}

/// `decide` on `input`, with the events of a reopen that `keep` refuses dropped: the one form of
/// the planted defects of I26.
fn reopen_keeping(
    state: &State,
    input: &Input,
    at: &Timestamp,
    keep: fn(&EventPayload) -> bool,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    if input.name == InputName::PullRequestReopened {
        decision.events.retain(|e| keep(&e.payload));
    }
    decision
}

/// `decide` with a planted defect: a reopen records `pull_request_reopened` and the events of the
/// holds alone, none of the rows it chains (the row of a moved head, the move of R49, the row of
/// the checks).
fn chains_nothing_after_the_reopen(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    reopen_keeping(state, input, at, |p| {
        matches!(
            p,
            EventPayload::PullRequestReopened(_)
                | EventPayload::HoldRemoved(_)
                | EventPayload::IssueUnblocked(_)
        )
    })
}

/// `decide` with a planted defect: a reopen records no `pull_request_reopened`, so that its pull
/// request is not restored. Not [`drops_the_observed_event`], which drops the observed event of
/// every observation, the close before the reopen included, so that no explored sequence reaches
/// a reopen (#563, review: measured, the rows it fails on hold no I26).
fn drops_the_reopened_event(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    reopen_keeping(state, input, at, |p| {
        !matches!(p, EventPayload::PullRequestReopened(_))
    })
}

/// `decide` with a planted defect: a reopen records no `hold_removed` (R31).
fn reopens_without_hold_removed(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    reopen_keeping(state, input, at, |p| {
        !matches!(p, EventPayload::HoldRemoved(_))
    })
}

/// `decide` with a planted defect: a reopen records the events of the row of the checks twice, as
/// if the row of a moved head and I26 each chained one (#358, decided by the maintainer on
/// 2026-12-18: the checks are decided once for each input).
fn chains_the_checks_twice(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    if input.name == InputName::PullRequestReopened {
        let of_the_checks = |p: &EventPayload| {
            matches!(
                p,
                EventPayload::ChecklistItemsDefined(_)
                    | EventPayload::ChecklistItemChecked(_)
                    | EventPayload::ChecklistItemConfirmed(_)
                    | EventPayload::GateOpened(_)
                    | EventPayload::GateWaived(_)
                    | EventPayload::ReconciliationRequired(_)
                    | EventPayload::IssueBlocked(_)
                    | EventPayload::AttemptFailed(_)
            )
        };
        let twice: Vec<Event<EventPayload>> = decision
            .events
            .iter()
            .filter(|e| of_the_checks(&e.payload))
            .cloned()
            .collect();
        if let Some(last) = decision
            .events
            .iter()
            .rposition(|e| of_the_checks(&e.payload))
        {
            let after = last.saturating_add(1);
            let _none = decision.events.splice(after..after, twice);
        }
    }
    decision
}

/// `decide` with a planted defect: a reopen names in `hold_removed` the state the issue was in
/// before the input, not the state that the row of a moved head and the rows it chains leave it
/// in (R31: the final state of the input).
fn removes_the_hold_at_the_state_before(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    let before = state
        .issues
        .get(&number(ISSUE))
        .map(super::super::rules::Cycle::state);
    if let (InputName::PullRequestReopened, Some(before)) = (input.name, before) {
        for event in &mut decision.events {
            if let EventPayload::HoldRemoved(removed) = &mut event.payload {
                removed.issue_state = before;
            }
        }
    }
    decision
}

#[test]
fn the_conformance_of_the_reopen_fails_on_a_planted_defect() {
    // I26: the reopen records its observed event, which restores the pull request; the events of
    // the rows it chains, which the model records as the column Recorded of I26 says, the row of
    // the checks once (#358); and `hold_removed` for the hold of the close, at the final state of
    // the input (R31).
    for decider in [
        drops_the_reopened_event as Decider,
        chains_nothing_after_the_reopen,
        reopens_without_hold_removed,
        chains_the_checks_twice,
        removes_the_hold_at_the_state_before,
    ] {
        let found = failing_rows(decider);
        assert!(found.contains("I26"), "{found:?}");
    }
}

#[test]
fn the_conformance_of_the_rows_at_merge_fails_on_a_planted_defect() {
    // (p) of T7a: at `merge` a failed required check (I20), a new head (I39) and the close of
    // the pull request (I25; R16 and R36, reading confirmed by the orchestrator on 2026-12-24)
    // withdraw the pending or the approved merge gate, which the model records as
    // `gate_withdrawn` under the clause `merge_gate_to_withdraw`; a waived gate records none.
    // I22 at `merge` is reached by no world (the recorded head is `verified_head` there) and is
    // covered by its hand cases.
    let failures = |decider: Decider| -> Vec<String> {
        let mut out = Breadth::default();
        for configuration in super::search::Configuration::all() {
            let base = base(&configuration);
            let mut seen = BTreeSet::new();
            if let Some(world) = merge_world(configuration) {
                search_from(decider, &base, world, 1, &mut seen, &mut out);
            }
        }
        out.report.failures
    };
    let failing = |decider: Decider| rows_of(&failures(decider));
    assert_eq!(failures(decide), Vec::<String>::new());
    let dropped = failing(drops_gate_withdrawn);
    for row in ["I20", "I25", "I39"] {
        assert!(dropped.contains(row), "{row}: {dropped:?}");
    }
    let waived = failing(withdraws_a_waived_gate);
    for row in ["I20", "I25", "I39"] {
        assert!(waived.contains(row), "{row}: {waived:?}");
    }
}

/// `decide` with a planted defect: no merge gate is withdrawn.
fn drops_gate_withdrawn(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    decision.events.retain(|e| e.kind.id() != "gate_withdrawn");
    decision
}

/// `decide` with a planted defect: a waived merge gate is taken as approved, so that its return
/// from `merge` withdraws a gate it never opened.
fn withdraws_a_waived_gate(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    use super::super::model::MergeGate;
    let mut state = state.clone();
    if let Some(issue) = state.issues.get_mut(&number(ISSUE))
        && issue.merge_gate == MergeGate::Waived
    {
        merge_gate_at(&mut state, GateAt::Approved);
    }
    decide(&state, input, at)
}

/// `decide` with a planted defect: the checklist events of a result are not recorded.
fn drops_the_checklist_events(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    decision
        .events
        .retain(|e| !e.kind.id().starts_with("checklist_item"));
    decision
}

/// The built rows that some explored sequence reaches: every row of [`BUILT`] but I54, which R70
/// makes unreachable (an item neither confirmed nor dropped at `pull_request`, which E9 checks),
/// covered by its hand cases (AC121).
fn reachable_built() -> BTreeSet<TransitionId> {
    BUILT
        .iter()
        .copied()
        .filter(|id| *id != TransitionId::I54)
        .collect()
}

/// `decide` with a planted defect: the merge gate opened or waived by I16 or I17 is not recorded.
fn drops_the_merge_gate_event(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Decision<Event<EventPayload>> {
    let mut decision = decide(state, input, at);
    decision
        .events
        .retain(|e| !matches!(e.kind.id(), "gate_opened" | "gate_waived"));
    decision
}

#[test]
fn the_conformance_of_the_merge_gate_rows_fails_on_a_planted_defect() {
    // I16 (T7a, third part, #515): a run of the required checks at `verified_head` confirms the
    // `command` items of `review` and opens the merge gate; dropping the checklist events or the
    // event of the gate fails on I16 on the explored sequences. I17, which needs a profile that
    // waives the merge, is compared on the explored worlds under every configuration, and the
    // payload of its `gate_waived` is checked by the hand case
    // `ac1_i17_waives_the_merge_gate_under_the_profile_with_the_items_confirmed`; I54 is
    // reached by no world, since R70 confirms every item before `pull_request` (E9 checks it),
    // and is covered by its hand cases.
    for decider in [
        drops_the_checklist_events as Decider,
        drops_the_merge_gate_event,
    ] {
        let found = failing_rows(decider);
        assert!(found.contains("I16"), "{found:?}");
    }
}

#[test]
fn the_genesis_conforms_to_the_initial_world_of_the_explorer() {
    // The state after `genesis` of the default configuration, the plan and an open session: the
    // facts of the initial world that the configuration and the plan give, under the effective
    // set that the default of R53 records (the merge of the tier `small` waived).
    let ledger = ready();
    let Some(found) = ledger.state.view(number(ISSUE)) else {
        panic!("the plan lists the issue of the tests");
    };
    let gates = super::model::PERSON_GATES
        .iter()
        .position(|set| *set == found.person_gates);
    assert_eq!(
        gates,
        Some(1),
        "the default of R53 is a configuration of plan rule 10"
    );
    let initial = super::search::Configuration {
        gates: 1,
        tier: found.tier,
        checks: false,
        no_coverage_unit: false,
        security_sensitive: false,
    }
    .initial()
    .model;
    assert_eq!(found.state, initial.state);
    assert_eq!(found.checked_out, initial.checked_out);
    assert_eq!(found.dispatch_open, initial.dispatch_open);
    assert_eq!(found.holds, initial.holds);
    assert_eq!(found.counters, initial.counters);
    assert_eq!(found.readiness, initial.readiness);
    assert_eq!(found.budget_available, initial.budget_available);
    assert_eq!(found.no_coverage_unit, initial.no_coverage_unit);
}

/// The facts of an issue that the rows built so far read or change, on which the realised state
/// and the explored world are compared (plan rule 10, Conformance).
fn facts(v: &IssueView) -> impl PartialEq + std::fmt::Debug {
    (
        (v.state, v.checked_out, v.dispatch_open, v.holds.clone()),
        (
            v.pull_request.clone(),
            v.closed_pull_request.clone(),
            v.verified_head,
            v.changed_paths_at,
        ),
        (v.checks.clone(), v.pending_checks.clone()),
        (v.items.clone(), v.items_due.clone(), v.counters),
        (
            v.base_moved,
            v.awaited_lane,
            v.no_coverage_unit,
            v.no_unit_acknowledged,
        ),
        (v.readiness, v.budget_available, v.person_gates.clone()),
    )
}

/// The ledger of `configuration` of plan rule 10 at `open`: its policy (the effective set, the
/// tier of the area, the required checks) recorded by `genesis`, the plan and the session A.
fn base(configuration: &super::search::Configuration) -> Ledger {
    use super::super::decide::tests::{configuration as with_limits, items, ledger_of};
    let mut c = with_limits(&[]);
    let policy = c.policy.get_or_insert_default();
    if configuration.gates == 0 {
        policy.waived_gates = Some(Vec::new());
    }
    if let Some(area) = policy.areas.iter_mut().flatten().next() {
        area.tier = configuration.tier;
    }
    if configuration.checks {
        policy.required_checks = Some(vec![
            wayloop_schemas::value::ToolName::new("docs"),
            wayloop_schemas::value::ToolName::new("rust"),
        ]);
    }
    ledger_of(&c, &items())
}

/// The fact of I56 in `state`: when `outside`, the task of the issue names `wip`, a type that the
/// default policy recorded by the seeds does not hold (#529).
fn realise_branch_type(state: &mut State, outside: bool) {
    if !outside {
        return;
    }
    for item in state.plan.items.values_mut() {
        if item.issue == Some(number(ISSUE)) {
            item.branch_type = Some(wayloop_schemas::value::PolicyName::new("wip"));
        }
    }
}

/// The state of `base` with the issue in the facts of `world` that the built rows read, set
/// field by field; the plan, the policy and the sessions of `base` unchanged.
fn realise_world(base: &Ledger, world: &World) -> Ledger {
    use super::super::model::{ChangedPaths, Checkout, Checks, Dispatch, Hold};
    use super::super::rules::Cycle;
    let v = &world.model;
    let mut ledger = Ledger {
        state: base.state.clone(),
        commands: base.commands,
        events: Vec::new(),
    };
    realise_branch_type(&mut ledger.state, v.branch_type_outside_policy);
    let required = ledger.state.required_checks();
    let checks = |conclusions: &[Option<wayloop_schemas::event::kinds::CheckConclusion>]| {
        required
            .iter()
            .zip(conclusions)
            .filter_map(|(name, c)| c.map(|c| (name.clone(), c)))
            .collect::<Checks>()
    };
    let Some(limits) = ledger.state.settings.as_ref().map(|s| s.limits.clone()) else {
        return ledger;
    };
    let (agent, targets) = agent_and_targets(&mut ledger.state, v);
    let Some(issue) = ledger.state.issues.get_mut(&number(ISSUE)) else {
        return ledger;
    };
    issue.enter(v.state);
    realise_names(issue, v);
    if v.checked_out {
        issue.stage.set_checkout(Some(Checkout {
            holder: ActorId::new("agent-1"),
            session: Some(wayloop_schemas::value::SessionId::new(SESSION_A)),
            executor: wayloop_schemas::value::ExecutorName::new("claude"),
            branch: ToolName::new(BRANCH),
            worktree: ToolName::new(WORKTREE),
        }));
    }
    for reason in &v.holds {
        issue.holds.insert((*reason, None), Hold { code: None });
    }
    issue.turns = if v.counters.turns_at_limit {
        limits.turns_per_issue.get().get()
    } else {
        0
    };
    issue.attempt = if v.counters.attempts_at_limit {
        limits.attempts.get().get()
    } else {
        1
    };
    issue.retries = if v.counters.retries_at_limit {
        limits.executor_retries.get()
    } else {
        0
    };
    issue.review_dispatches = if v.counters.review_reserve_at_limit {
        super::super::view::review_reserve(v.tier, limits.executor_retries.get())
    } else {
        0
    };
    issue.agent_questions = if v.counters.agent_questions_at_limit {
        limits.questions_per_issue.get()
    } else {
        0
    };
    issue.base_moved = v.base_moved;
    issue.awaited_lane = v
        .awaited_lane
        .then(|| wayloop_schemas::value::ToolName::new("core"));
    realise_heads(issue, v, &checks);
    issue.verified_head = v.verified_head;
    issue.changed_paths = v.changed_paths_at.map(|head| ChangedPaths {
        head,
        paths: BTreeSet::from([wayloop_schemas::value::ProjectPath::new("src/lib.rs")]),
    });
    issue.checks = checks(&v.checks);
    issue.items = v.items.clone();
    issue.item_targets = targets;
    issue.items_due = v.items_due.clone();
    // The dispatch, after the items, so that a dispatch of `verify` lists what its
    // `step_started` lists (R96).
    if let (true, Some(step)) = (v.dispatch_open, v.step()) {
        let hash = wayloop_schemas::hash::Sha256::from_digest(&[7; 32]);
        let verify = (step == IssueStep::Verify)
            .then(|| super::super::decide::verify_lists(ledger.state.policy.as_ref(), issue).ok())
            .flatten();
        issue.stage.set_dispatch(Dispatch {
            at: wayloop_schemas::hash::DispatchRef::new(hash),
            step,
            lens: None,
            session: Some(wayloop_schemas::value::SessionId::new(SESSION_A)),
            agent: Some(agent),
            verify,
        });
    }
    issue.pull_request_pass_completed = v.pull_request_pass_completed;
    // R49: the acknowledgement of a task with no coverage unit, which the move of R49 reads at the
    // removal of the last hold (I26).
    issue.no_unit_acknowledged = v.no_unit_acknowledged;
    realise_merge_gate(&mut ledger.state, v);
    if v.no_coverage_unit {
        ledger.state.plan.units.clear();
    }
    ledger
}

/// The names that the first claim of the issue derived, for a world past `open`: the branch that
/// a pull request of the issue is read against (I15) and its worktree.
fn realise_names(issue: &mut super::super::model::Issue, v: &IssueView) {
    if v.state != wayloop_schemas::state::IssueState::Open {
        issue.names = Some((ToolName::new(BRANCH), ToolName::new(WORKTREE)));
    }
}

/// The merge gate of the world, by the one realisation of the tests ([`merge_gate_at`]), as the
/// view holds it: waived, opened and approved, opened and pending, or no gate, as before `merge`
/// and after a withdrawal at `merge` (I25; review of #515).
fn realise_merge_gate(state: &mut State, v: &IssueView) {
    let gate = if v.merge_gate_waived {
        GateAt::Waived
    } else if v.merge_gate_opened && v.merge_gate_passed {
        GateAt::Approved
    } else if v.merge_gate_opened {
        GateAt::Pending
    } else {
        return;
    };
    merge_gate_at(state, gate);
}

/// The agent of the dispatch of the world, met by the state as `step_started` meets it, and the
/// targets of its items as their definitions give them.
fn agent_and_targets(
    state: &mut State,
    v: &IssueView,
) -> (
    wayloop_schemas::event::checklist::AgentIdentity,
    Vec<wayloop_schemas::event::checklist::ItemTarget>,
) {
    let agent = wayloop_schemas::event::checklist::AgentIdentity {
        executor: wayloop_schemas::value::ExecutorName::new("claude"),
        holder: ActorId::new("agent-1"),
    };
    let _known = state.agent_of(&agent);
    let targets = v.items.iter().map(|item| target_of(state, item)).collect();
    (agent, targets)
}

/// The pull request of the world, recorded or kept, and every head the world names, met by the
/// issue in the order of their indices.
fn realise_heads(
    issue: &mut super::super::model::Issue,
    v: &IssueView,
    checks: &dyn Fn(
        &[Option<wayloop_schemas::event::kinds::CheckConclusion>],
    ) -> super::super::model::Checks,
) {
    use super::super::model::{ClosedPullRequest, PullRequest};
    let mut heads: BTreeSet<super::super::view::Head> = BTreeSet::new();
    heads.extend(v.verified_head);
    heads.extend(v.changed_paths_at);
    let by_head = |kept: &std::collections::BTreeMap<
        super::super::view::Head,
        super::super::view::Conclusions,
    >| {
        kept.iter()
            .map(|(head, conclusions)| (*head, checks(conclusions)))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    // The recorded head last, as `heads` ends with it (invariant 10); the view holds `heads` as a
    // set, so the order of the others is not a fact of the world.
    let pull_request = |pr: &super::super::view::PullRequestView| PullRequest {
        number: wayloop_schemas::value::PullRequestNumber::new(
            core::num::NonZeroU64::MIN.saturating_add(30),
        ),
        head: pr.head,
        heads: pr
            .heads
            .iter()
            .copied()
            .filter(|h| *h != pr.head)
            .chain([pr.head])
            .collect(),
        head_pending: pr.head_pending,
        seen_checks: by_head(&pr.seen_checks),
    };
    heads.extend(v.pending_checks.keys().copied());
    issue.pending_checks = by_head(&v.pending_checks);
    if let Some(pr) = &v.pull_request {
        heads.extend(pr.heads.iter().copied());
        heads.extend(pr.seen_checks.keys().copied());
        issue.pull_request = Some(pull_request(pr));
    }
    if let Some(closed) = &v.closed_pull_request {
        heads.extend(closed.pull_request.heads.iter().copied());
        heads.extend(closed.pull_request.seen_checks.keys().copied());
        issue.closed_pull_request = Some(ClosedPullRequest {
            pull_request: pull_request(&closed.pull_request),
            checks: checks(&closed.checks),
        });
    }
    let last = heads.iter().map(|h| h.0).max().unwrap_or(0);
    for n in 0..=last {
        let sha = wayloop_schemas::hash::CommitSha::parse(&format!("{n:040x}"));
        if let Some(sha) = sha {
            let _head = issue.head_of(&sha);
        }
    }
}

/// What the conformance on the explored worlds found.
#[derive(Debug, Default)]
struct Breadth {
    /// The distinct worlds of the search, every configuration.
    worlds: usize,
    /// The worlds whose realised state projects to the facts of the world.
    realised: usize,
    /// The worlds that the state of the engine cannot hold, by the first fact that differs.
    unrealisable: std::collections::BTreeMap<String, usize>,
    /// The inputs compared, and the rows among them.
    report: Report,
    /// The configurations of genesis compared.
    geneses: usize,
    /// The claims of a task without a coverage unit, which R73 refuses and the model accepts,
    /// compared with R73 (#485).
    claims_by_r73: usize,
}

/// The conformance on the worlds of the breadth-first search of the explorer, to `depth`, under
/// every configuration of plan rule 10: each world is realised as a state of the engine, and every
/// action of its environment whose row is built, or that a command the table refuses, is checked.
fn breadth(depth: u32, later_depth: u32) -> Breadth {
    let mut out = Breadth::default();
    for configuration in super::search::Configuration::all() {
        let base = base(&configuration);
        out.geneses += 1;
        let initial = configuration.initial();
        let mut seen: BTreeSet<World> = BTreeSet::new();
        let mut seeds = vec![(initial, depth)];
        seeds.extend(
            later_seeds(configuration)
                .into_iter()
                .map(|w| (w, later_depth)),
        );
        seeds.extend(
            pull_request_worlds(configuration)
                .into_iter()
                .chain(merge_world(configuration))
                .chain(skip_world(configuration))
                .map(|w| (w, PULL_REQUEST_DEPTH)),
        );
        // The initial world of a task whose type of branch the policy does not hold, so that its
        // first claim takes I56 (#529, decided by the maintainer on 2026-12-26); the claim and
        // the refusals of the held issue are within depth 2.
        let mut outside = configuration.initial();
        outside.model.branch_type_outside_policy = true;
        seeds.push((outside, OUTSIDE_THE_POLICY_DEPTH));
        for (seed, depth) in seeds {
            if seen.insert(seed.clone()) {
                search_from(decide, &base, seed, depth, &mut seen, &mut out);
            }
        }
    }
    out
}

/// The steps from which the breadth search also starts, so that their rows are reached within
/// the budget of the search: `claim` to `review` take more than its depth from `open`; `verify`
/// for I10 to I12.
const LATER_STEPS: [IssueStep; 2] = [IssueStep::Verify, IssueStep::Review];

/// The worlds of `configuration` at each of [`LATER_STEPS`], as the explorer reaches them: checked
/// out, no dispatch, `verify` passed at H1 when past it, pushed, with the changed paths observed
/// and reported there, and the declared items checked by the agent of the explorer at the step
/// that checks their phase, those that `verify` confirms confirmed once the issue is past
/// `verify`.
fn later_seeds(configuration: super::search::Configuration) -> Vec<World> {
    use super::super::checklist::confirmation;
    use super::super::view::ItemState;
    use super::model::{AGENT, H1, checked_at};
    LATER_STEPS
        .iter()
        .map(|step| {
            let mut world = configuration.initial();
            let state = wayloop_schemas::state::IssueState::Step(*step);
            let v = &mut world.model;
            v.state = state;
            v.checked_out = true;
            // At `verify` for the first time no head is verified yet.
            v.verified_head = (*step > IssueStep::Verify).then_some(H1);
            v.changed_paths_at = Some(H1);
            for item in &mut v.items {
                let Some(at) = checked_at(item.phase, state).filter(|at| *at < *step) else {
                    continue;
                };
                let by_verify = confirmation(item.kind, item.phase)
                    .is_some_and(|c| c.at.contains(&TransitionId::I10));
                item.state = if by_verify && *step > IssueStep::Verify {
                    ItemState::Confirmed
                } else {
                    ItemState::Checked
                };
                item.checked_by = Some(AGENT);
                item.checked_at = Some(at);
            }
            world.remote = Some(H1);
            world.reported = [None, Some(H1)];
            world
        })
        .collect()
}

/// The worlds of `configuration` with a pull request recorded at H1, as the explorer reaches them
/// after the later seed at `review` (T7a): at `pull_request` with `verified_head` H1 pushed and
/// observed, the step `pull_request` not yet dispatched, or dispatched after `verify` passed at
/// H2; and at `build` after a failed required check at H1 (I20: `head_pending`), so that the
/// observations of the pull request at every step that takes them are within the depth of the
/// later seeds.
fn pull_request_worlds(configuration: super::search::Configuration) -> Vec<World> {
    use super::super::view::PullRequestView;
    use super::model::{H1, H2};
    let Some(review) = later_seeds(configuration)
        .into_iter()
        .find(|w| w.model.state == wayloop_schemas::state::IssueState::Step(IssueStep::Review))
    else {
        return Vec::new();
    };
    let at = |step: IssueStep, pending: bool| {
        let mut world = review.clone();
        let v = &mut world.model;
        v.state = wayloop_schemas::state::IssueState::Step(step);
        let mut pr = PullRequestView::opened_at(H1);
        pr.head_pending = pending;
        v.pull_request = Some(pr);
        // At `pull_request` every item that counts before the merge is confirmed (R70: `verify`
        // and `review` confirmed them), so that a run of the required checks there reaches I16
        // and I17, not I54, as the explored sequences do; the derived `command` items of
        // `review` keep their state, so that a later pass on them is explored (T7a, third part,
        // #515).
        if step == IssueStep::PullRequest {
            for item in v
                .items
                .iter_mut()
                .filter(|i| super::super::checklist::counts_before_merge(i))
            {
                item.state = super::super::view::ItemState::Confirmed;
            }
        }
        world.reported = [Some(H1), Some(H1)];
        world
    };
    // At `pull_request` with its dispatch open, `verify` passed at H2, which the step pushed and
    // the tracker has not reported yet (I21).
    let mut pushed = at(IssueStep::PullRequest, false);
    pushed.model.dispatch_open = true;
    pushed.model.verified_head = Some(H2);
    pushed.remote = Some(H2);
    vec![
        at(IssueStep::PullRequest, false),
        at(IssueStep::Build, true),
        pushed,
    ]
}

/// The world of `configuration` at `review` that waits for the changed paths at `verified_head`
/// (I3, Q17), as the explorer reaches it in a later pass: every item confirmed by an earlier
/// pass, so that R72 allows the skip of `review`, `verify` passed at H1 and the paths of H1 not
/// yet observed nor reported. Under the tier `small` the paths skip `review` (I48); the worlds
/// of the first pass never do, since their `requirement` item is checked and not confirmed.
fn skip_world(configuration: super::search::Configuration) -> Option<World> {
    let mut world = later_seeds(configuration)
        .into_iter()
        .find(|w| w.model.state == wayloop_schemas::state::IssueState::Step(IssueStep::Review))?;
    world.model.changed_paths_at = None;
    for item in &mut world.model.items {
        item.state = super::super::view::ItemState::Confirmed;
    }
    world.reported = [None; 2];
    Some(world)
}

/// The world of `configuration` at `merge` (T7a, (p), decided by the maintainer on 2026-12-23),
/// as I16 or I17 leave it from the world at `pull_request` of [`pull_request_worlds`]: the
/// `pull_request` step completed, not checked out, every required check `success` at H1, every
/// item confirmed, and the merge gate pending when its class is kept, or waived (R60, R66, R78);
/// an approval of the pending gate reaches the approved one within the depth.
fn merge_world(configuration: super::search::Configuration) -> Option<World> {
    use super::super::view::ItemState;
    let mut world = pull_request_worlds(configuration).into_iter().next()?;
    let v = &mut world.model;
    v.state = wayloop_schemas::state::IssueState::Step(IssueStep::Merge);
    v.checked_out = false;
    v.pull_request_pass_completed = true;
    v.checks.fill(Some(
        wayloop_schemas::event::kinds::CheckConclusion::Success,
    ));
    for item in &mut v.items {
        item.state = ItemState::Confirmed;
    }
    let input = super::model::base_input(
        InputName::PullRequestChecksCompleted,
        super::super::transitions::Source::Issue(v.state),
        v,
    );
    let waived = !super::super::selectors::SelectorId::MergeGateKept.holds(v, &input);
    v.merge_gate_opened = !waived;
    v.merge_gate_passed = waived;
    v.merge_gate_waived = waived;
    Some(world)
}

/// The breadth-first search of the conformance from `seed` to `depth`, each world once across the
/// seeds of its configuration.
fn search_from(
    decider: Decider,
    base: &Ledger,
    seed: World,
    depth: u32,
    visited: &mut BTreeSet<World>,
    out: &mut Breadth,
) {
    let mut frontier = vec![seed];
    for level in 0..=depth {
        let mut next = Vec::new();
        for world in frontier {
            out.worlds += 1;
            let all = actions(&world, Defect::None);
            if level < depth {
                for action in &all {
                    for s in super::search::successors(&world, action, Defect::None) {
                        if visited.insert(s.world.clone()) {
                            next.push(s.world);
                        }
                    }
                }
            }
            check_world(decider, base, &world, &all, out);
        }
        frontier = next;
    }
}

/// The checks of one world by `decider`: realised, then every action whose outcome the built rows
/// decide.
fn check_world(decider: Decider, base: &Ledger, world: &World, all: &[Action], out: &mut Breadth) {
    let mut ledger = realise_world(base, world);
    let Some(found) = ledger.state.view(number(ISSUE)) else {
        return;
    };
    // A task without a coverage unit is not ready under R73, while the model keeps the readiness
    // of the plan apart from it (#485: the model will make the loss of the units a fact after the
    // claim): such a world is compared without its readiness, and its claims, which readiness
    // decides, are compared with R73: `decide` refuses each with `entry_checklist_incomplete`
    // (counted in `claims_by_r73`).
    let masked = |v: &IssueView| {
        let mut v = v.clone();
        if world.model.no_coverage_unit {
            v.readiness = world.model.readiness;
        }
        v
    };
    if facts(&masked(&found)) != facts(&world.model) {
        let key = format!("{:?}", first_difference(&found, &world.model));
        *out.unrealisable.entry(key).or_default() += 1;
        return;
    }
    out.realised += 1;
    let path = [format!("{:?}", world.model.state)];
    let inputs: Vec<(&Action, Input)> = all
        .iter()
        .flat_map(|a| {
            realise(&mut ledger, SESSION_A, a)
                .into_iter()
                .map(move |i| (a, i))
        })
        .collect();
    for (action, input) in inputs {
        if world.model.no_coverage_unit && input.name == InputName::ClaimRequested {
            out.claims_by_r73 += 1;
            let codes: Vec<String> = match decider(&ledger.state, &input, &at()).refusal {
                None => Vec::new(),
                Some(report) => report.errors().map(|e| e.code().id().to_owned()).collect(),
            };
            let incomplete = super::super::guards::GuardId::EntryChecklistComplete.code();
            if !codes.iter().any(|c| c == incomplete.id()) {
                note(
                    &mut out.report,
                    &path,
                    &format!("a claim of a task without a coverage unit gave {codes:?}"),
                );
            }
            continue;
        }
        let _reached = check(decider, &ledger, &input, action, &mut out.report, &path);
    }
}

/// The name of the first fact of the compared facts in which `a` and `b` differ.
fn first_difference(a: &IssueView, b: &IssueView) -> &'static str {
    if a.readiness != b.readiness || a.no_coverage_unit != b.no_coverage_unit {
        "readiness"
    } else if a.person_gates != b.person_gates {
        "person_gates"
    } else if a.counters != b.counters {
        "counters"
    } else if a.items != b.items || a.items_due != b.items_due {
        "items"
    } else {
        "cycle"
    }
}

/// The depth of the breadth-first search of the conformance, bounded so that the test stays within
/// about a minute in a release build (`uv run just explore`).
const BREADTH_DEPTH: u32 = 8;

/// The depth of the search from each world with a pull request ([`pull_request_worlds`]): two
/// inputs reach every row of an observation of the pull request built so far (a push, then a
/// run at the head it left or at the head it pushed).
const PULL_REQUEST_DEPTH: u32 = 2;

/// The depth of the search from each of the later seeds.
const LATER_DEPTH: u32 = 4;

/// The depth of the search from the world of a task whose type of branch the policy does not
/// hold: the claim of I56, then the inputs refused while the issue is held.
const OUTSIDE_THE_POLICY_DEPTH: u32 = 2;

#[test]
#[ignore = "the search of every configuration runs in a release build: uv run just explore"]
fn decide_and_apply_conform_to_the_model_on_the_explored_worlds() {
    let found = breadth(BREADTH_DEPTH, LATER_DEPTH);
    assert_eq!(found.report.failures, Vec::<String>::new());
    assert_eq!(
        found.report.rows,
        reachable_built(),
        "every built row is taken"
    );
    assert_eq!(
        (
            found.geneses,
            found.worlds,
            found.realised,
            found.report.checked,
            found.report.refusals,
            found.report.ignored,
            found.report.waived,
            found.report.already_asked,
            found.claims_by_r73,
            format!("{:?}", found.unrealisable),
        ),
        // Measured on 2026-12-20: 34.5 seconds in a release build at depth 8, 74.6 at depth 9;
        // on 2026-12-21, with the later seeds at depth 4 and the results of T6b: 36 seconds; with
        // the verification reserve bounded to one pass (review of T6b, B1): 46.6 seconds; on
        // 2026-12-22, with the step reports of I6 to I9 and I27: 77.9 seconds; with a question
        // of a category that R83 does not count (I27): 75.6 seconds; with the results of `verify`
        // (I10 to I12), the later seed at `verify`, and `result_schema` read first by I10 and
        // I11, which rejects a verification that fails its schema instead of returning to
        // `build`: 74.9 seconds, measured on 2026-12-22; with the refutations of I52 before
        // `review` that R71 admits for the agent of the dispatch (832 more inputs compared),
        // on 2026-12-23; with each refutation also raising a question, `review` included
        // (1,472 more), on 2026-12-23; with the observations of a pull request of T7a, realised
        // with their payload, and the worlds with a pull request at depth 2 (10,720 worlds and
        // 158,944 inputs more): 88.8 seconds, measured on 2026-12-23 on a shared machine; with
        // I20 at `pull_request` and I12 in its place (496 inputs more): 71.1 seconds, on
        // 2026-12-23; with the result of `pull_request` (I44, 5,904 inputs more): 108.4 seconds
        // on a shared machine, on 2026-12-23; with a new head and a pull request opened at
        // `pull_request` (I22, I39; 2,848 inputs more): 95.8 seconds in a release build with
        // one thread, `uv run just explore` 236.6 seconds on two cores, on 2026-12-24; with the
        // world at `merge` of each configuration and I20 and I39 at `merge` ((p) of T7a; 2,506
        // worlds and 25,287 inputs more): 113.8 seconds in a release build with one thread, 108.5
        // before it on the same machine, on 2026-12-24; with the close of the pull request (I25,
        // R16 and R36), which clears a pending or an approved merge gate at `merge` (14 worlds
        // fewer, 9,641 inputs more): 132.4 seconds in a release build with one thread on a
        // machine slower that day (the search of the explorer, whose states are unchanged, went
        // from 112.8 to 151.6 seconds), on 2026-12-24; with no merge gate at `merge` after a
        // withdrawal, which no approval reaches, and the merge gate cleared by the rejection of
        // I19 (review of #515; 76 worlds and 926 inputs fewer): 98.3 seconds, on 2026-12-24; with
        // the merge gate cleared by every move out of `merge` (Q8 of #515; 60 worlds fewer,
        // the same inputs): 165 seconds alone on a loaded machine of two cores, on 2026-12-25;
        // with I16, I17 and I54 (T7a, third part, #515) and every item confirmed in the worlds at
        // `pull_request`, as R70 leaves them (976 worlds and 10,288 inputs fewer): 122 seconds, on
        // 2026-12-26; with the world of a task whose type of branch the policy does not hold, at
        // depth 2 (I56, #529; 384 worlds, 1,584 inputs and 160 refusals more): 146 seconds for
        // the conformance tests together on a shared machine, on 2026-12-26; with the changed
        // paths of the branch recorded (I50; T7a, pull request 3c of #515) and the skip of
        // `review` by I48 only while R72 allows it, read by the selector `tier_small` (one world
        // fewer in each configuration; 81,726 inputs more): 159 seconds for the conformance
        // tests together, on 2026-12-27; with the return of `review` to `verify` by the changed
        // paths and by a push of another head (I43; 784 inputs more): 203 seconds for the
        // conformance tests together on a shared machine, on 2026-12-27; with the world of a
        // later pass at `review` that waits for the changed paths at `verified_head`, whose
        // paths skip `review` under the tier `small` (I48; 2,000 worlds, 21,304 inputs, 2,512
        // refusals and 128 ignored observations more): 140 seconds, on 2026-12-27; with the
        // conflicts of the changed paths (I53; T7a, pull request 3d of #515), an unapproved
        // status change and an overlap of another occupied lane, the waiver of `lane_overlap`
        // and the observations not decided yet left out (60,024 inputs more): 154 seconds, on
        // 2026-12-27; with the answers to (v) to (bb) of T7a (#515, decided by the maintainer
        // on 2026-12-28): an issue already held with `reconciliation_required` enters no second
        // hold, so the search of the explorer reaches 2,400 worlds fewer, and the status change
        // of such an issue is compared (648 inputs more, 3,600 refusals fewer); no observation
        // is left out for a waiver or for an overlap already asked: 131 seconds, on 2026-12-28;
        // with the pull request opened at `verified_head`, linked or not (I15; 576 inputs more,
        // the unlinked pull request of an issue already held for a reconciliation compared since
        // the answer to (cc) of T7a, #515, decided by the maintainer on 2026-12-28): 185
        // seconds for the whole conformance run, on 2026-12-28; with the reopen of a closed pull
        // request (I26; 1,376 inputs more) and the acknowledgement of R49 realised: 169 seconds
        // for the whole conformance run, on 2026-12-28.
        (
            32,
            179_924,
            179_924,
            2_142_152,
            243_286,
            8_704,
            0,
            0,
            85_818,
            "{}".to_owned()
        ),
    );
}
