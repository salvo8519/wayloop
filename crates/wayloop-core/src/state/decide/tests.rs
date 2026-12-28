//! The tests of `decide` for the rows I0 to I4 (task T6a, Tests first): the cases of AC1 for
//! those rows on the state, with the exclusivity of their selectors, and AC18, AC22, AC31 (first
//! half, without the release of R88), AC40 (its issue clauses), AC44, AC45 (first two clauses),
//! AC47 (causes), AC58, AC64 (its claim clause), AC103 and AC111 (first two clauses). States are
//! built by `genesis` and by events finished and applied as `decide` would record them.

use serde_json::{Value, json};
use wayloop_schemas::IssueStep;
use wayloop_schemas::config::Configuration;
use wayloop_schemas::event::checklist::AgentIdentity;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::event::{Actor, ActorKind, Cause, Event, EventPayload};
use wayloop_schemas::hash::{DispatchRef, Revision, Sha256};
use wayloop_schemas::state::{HoldReason, IssueState};
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::{ActorId, ExternalId, IssueNumber, PolicyName, SessionId};

use super::super::apply::apply;
use super::super::config::tests::valid;
use super::super::config::{ENABLED_AUTONOMY_PROFILES, LimitKey, finished, genesis, header};
use super::super::model::{Issue, State};
use super::super::rules::Cycle;
use super::super::selection::select;
use super::super::transitions::{Source, TransitionId};
use super::super::view::{project_input, view_of};
use super::{Input, Request, decide};
use crate::ErrorReport;
use crate::ledger::encode::Last;

pub(crate) const ISSUE: u64 = 12;
/// The branch that the first claim of the issue of the tests derives from its task (section
/// Names of a checkout), shared by the tests and the conformance.
pub(crate) const BRANCH: &str = "feat/12-record-a-time-entry";
/// The worktree that the first claim of the issue of the tests derives.
pub(crate) const WORKTREE: &str = "wayloop-12";
pub(crate) const SESSION_A: &str = "session-5b0c7a1e-2027-01-15-01";
pub(crate) const SESSION_B: &str = "session-5b0c7a1e-2027-01-15-02";

pub(crate) fn at() -> Timestamp {
    serde_json::from_value(json!("2027-01-15T10:00:00Z")).unwrap()
}

pub(crate) fn number(n: u64) -> IssueNumber {
    serde_json::from_value(json!(n)).unwrap()
}

fn sha(n: u64) -> Sha256 {
    Sha256::parse(&format!("{n:064x}")).unwrap()
}

fn agent(holder: &str) -> Actor {
    Actor {
        kind: ActorKind::Agent,
        id: ActorId::new(holder),
    }
}

/// A ledger in memory: the state, and each event appended as the writer would, finished from the
/// last event and applied.
#[derive(Clone)]
pub(crate) struct Ledger {
    pub(crate) state: State,
    pub(crate) commands: u64,
    /// Every event of the ledger, in order.
    pub(crate) events: Vec<Event<EventPayload>>,
}

impl Ledger {
    /// The ledger after `genesis` of `configuration`.
    fn with(configuration: &Configuration) -> Self {
        let id = serde_json::from_value(json!("5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54")).unwrap();
        let by = super::super::config::tests::run_by();
        let g = genesis(configuration, &by, id, &at(), ENABLED_AUTONOMY_PROFILES).unwrap();
        let state = g.events.iter().fold(State::default(), apply);
        Self {
            state,
            commands: 0,
            events: g.events,
        }
    }

    /// Appends an event of `kind` with `payload`, about `issue`, in `session`, caused by `cause`.
    pub(crate) fn push(
        &mut self,
        kind: &str,
        issue: Option<u64>,
        session: Option<&str>,
        cause: Option<&Cause>,
        payload: &Value,
    ) -> Event<EventPayload> {
        let actor = agent("agent-1");
        let session = session.map(SessionId::new);
        let draft = header(
            kind,
            &actor,
            session.as_ref(),
            issue.map(number),
            cause,
            &at(),
            payload,
        );
        let last = self.state.last.as_ref().map(|l| Last {
            seq: l.seq,
            hash: l.hash.clone(),
        });
        let event = finished(vec![draft], last.as_ref())
            .unwrap_or_else(|e| panic!("{kind}: {e:?}"))
            .pop()
            .unwrap();
        self.state = apply(self.state.clone(), &event);
        self.events.push(event.clone());
        event
    }

    /// A fresh command cause.
    fn command(&mut self) -> Cause {
        self.commands += 1;
        Cause::Command {
            input_hash: sha(1000 + self.commands),
        }
    }

    /// An observation cause of `n`.
    fn observed(n: u64) -> Cause {
        Cause::Observation {
            external_id: ExternalId::new(format!("observation:{n}")),
        }
    }

    /// The coverage of `spec`, the plan `items` and an open session `session`.
    fn planned(&mut self, items: &Value, units: &[(&str, &str)]) {
        for (spec, unit) in units {
            self.push(
                "coverage_planned",
                None,
                None,
                None,
                &json!({"specification": spec, "units": [unit]}),
            );
        }
        let payload = json!({"items": items, "part": 1, "parts": 1, "plan_sha256": format!("{:064x}", 66),
            "sprint": {"id": "S1", "lanes": [{"name": "core", "paths": ["src/"], "issues": [ISSUE, 13]}]}});
        self.push(
            "plan_observed",
            None,
            None,
            Some(&Self::observed(100)),
            &payload,
        );
    }

    pub(crate) fn session(&mut self, session: &str, holder: &str, executor: &str) {
        let cause = self.command();
        self.push(
            "session_started",
            None,
            Some(session),
            Some(&cause),
            &json!({"holder": holder, "executor": executor, "mode": "unattended"}),
        );
    }

    pub(crate) fn revision(&self) -> Revision {
        Revision::new(self.state.last.as_ref().unwrap().hash.clone())
    }
}

/// The plan of AC22: a task citing SPEC-0003 and SPEC-0001, with its story, epic and milestone,
/// every one `approved`, and the task 13 of the same lane.
pub(crate) fn items() -> Value {
    json!([
        {"id": "M1", "status": "approved", "type": "milestone"},
        {"area": "core", "id": "EPIC-0001", "milestone": "M1", "status": "approved", "type": "epic"},
        {"epic": "EPIC-0001", "id": "STORY-0001", "status": "approved", "type": "story"},
        {"id": "SPEC-0001", "status": "approved", "type": "specification"},
        {"id": "SPEC-0003", "status": "approved", "type": "specification"},
        {"area": "core", "depends_on": [], "epic": "EPIC-0001", "id": "TASK-0001", "issue": ISSUE,
         "milestone": "M1", "story": "STORY-0001", "title": "Record a time entry",
         "specification": [{"requirements": ["R1"], "spec": "SPEC-0003"}, {"requirements": ["R2"], "spec": "SPEC-0001"}],
         "status": "approved", "type": "task"},
        {"area": "core", "depends_on": [], "epic": "EPIC-0001", "id": "TASK-0002", "issue": 13,
         "milestone": "M1", "title": "Show the time entries", "specification": [{"requirements": ["R2"], "spec": "SPEC-0001"}],
         "status": "approved", "type": "task"}
    ])
}

const UNITS: &[(&str, &str)] = &[("SPEC-0001", "0001/R2/AC1"), ("SPEC-0003", "0003/R1/AC1")];

/// The configuration with the areas of the plan, `limits` given.
pub(crate) fn configuration(limits: &[(LimitKey, u64)]) -> Configuration {
    let mut c = valid();
    if let Some(policy) = c.policy.as_mut() {
        policy.areas = Some(vec![
            serde_json::from_value(
                json!({"name": "core", "paths": ["src/"], "tier": "substantial"}),
            )
            .unwrap(),
        ]);
    }
    limits.iter().fold(c, |c, (key, value)| {
        super::super::config::tests::with_key(&c, "limits", key.id(), *value)
    })
}

/// The ledger with the plan of [`items`] and the session A open.
pub(crate) fn ready() -> Ledger {
    ready_with(&items(), &[])
}

fn ready_with(items: &Value, limits: &[(LimitKey, u64)]) -> Ledger {
    ledger_of(&configuration(limits), items)
}

/// The ledger of `configuration` with the plan `items` and the session A open.
pub(crate) fn ledger_of(configuration: &Configuration, items: &Value) -> Ledger {
    let mut ledger = Ledger::with(configuration);
    ledger.planned(items, UNITS);
    ledger.session(SESSION_A, "agent-1", "claude");
    ledger
}

/// A command of `name` on `issue` from `session`, with the current revision.
pub(crate) fn command(
    ledger: &mut Ledger,
    name: InputName,
    session: &str,
    request: Request,
) -> Input {
    ledger.commands += 1;
    let input_hash = sha(1000 + ledger.commands);
    Input {
        name,
        issue: Some(number(ISSUE)),
        actor: agent("agent-1"),
        session: Some(SessionId::new(session)),
        input_hash: Some(input_hash),
        expected_revision: Some(ledger.revision()),
        dispatch: None,
        external_id: None,
        request,
        result: None,
        payload: None,
    }
}

pub(crate) fn claim(ledger: &mut Ledger, session: &str) -> Input {
    command(
        ledger,
        InputName::ClaimRequested,
        session,
        Request::default(),
    )
}

pub(crate) fn step(ledger: &mut Ledger, step: IssueStep, verifier: Option<(&str, &str)>) -> Input {
    let request = Request {
        step: Some(step),
        verifier: verifier.map(|(executor, holder)| AgentIdentity {
            executor: wayloop_schemas::value::ExecutorName::new(executor),
            holder: ActorId::new(holder),
        }),
        ..Request::default()
    };
    command(ledger, InputName::StepRequested, SESSION_A, request)
}

/// The checkout of the session A released with a hand-over.
pub(crate) fn release(ledger: &mut Ledger) {
    ledger.push(
        "checkout_released",
        Some(ISSUE),
        Some(SESSION_A),
        None,
        &json!({"holder": "agent-1", "reason": "handed_over"}),
    );
}

/// The events `decide` records for `input`, applied to the ledger.
pub(crate) fn accepted(ledger: &mut Ledger, input: &Input) -> Vec<Event<EventPayload>> {
    let decision = decide(&ledger.state, input, &at());
    if let Some(refusal) = decision.refusal {
        panic!("{refusal:?}");
    }
    let events = decision.events;
    for event in &events {
        ledger.state = apply(ledger.state.clone(), event);
        ledger.events.push(event.clone());
    }
    events
}

/// The refusal of `input`; a command, refused, records nothing (R6).
fn refused_report(ledger: &Ledger, input: &Input) -> Box<ErrorReport> {
    let decision = decide(&ledger.state, input, &at());
    if super::super::transitions::class(input.name)
        == super::super::transitions::InputClass::Command
    {
        assert!(decision.events.is_empty(), "{:?}", decision.events);
    }
    decision.refusal.expect("the input is refused")
}

/// The codes and pointers of the refusal of `input`, checking that nothing changed.
fn refused(ledger: &Ledger, input: &Input) -> Vec<(String, String)> {
    let report: Box<ErrorReport> = refused_report(ledger, input);
    let value = serde_json::to_value(&*report).unwrap();
    value["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["code"].as_str().unwrap().to_owned(),
                e["pointer"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// The code and the message of the refusal of `input`, which records nothing.
fn refused_alone(ledger: &Ledger, input: &Input) -> (String, String) {
    let decision = decide(&ledger.state, input, &at());
    assert_eq!(decision.events, Vec::new());
    let refusal = serde_json::to_value(&*refused_report(ledger, input)).unwrap();
    let text = |member: &str| refusal["errors"][0][member].as_str().unwrap().to_owned();
    (text("code"), text("message"))
}

/// The message of the refusal of `input`, checked to be an `internal_error` that records
/// nothing: a defect of the runtime or a state the engine never reaches.
fn refused_as_an_internal_error(ledger: &Ledger, input: &Input) -> String {
    let (code, message) = refused_alone(ledger, input);
    assert_eq!(code, "internal_error");
    message
}

fn refusal(ledger: &Ledger, input: &Input) -> Vec<Value> {
    let report = refused_report(ledger, input);
    serde_json::to_value(&*report).unwrap()["errors"]
        .as_array()
        .unwrap()
        .clone()
}

fn kinds(events: &[Event<EventPayload>]) -> Vec<&str> {
    events.iter().map(|e| e.kind.id()).collect()
}

fn payload(event: &Event<EventPayload>) -> Value {
    serde_json::to_value(&event.payload).unwrap()
}

/// The issue of the tests.
fn issue(ledger: &Ledger) -> &Issue {
    &ledger.state.issues[&number(ISSUE)]
}

fn issue_state(ledger: &Ledger) -> IssueState {
    ledger.state.issues[&number(ISSUE)].state()
}

/// The rows the selection of the core chooses for `input` on the ledger: exactly one for every
/// case of AC1 (R55, B6).
fn selected(ledger: &Ledger, input: &Input) -> Vec<TransitionId> {
    let issue = ledger.state.issues[&number(ISSUE)].clone();
    let view = view_of(&ledger.state, number(ISSUE), &issue);
    let input_view = project_input(&ledger.state, input, &issue);
    select(
        Source::Issue(view.state),
        super::super::results::kind_of(input),
        &view,
        &input_view,
    )
    .iter()
    .map(|s| s.row.id)
    .collect()
}

/// The events of `input`, applied to the ledger, after checking that the selection of the core
/// chooses exactly the row `row` for it.
fn taken_by(ledger: &mut Ledger, input: &Input, row: TransitionId) -> Vec<Event<EventPayload>> {
    assert_eq!(selected(ledger, input), [row]);
    accepted(ledger, input)
}

#[test]
fn ac1_i1_the_first_claim_moves_the_issue_to_claim_checked_out() {
    let mut ledger = ready();
    let input = claim(&mut ledger, SESSION_A);
    let events = taken_by(&mut ledger, &input, TransitionId::I1);
    assert_eq!(events[0].kind.id(), "checkout_acquired");
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Claim));
    assert!(
        ledger.state.issues[&number(ISSUE)]
            .stage
            .checkout()
            .is_some()
    );
}

#[test]
fn ac22_the_first_claim_records_the_artifact_transitions_in_their_order() {
    let mut ledger = ready();
    let input = claim(&mut ledger, SESSION_A);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "checkout_acquired",
            "artifact_status_changed",
            "artifact_status_changed",
            "artifact_status_changed",
            "artifact_status_changed",
            "artifact_status_changed",
            "artifact_status_changed"
        ]
    );
    let artifacts: Vec<Value> = events[1..]
        .iter()
        .map(|e| payload(e)["artifact"].clone())
        .collect();
    assert_eq!(
        artifacts,
        [
            "TASK-0001",
            "STORY-0001",
            "SPEC-0001",
            "SPEC-0003",
            "EPIC-0001",
            "M1"
        ]
    );
    assert!(
        events[1..]
            .iter()
            .all(|e| payload(e)["to"] == "implementing")
    );
}

#[test]
fn ac64_the_claim_derives_the_branch_and_the_worktree() {
    let mut ledger = ready();
    let input = claim(&mut ledger, SESSION_A);
    let events = accepted(&mut ledger, &input);
    let acquired = payload(&events[0]);
    assert_eq!(acquired["branch"], BRANCH);
    assert_eq!(acquired["worktree"], WORKTREE);
    assert_eq!(acquired["holder"], "agent-1");
    assert_eq!(acquired["executor"], "claude");
}

#[test]
fn ac64_the_branch_type_of_the_task_in_the_plan_names_the_branch() {
    // SPEC-0002 AC64, clause of T13 (#529): the type comes from the task as the plan carries
    // it, the one source of the branch; a task without one keeps `feat` (the test above).
    let mut items = items();
    items[5]["branch_type"] = json!("fix");
    let mut ledger = ready_with(&items, &[]);
    let input = claim(&mut ledger, SESSION_A);
    let events = accepted(&mut ledger, &input);
    let acquired = payload(&events[0]);
    assert_eq!(acquired["branch"], "fix/12-record-a-time-entry");
    assert_eq!(acquired["worktree"], WORKTREE);
}

/// The configuration of [`configuration`] whose policy records the types `types`, sorted.
pub(crate) fn configuration_with_types(types: &[&str]) -> Configuration {
    let mut c = configuration(&[]);
    c.policy
        .as_mut()
        .expect("the configuration has a policy")
        .types = Some(types.iter().map(|t| PolicyName::new(*t)).collect());
    c
}

/// The first claim of the issue of `ledger`, accepted: it records only `issue_blocked` with
/// `branch_type_outside_policy` and leaves the issue at `open` (I56).
fn held_outside_the_policy(ledger: &mut Ledger) {
    let input = claim(ledger, SESSION_A);
    let events = accepted(ledger, &input);
    let kinds: Vec<&str> = events.iter().map(|e| e.kind.id()).collect();
    assert_eq!(kinds, ["issue_blocked"]);
    assert_eq!(
        payload(&events[0]),
        json!({"reason": "branch_type_outside_policy"})
    );
    assert_eq!(issue_state(ledger), IssueState::Open);
}

#[test]
fn ac64_a_branch_type_outside_the_policy_holds_the_issue_at_its_first_claim() {
    // SPEC-0002 AC64 and section Names of a checkout (#529, decided by the maintainer on
    // 2026-12-26): no branch is derived and the claim never falls back to `feat`; the issue is
    // held with `branch_type_outside_policy` at `open`, no artifact moves, and it is not ready.
    let mut items = items();
    items[5]["branch_type"] = json!("wip");
    let mut ledger = ready_with(&items, &[]);
    held_outside_the_policy(&mut ledger);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert!(issue.stage.checkout().is_none());
    assert!(
        issue
            .holds
            .keys()
            .any(|(r, _)| *r == HoldReason::BranchTypeOutsidePolicy)
    );
    let again = claim(&mut ledger, SESSION_A);
    let codes: Vec<String> = refused(&ledger, &again)
        .into_iter()
        .map(|(c, _)| c)
        .collect();
    assert!(codes.contains(&"issue_on_hold".to_owned()), "{codes:?}");
}

#[test]
fn ac64_a_task_without_branch_type_is_held_when_the_recorded_types_lack_feat() {
    // #529, decided by the maintainer on 2026-12-26: the default `feat` is checked against the
    // recorded types as a given type is; without `feat` among them, no branch is derived and
    // the issue is held with `branch_type_outside_policy`, with no default reported.
    let mut ledger = ledger_of(&configuration_with_types(&["fix"]), &items());
    let input = claim(&mut ledger, SESSION_A);
    assert_eq!(defaults_of(&ledger, &input), Vec::<Value>::new());
    held_outside_the_policy(&mut ledger);
}

#[test]
fn ac64_a_branch_type_of_the_recorded_types_is_checked_out() {
    // The types the policy records decide, not those of the default policy: a project that
    // records `wip` claims a task of that type.
    let mut items = items();
    items[5]["branch_type"] = json!("wip");
    let mut ledger = ledger_of(&configuration_with_types(&["feat", "wip"]), &items);
    let input = claim(&mut ledger, SESSION_A);
    let events = accepted(&mut ledger, &input);
    assert_eq!(payload(&events[0])["branch"], "wip/12-record-a-time-entry");
}

/// The defaults that `decide` applied for `input`, as JSON, in order.
fn defaults_of(ledger: &Ledger, input: &Input) -> Vec<Value> {
    decide(&ledger.state, input, &at())
        .defaults_applied
        .iter()
        .map(|d| serde_json::to_value(d).unwrap())
        .collect()
}

#[test]
fn ac64_the_default_branch_type_is_reported_as_applied_and_only_when_applied() {
    // SPEC-0002 AC64 and section Names of a checkout (#529, decided by the maintainer on
    // 2026-12-25 and 2026-12-26): `feat` for a task without `branch_type` is listed in
    // `defaults_applied` of the decision at `/branch_type`, never silently; a type given, a held
    // claim and a later claim that reuses the names apply no default.
    let mut ledger = ready();
    let input = claim(&mut ledger, SESSION_A);
    let listed = defaults_of(&ledger, &input);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["pointer"], "/branch_type");
    assert_eq!(listed[0]["value"], "feat");
    assert_eq!(listed[0]["reason"], "engine_default");
    let _first = accepted(&mut ledger, &input);
    release(&mut ledger);
    let again = claim(&mut ledger, SESSION_A);
    assert_eq!(defaults_of(&ledger, &again), Vec::<Value>::new());
    for kind in ["fix", "wip"] {
        let mut items = items();
        items[5]["branch_type"] = json!(kind);
        let mut ledger = ready_with(&items, &[]);
        let input = claim(&mut ledger, SESSION_A);
        assert_eq!(defaults_of(&ledger, &input), Vec::<Value>::new(), "{kind}");
    }
}

#[test]
fn ac58_the_events_are_finished_from_the_last_event_of_the_state() {
    let mut ledger = ready();
    let last = ledger.state.last.clone().unwrap();
    let input = claim(&mut ledger, SESSION_A);
    let events = decide(&ledger.state, &input, &at()).events;
    assert!(events.len() >= 3);
    for (i, e) in events.iter().enumerate() {
        assert_eq!(e.seq.get(), last.seq.get() + 1 + i as u64);
        assert_eq!(e.recorded_at, at());
    }
    assert_eq!(events[0].prev_hash, last.hash);
    for pair in events.windows(2) {
        assert_eq!(pair[1].prev_hash, pair[0].hash);
    }
    let after = events.iter().fold(ledger.state.clone(), apply);
    assert_eq!(after.last.unwrap().hash, events.last().unwrap().hash);
}

#[test]
fn ac47_every_event_of_a_command_carries_its_input_hash() {
    let mut ledger = ready();
    let input = claim(&mut ledger, SESSION_A);
    let events = accepted(&mut ledger, &input);
    let expected = Some(Cause::Command {
        input_hash: input.input_hash.clone().unwrap(),
    });
    assert!(events.iter().all(|e| e.cause == expected));
}

#[test]
fn ac1_i2_a_later_claim_reuses_the_names_and_keeps_the_state() {
    let mut ledger = ready();
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    release(&mut ledger);
    ledger.session(SESSION_B, "agent-2", "codex");
    let again = claim(&mut ledger, SESSION_B);
    let events = taken_by(&mut ledger, &again, TransitionId::I2);
    assert_eq!(kinds(&events), ["checkout_acquired"]);
    assert_eq!(payload(&events[0])["branch"], BRANCH);
    assert_eq!(payload(&events[0])["holder"], "agent-2");
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Claim));
}

#[test]
fn ac1_i2_a_later_claim_resumes_from_the_latest_hand_over_of_the_issue() {
    let mut ledger = ready();
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    for n in [1, 2] {
        let cause = ledger.command();
        ledger.push(
            "handover_recorded",
            Some(ISSUE),
            Some(SESSION_A),
            Some(&cause),
            &json!({"record": {"branch": BRANCH, "executor": "claude",
                "files_touched": [], "holder": "agent-1", "id": format!("HANDOVER-12-{n}"),
                "issue": ISSUE, "kind": "handover", "next_step": "Go on.", "not_done": [],
                "open_questions": [], "recorded_at": "2027-01-15T10:00:00Z", "rulings": [],
                "schema_version": 1, "session": SESSION_A, "step": "claim", "task": "TASK-0001",
                "tokens": 10}}),
        );
    }
    release(&mut ledger);
    ledger.session(SESSION_B, "agent-2", "codex");
    let again = claim(&mut ledger, SESSION_B);
    let events = accepted(&mut ledger, &again);
    assert_eq!(payload(&events[0])["resumed_from"], "HANDOVER-12-2");
}

#[test]
fn ac1_i3_a_dispatch_of_the_current_step_records_step_started() {
    let mut ledger = ready();
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    let input = step(&mut ledger, IssueStep::Claim, None);
    let events = taken_by(&mut ledger, &input, TransitionId::I3);
    assert_eq!(kinds(&events), ["step_started"]);
    assert_eq!(payload(&events[0])["step"], "claim");
    assert_eq!(payload(&events[0])["turn"], false);
    assert!(
        ledger.state.issues[&number(ISSUE)]
            .stage
            .dispatch()
            .is_some()
    );
    // The guard `dispatch_open` of I3, with the open dispatch in `found`.
    let again = step(&mut ledger, IssueStep::Claim, None);
    let errors = refusal(&ledger, &again);
    assert_eq!(errors[0]["code"], "dispatch_open");
    assert_eq!(errors[0]["found"], json!(events[0].hash));
}

/// The result of the dispatch `started` of `session`, recorded as `kind`: `step_completed` of its
/// step, or `step_retried` after a timeout.
fn answer(ledger: &mut Ledger, session: &str, started: &Event<EventPayload>, kind: &str) {
    let step = payload(started)["step"].clone();
    let dispatch = Cause::Result {
        dispatch: DispatchRef::new(started.hash.clone()),
    };
    let result = if kind == "step_completed" {
        json!({"step": step, "outcome": "completed", "skipped": []})
    } else {
        json!({"step": step, "error": "timeout", "retries": 1})
    };
    ledger.push(kind, Some(ISSUE), Some(session), Some(&dispatch), &result);
}

/// The issue claimed in the session A, and its steps `claim` and `reanalysis` dispatched by the
/// agent `(claude, agent-1)` and completed.
fn through_reanalysis(ledger: &mut Ledger) {
    let first = claim(ledger, SESSION_A);
    accepted(ledger, &first);
    for s in [IssueStep::Claim, IssueStep::Reanalysis] {
        let input = step(ledger, s, None);
        let started = accepted(ledger, &input);
        answer(ledger, SESSION_A, &started[0], "step_completed");
    }
}

/// The ledger with the issue at `counter_review`, its `reanalysis` dispatched in the session A
/// of the agent `(claude, agent-1)` and completed.
pub(crate) fn at_counter_review(limits: &[(LimitKey, u64)]) -> Ledger {
    let mut ledger = ready_with(&items(), limits);
    through_reanalysis(&mut ledger);
    assert_eq!(
        issue_state(&ledger),
        IssueState::Step(IssueStep::CounterReview)
    );
    ledger
}

#[test]
fn ac111_counter_review_by_an_agent_of_reanalysis_is_refused() {
    let mut ledger = at_counter_review(&[]);
    let same = step(
        &mut ledger,
        IssueStep::CounterReview,
        Some(("claude", "agent-1")),
    );
    let errors = refusal(&ledger, &same);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["code"], "verifier_not_independent");
    assert_eq!(errors[0]["pointers"], json!(["/reanalysis"]));
    let other = step(
        &mut ledger,
        IssueStep::CounterReview,
        Some(("codex", "agent-2")),
    );
    let events = accepted(&mut ledger, &other);
    assert_eq!(kinds(&events), ["step_started"]);
    assert_eq!(
        payload(&events[0])["verifier"],
        json!({"executor": "codex", "holder": "agent-2"})
    );
}

#[test]
fn ac31_at_the_limit_of_turns_a_step_request_holds_the_issue_with_turn_limit() {
    let mut ledger = at_counter_review(&[(LimitKey::TurnsPerIssue, 1)]);
    let input = step(
        &mut ledger,
        IssueStep::CounterReview,
        Some(("codex", "agent-2")),
    );
    let events = taken_by(&mut ledger, &input, TransitionId::I4);
    // With no pull request, the release of R88 and the task back to `approved` (AC31).
    assert_eq!(
        kinds(&events),
        [
            "issue_blocked",
            "checkout_released",
            "artifact_status_changed"
        ]
    );
    assert_eq!(payload(&events[0])["reason"], "turn_limit");
    assert_eq!(payload(&events[1])["reason"], "held");
    assert_eq!(payload(&events[2])["artifact"], "TASK-0001");
    assert_eq!(payload(&events[2])["to"], "approved");
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert!(issue.stage.checkout().is_none());
    assert_eq!(issue.state(), IssueState::Step(IssueStep::CounterReview));
    let holds = &ledger.state.issues[&number(ISSUE)].holds;
    assert!(holds.keys().any(|(r, _)| *r == HoldReason::TurnLimit));
}

/// An observation of `name` about the issue of the tests whose `external_id` is the one of the
/// plan the ledger recorded (R33).
pub(crate) fn recorded_observation(name: InputName) -> Input {
    observed_by_tracker(name, "observation:100", None)
}

/// The observation `name` of the tracker with the external identifier `id`, carrying `payload`.
pub(crate) fn observed_by_tracker(
    name: InputName,
    id: &str,
    payload: Option<EventPayload>,
) -> Input {
    Input {
        name,
        issue: Some(number(ISSUE)),
        actor: Actor {
            kind: ActorKind::Tracker,
            id: ActorId::new("tracker"),
        },
        session: None,
        input_hash: None,
        expected_revision: None,
        dispatch: None,
        external_id: Some(ExternalId::new(id)),
        request: Request::default(),
        result: None,
        payload,
    }
}

#[test]
fn ac1_i0_an_observation_already_recorded_records_nothing() {
    let mut ledger = ready();
    let input = recorded_observation(InputName::PullRequestOpened);
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    assert_eq!(selected(&ledger, &input), [TransitionId::I0]);
    assert_eq!(
        decide(&ledger.state, &input, &at()),
        super::Decision::accepted(Vec::new())
    );
}

#[test]
fn ac40_a_revision_is_stale_only_when_an_event_after_it_touched_the_issue() {
    let mut ledger = ready();
    let mut input = claim(&mut ledger, SESSION_A);
    ledger.push(
        "issue_blocked",
        Some(13),
        None,
        None,
        &json!({"reason": "stopped_by_person"}),
    );
    assert!(decide(&ledger.state, &input, &at()).refusal.is_none());
    ledger.push(
        "hold_removed",
        Some(ISSUE),
        None,
        None,
        &json!({"reason": "turn_limit", "issue_state": "open"}),
    );
    let errors = refusal(&ledger, &input);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["code"], "revision_stale");
    assert_eq!(errors[0]["pointer"], "/expected_revision");
    assert_eq!(errors[0]["expected"], json!([ledger.revision().sha256()]));
    input.expected_revision = Some(Revision::new(sha(4242)));
    assert_eq!(refused(&ledger, &input)[0].0, "revision_stale");
}

#[test]
fn ac44_a_claim_is_refused_with_every_unmet_condition_in_one_pass() {
    let mut ledger = ready();
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    // The dependency declared after the claim, as a later plan would declare it.
    if let Some(task) = ledger.state.plan.items.get_mut("TASK-0001") {
        task.depends_on = Some(vec![serde_json::from_value(json!("TASK-0002")).unwrap()]);
    }
    ledger.push(
        "issue_blocked",
        Some(ISSUE),
        None,
        None,
        &json!({"reason": "stopped_by_person"}),
    );
    ledger.session(SESSION_B, "agent-2", "codex");
    let input = claim(&mut ledger, SESSION_B);
    assert_eq!(
        refused(&ledger, &input),
        [
            ("dependency_not_done".into(), "/issue".into()),
            ("issue_on_hold".into(), "/issue".into()),
            ("checkout_held".into(), "/issue".into())
        ]
    );
    // The holder and the end of its lease, the start plus `limits.lease_minutes` (120).
    let errors = refusal(&ledger, &input);
    assert_eq!(
        errors[2]["found"],
        json!({"holder": "agent-1", "lease_ends_at": "2027-01-15T12:00:00Z"})
    );
}

#[test]
fn ac44_a_claim_at_merge_is_refused_with_awaiting_external() {
    let mut ledger = ready();
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    release(&mut ledger);
    if let Some(issue) = ledger.state.issues.get_mut(&number(ISSUE)) {
        issue.enter(IssueState::Step(IssueStep::Merge));
    }
    let input = claim(&mut ledger, SESSION_A);
    let codes: Vec<String> = refused(&ledger, &input).into_iter().map(|e| e.0).collect();
    assert_eq!(codes, ["awaiting_external"]);
}

#[test]
fn ac44_a_step_request_for_an_issue_not_checked_out_is_refused_with_checkout_not_held() {
    let mut ledger = ready();
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    release(&mut ledger);
    let input = step(&mut ledger, IssueStep::Claim, None);
    assert_eq!(
        refused(&ledger, &input),
        [("checkout_not_held".into(), "/session".into())]
    );
}

#[test]
fn ac1_a_step_other_than_the_current_state_is_refused_with_step_mismatch() {
    let mut ledger = ready();
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    let input = step(&mut ledger, IssueStep::Build, None);
    let errors = refusal(&ledger, &input);
    assert_eq!(errors[0]["code"], "step_mismatch");
    assert_eq!(errors[0]["expected"], json!(["claim"]));
}

#[test]
fn ac1_a_step_request_at_open_is_refused_with_transition_not_allowed() {
    let mut ledger = ready();
    let input = step(&mut ledger, IssueStep::Claim, None);
    let errors = refusal(&ledger, &input);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["code"], "transition_not_allowed");
}

#[test]
fn ac45_a_member_its_class_requires_or_forbids_is_refused_with_input_class() {
    let ledger = ready();
    let mut result = Input {
        name: InputName::StepResult,
        issue: Some(number(ISSUE)),
        actor: agent("agent-1"),
        session: Some(SessionId::new(SESSION_A)),
        input_hash: None,
        expected_revision: None,
        dispatch: None,
        external_id: None,
        request: Request::default(),
        result: None,
        payload: None,
    };
    let errors = refusal(&ledger, &result);
    assert_eq!(errors[0]["code"], "input_class");
    assert_eq!(errors[0]["reason"], "missing");
    assert_eq!(errors[0]["pointer"], "/dispatch");
    // A result carries its content besides its dispatch (T6b).
    result.dispatch = Some(DispatchRef::new(sha(7)));
    let errors = refusal(&ledger, &result);
    assert_eq!(errors[0]["reason"], "missing");
    assert_eq!(errors[0]["pointer"], "/result");
    result.dispatch = None;
    result.name = InputName::PullRequestMerged;
    let errors = refusal(&ledger, &result);
    assert_eq!(errors[0]["reason"], "missing");
    assert_eq!(errors[0]["pointer"], "/external_id");
    result.external_id = Some(ExternalId::new("pull_request:31:merged"));
    result.expected_revision = Some(ledger.revision());
    let errors = refusal(&ledger, &result);
    assert_eq!(errors[0]["code"], "input_class");
    assert_eq!(errors[0]["reason"], "unknown_field");
    assert_eq!(errors[0]["pointer"], "/expected_revision");
}

/// A change of the plan of a case.
type Change = Box<dyn FnOnce(&mut Value)>;

/// The code `expected` of the readiness of the plan `items` changed by `change`.
fn readiness_refusal(change: impl FnOnce(&mut Value)) -> Vec<Value> {
    let mut items = items();
    change(&mut items);
    let mut ledger = ready_with(&items, &[]);
    let input = claim(&mut ledger, SESSION_A);
    refusal(&ledger, &input)
}

fn codes(errors: &[Value]) -> Vec<&str> {
    errors.iter().map(|e| e["code"].as_str().unwrap()).collect()
}

#[test]
fn ac18_each_readiness_condition_made_false_names_exactly_its_code() {
    let cases: Vec<(&str, Change)> = vec![
        (
            "task_not_approved",
            Box::new(|i: &mut Value| i[5]["status"] = json!("draft")),
        ),
        (
            "plan_not_approved",
            Box::new(|i: &mut Value| i[1]["status"] = json!("draft")),
        ),
        (
            "specification_not_approved",
            Box::new(|i: &mut Value| i[3]["status"] = json!("draft")),
        ),
        (
            "dependency_not_done",
            Box::new(|i: &mut Value| i[5]["depends_on"] = json!(["TASK-0002"])),
        ),
    ];
    for (code, change) in cases {
        assert_eq!(codes(&readiness_refusal(change)), [code], "{code}");
    }
}

#[test]
fn ac103_each_missing_member_of_the_entry_checklist_is_named_alone() {
    let cases: Vec<(&str, Change)> = vec![
        (
            "requirements",
            Box::new(|i: &mut Value| {
                i[5]["specification"] = json!([{"requirements": [], "spec": "SPEC-0003"}]);
            }),
        ),
        (
            "depends_on",
            Box::new(|i: &mut Value| {
                i[5].as_object_mut().unwrap().remove("depends_on");
            }),
        ),
        (
            "coverage_planned",
            Box::new(|i: &mut Value| {
                i[5]["specification"] = json!([{"requirements": ["R9"], "spec": "SPEC-0003"}]);
            }),
        ),
    ];
    for (member, change) in cases {
        let errors = readiness_refusal(change);
        assert_eq!(codes(&errors), ["entry_checklist_incomplete"], "{member}");
        assert_eq!(errors[0]["expected"], json!([member]));
    }
    let errors = readiness_refusal(|i| i[5]["area"] = json!("docs"));
    assert_eq!(codes(&errors), ["not_in_lane"]);
}

#[test]
fn ac40_a_project_command_is_stale_after_a_gate_opened_on_another_issue() {
    let mut ledger = ready();
    let mut input = command(
        &mut ledger,
        InputName::RunStartRequested,
        SESSION_A,
        Request::default(),
    );
    input.issue = None;
    let before = refused(&ledger, &input);
    assert!(before.iter().all(|(code, _)| code != "revision_stale"));
    ledger.push(
        "gate_opened",
        Some(13),
        None,
        None,
        &json!({"kind": "merge"}),
    );
    assert_eq!(
        refused(&ledger, &input),
        [("revision_stale".into(), "/expected_revision".into())]
    );
}

#[test]
fn ac111_every_agent_that_ran_reanalysis_in_any_pass_is_refused_for_counter_review() {
    // The first pass of `reanalysis` by (claude, agent-1) ends in a retry and a release; the
    // second, after a claim of the session B, runs on (codex, agent-2).
    let mut ledger = ready();
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    for (s, kind) in [
        (IssueStep::Claim, "step_completed"),
        (IssueStep::Reanalysis, "step_retried"),
    ] {
        let input = step(&mut ledger, s, None);
        let started = accepted(&mut ledger, &input);
        answer(&mut ledger, SESSION_A, &started[0], kind);
    }
    release(&mut ledger);
    ledger.session(SESSION_B, "agent-2", "codex");
    let again = claim(&mut ledger, SESSION_B);
    accepted(&mut ledger, &again);
    let request = Request {
        step: Some(IssueStep::Reanalysis),
        ..Request::default()
    };
    let input = command(&mut ledger, InputName::StepRequested, SESSION_B, request);
    let started = accepted(&mut ledger, &input);
    answer(&mut ledger, SESSION_B, &started[0], "step_completed");
    for (executor, holder) in [("claude", "agent-1"), ("codex", "agent-2")] {
        let input = command(
            &mut ledger,
            InputName::StepRequested,
            SESSION_B,
            Request {
                step: Some(IssueStep::CounterReview),
                verifier: Some(AgentIdentity {
                    executor: wayloop_schemas::value::ExecutorName::new(executor),
                    holder: ActorId::new(holder),
                }),
                ..Request::default()
            },
        );
        let codes: Vec<String> = refused(&ledger, &input).into_iter().map(|e| e.0).collect();
        assert_eq!(codes, ["verifier_not_independent"], "{holder}");
    }
}

#[test]
fn ac93_a_replay_keeps_the_recorded_policy_whatever_the_enabled_profiles() {
    // The fold of `apply` reads no constant of R65: a ledger recorded under `supervised` with the
    // merge of the tier `small` waived replays to that policy, and nothing records a new one.
    let ledger = ready();
    let Some(policy) = ledger.state.policy.as_ref() else {
        panic!("genesis records a policy");
    };
    assert_eq!(
        policy.rules.autonomy_profile,
        wayloop_schemas::state::AutonomyProfile::Supervised
    );
    assert_eq!(
        serde_json::to_value(&policy.rules.waived_gates).unwrap(),
        json!([{"kind": "merge", "tiers": ["small"]}])
    );
    let replayed = ledger.events.iter().fold(State::default(), apply);
    assert_eq!(replayed.policy, ledger.state.policy);
}

#[test]
fn b1_checkout_not_held_names_the_holder_of_the_other_session() {
    let mut ledger = ready();
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    ledger.session(SESSION_B, "agent-2", "codex");
    let request = Request {
        step: Some(IssueStep::Claim),
        ..Request::default()
    };
    let input = command(&mut ledger, InputName::StepRequested, SESSION_B, request);
    let errors = refusal(&ledger, &input);
    assert_eq!(errors[0]["code"], "checkout_not_held");
    assert_eq!(errors[0]["found"], "agent-1");
}

/// The ledger at `review` with `verified_head` at a commit whose changed paths are not recorded,
/// and a request of the lens `lens`.
fn at_review_without_paths(lens: wayloop_schemas::event::values::Lens) -> (Ledger, Input) {
    let mut ledger = at_counter_review(&[]);
    let sha = wayloop_schemas::hash::CommitSha::parse(&"a".repeat(40)).unwrap();
    if let Some(issue) = ledger.state.issues.get_mut(&number(ISSUE)) {
        issue.enter(IssueState::Step(IssueStep::Review));
        let head = issue.head_of(&sha);
        issue.verified_head = Some(head);
    }
    let request = Request {
        step: Some(IssueStep::Review),
        verifier: Some(AgentIdentity {
            executor: wayloop_schemas::value::ExecutorName::new("codex"),
            holder: ActorId::new("agent-7"),
        }),
        lens: Some(lens),
    };
    let input = command(&mut ledger, InputName::StepRequested, SESSION_A, request);
    (ledger, input)
}

#[test]
fn b1_head_not_observed_expects_the_verified_head() {
    let (ledger, input) = at_review_without_paths(wayloop_schemas::event::values::Lens::Presence);
    let errors = refusal(&ledger, &input);
    let error = errors
        .iter()
        .find(|e| e["code"] == "head_not_observed")
        .unwrap();
    assert_eq!(error["expected"], json!(["a".repeat(40)]));
}

#[test]
fn b1_lens_not_expected_expects_the_next_lens() {
    // The tier `substantial` of the area dispatches the lens `proof` alone (R11, T6b).
    let (ledger, input) = at_review_without_paths(wayloop_schemas::event::values::Lens::Presence);
    let errors = refusal(&ledger, &input);
    let error = errors
        .iter()
        .find(|e| e["code"] == "lens_not_expected")
        .unwrap();
    assert_eq!(error["expected"], json!(["proof"]));
}

#[test]
fn b1_lane_busy_names_the_issue_that_occupies_the_awaited_lane() {
    let mut ledger = ready();
    // The issue 13 alone in the lane `docs`, claimed; the issue 12 awaits that lane (R85).
    if let Some(sprint) = ledger.state.plan.sprint.as_mut() {
        for lane in &mut sprint.lanes {
            lane.issues.retain(|n| *n != number(13));
        }
        let mut docs = sprint.lanes[0].clone();
        docs.name = wayloop_schemas::value::ToolName::new("docs");
        docs.issues = vec![number(13)];
        sprint.lanes.push(docs);
    }
    ledger.session(SESSION_B, "agent-2", "codex");
    let mut other = claim(&mut ledger, SESSION_B);
    other.issue = Some(number(13));
    accepted(&mut ledger, &other);
    if let Some(issue) = ledger.state.issues.get_mut(&number(ISSUE)) {
        issue.awaited_lane = Some(wayloop_schemas::value::ToolName::new("docs"));
    }
    let input = claim(&mut ledger, SESSION_A);
    let errors = refusal(&ledger, &input);
    assert_eq!(errors[0]["code"], "lane_busy");
    assert_eq!(errors[0]["found"], 13);
}

#[test]
fn r19_without_an_active_sprint_each_area_of_the_policy_is_a_lane() {
    // Q5 of SPEC-0002 (decided by the maintainer on 2026-11-17): with no sprint, the issue is in
    // the lane of its area, free while no other issue of that area occupies it.
    let mut ledger = ready();
    ledger.state.plan.sprint = None;
    ledger.session(SESSION_B, "agent-2", "codex");
    let mut other = claim(&mut ledger, SESSION_B);
    other.issue = Some(number(13));
    let events = accepted(&mut ledger, &other);
    assert_eq!(events[0].kind.id(), "checkout_acquired");
    let input = claim(&mut ledger, SESSION_A);
    let errors = refusal(&ledger, &input);
    assert_eq!(codes(&errors), ["lane_busy"]);
    assert_eq!(errors[0]["found"], 13);
}

#[test]
fn ac18_an_issue_outside_every_lane_is_refused_with_not_in_lane_alone() {
    for sprint in [true, false] {
        let mut items = items();
        items[5]["area"] = json!("docs");
        let mut ledger = ready_with(&items, &[]);
        if !sprint {
            ledger.state.plan.sprint = None;
            if let Some(sprint) = ledger.state.plan.sprint.as_mut() {
                sprint.lanes.clear();
            }
        } else if let Some(sprint) = ledger.state.plan.sprint.as_mut() {
            for lane in &mut sprint.lanes {
                lane.issues.retain(|n| *n != number(ISSUE));
            }
        }
        let input = claim(&mut ledger, SESSION_A);
        assert_eq!(
            codes(&refusal(&ledger, &input)),
            ["not_in_lane"],
            "sprint {sprint}"
        );
    }
}

pub(crate) mod branch_changes;
mod checks;
pub(crate) mod conflicts;
pub(crate) mod merge_checks;
pub(crate) mod pull_request;
mod pull_request_heads;
pub(crate) mod pull_request_opened;
mod pull_request_step;
pub(crate) mod refutations;
mod reopen;
pub(crate) mod reports;
pub(crate) mod steps;
pub(crate) mod verify;

#[test]
fn a_dispatch_of_verify_lists_its_items_due_and_the_checks_of_the_policy() {
    // R96, the payload of `step_started` (#426, decided by the maintainer on 2026-12-21, Q67 and
    // Q68): the dispatch of `verify` lists the items it must report, of the kind `file` or
    // `test`, checked and neither confirmed nor dropped, and the checks of `verify_checks` of the
    // recorded policy when it starts.
    use super::super::view::{ItemState, ItemView};
    use wayloop_schemas::state::{CyclePhase, EvidenceKind};
    let mut ledger = at_counter_review(&[]);
    let item = |kind, state| ItemView {
        phase: CyclePhase::Development,
        kind,
        state,
        checked_by: None,
        checked_at: Some(IssueStep::Build),
    };
    if let Some(issue) = ledger.state.issues.get_mut(&number(ISSUE)) {
        issue.enter(IssueState::Step(IssueStep::Verify));
        issue.items = vec![
            item(EvidenceKind::File, ItemState::Checked),
            item(EvidenceKind::Requirement, ItemState::Checked),
            item(EvidenceKind::Test, ItemState::Confirmed),
            item(EvidenceKind::Test, ItemState::Checked),
            item(EvidenceKind::Command, ItemState::Checked),
            item(EvidenceKind::File, ItemState::Dropped),
        ];
    }
    let input = step(&mut ledger, IssueStep::Verify, None);
    let events = accepted(&mut ledger, &input);
    let started = payload(&events[0]);
    assert_eq!(started["step"], "verify");
    assert_eq!(started["items_due"], json!(["C1", "C4"]));
    // The checks of the fixture policy, written here as an independent oracle.
    assert_eq!(started["checks"], json!(["rust"]));
    // No other step lists checks.
    let mut other = at_counter_review(&[]);
    let input = step(
        &mut other,
        IssueStep::CounterReview,
        Some(("codex", "agent-7")),
    );
    let events = accepted(&mut other, &input);
    assert!(payload(&events[0]).get("checks").is_none());
}

#[test]
fn a_dispatch_of_verify_with_no_recorded_policy_is_an_internal_error() {
    // R96: the dispatch of `verify` names the checks of the recorded policy; a state without one
    // is a failure of the engine, never an event without `checks` (as a claim, decide.rs).
    let mut ledger = at_counter_review(&[]);
    if let Some(issue) = ledger.state.issues.get_mut(&number(ISSUE)) {
        issue.enter(IssueState::Step(IssueStep::Verify));
    }
    let input = step(&mut ledger, IssueStep::Verify, None);
    ledger.state.policy = None;
    let errors = refusal(&ledger, &input);
    assert_eq!(errors[0]["code"], "internal_error", "{errors:?}");
}
