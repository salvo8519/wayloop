//! Revisions (SPEC-0002 R41, section Revisions; ADR 0009 C6 as amended by #233; task T6a): the
//! subject of each command, the events that touch a subject, and the staleness of the expected
//! revision of a command.
//!
//! A revision is stale when it is not the hash of an event of the current segment, or when an
//! event recorded after it touched the subject of the command. The state keeps the `seq` of each
//! event of the segment and the `seq` of the last event that touched each subject
//! ([`State::issue_touched`], [`State::project_touched`], [`State::session_touched`]), so that no
//! check scans the ledger.

use wayloop_schemas::event::EventKind;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::hash::Revision;
use wayloop_schemas::value::{IssueNumber, SessionId};

use super::codes;
use super::model::State;
use super::transitions::{InputClass, class};
use crate::{Error, Pointer, Reason};

/// The subject of a command (table Subjects of commands).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    /// The issue the command names.
    Issue,
    /// The project.
    Project,
    /// The session of the command.
    Session,
    /// None: the expected revision is not compared.
    NotCompared,
    /// None: the command carries no expected revision.
    NoRevision,
    /// Not a command.
    NotACommand,
}

/// The subject of `input` (table Subjects of commands); [`Subject::NotACommand`] for an input of
/// another class (the column Class of the table Inputs, [`class`]).
#[must_use]
pub fn subject(input: InputName) -> Subject {
    if class(input) != InputClass::Command {
        Subject::NotACommand
    } else if matches!(input, InputName::ClaimRequested | InputName::StepRequested) {
        Subject::Issue
    } else if matches!(
        input,
        InputName::RunStartRequested
            | InputName::ProjectStepRequested
            | InputName::SpecificationSubmitted
    ) {
        Subject::Project
    } else if matches!(
        input,
        InputName::SessionEndRequested | InputName::HandoverSubmitted
    ) {
        Subject::Session
    } else if input == InputName::LeaseRenewalRequested {
        Subject::NoRevision
    } else {
        Subject::NotCompared
    }
}

/// The kinds that touch the project: they change the phase, a gate or the plan (table Subjects
/// of commands). `phase_changed` and `subject_resumed` are not registered by 0.1.0 and are named
/// by their identifier.
const PROJECT_KINDS: [&str; 10] = [
    "phase_changed",
    "gate_opened",
    "gate_resolved",
    "gate_withdrawn",
    "gate_waived",
    "plan_observed",
    "artifact_status_changed",
    "limits_set",
    "policy_set",
    "subject_resumed",
];

/// The kinds that touch the session of their header (table Subjects of commands).
const SESSION_KINDS: [&str; 3] = ["checkout_acquired", "checkout_released", "session_ended"];

/// Whether an event of `kind` touches the project.
#[must_use]
pub fn touches_project(kind: &EventKind) -> bool {
    PROJECT_KINDS.contains(&kind.id())
}

/// Whether an event of `kind` touches the session of its header.
#[must_use]
pub fn touches_session(kind: &EventKind) -> bool {
    SESSION_KINDS.contains(&kind.id())
}

/// The current revision of `state`: the hash of its last event.
#[must_use]
pub fn current(state: &State) -> Option<Revision> {
    state.last.as_ref().map(|l| Revision::new(l.hash.clone()))
}

/// R41: the error of a command of `input` whose `expected` revision is stale for its subject,
/// the issue `issue` or the session `session`; none when it is current or its subject is not
/// compared. A command whose subject needs a revision and that carries none is refused at the
/// entry point (SPEC-0004 R14), so it is not stale here.
#[must_use]
pub fn stale(
    state: &State,
    input: InputName,
    issue: Option<IssueNumber>,
    session: Option<&SessionId>,
    expected: Option<&Revision>,
) -> Option<Error> {
    let expected = expected?;
    let touched = match subject(input) {
        Subject::Issue => issue.and_then(|n| state.issue_touched.get(&n).copied()),
        Subject::Project => state.project_touched,
        Subject::Session => session.and_then(|s| state.session_touched.get(s).copied()),
        Subject::NotCompared | Subject::NoRevision | Subject::NotACommand => return None,
    };
    let read = state.segment.get(expected.sha256());
    let is_stale = match read {
        None => true,
        Some(seq) => touched.is_some_and(|t| t > *seq),
    };
    is_stale.then(|| {
        let error = Error::new(
            codes::REVISION_STALE,
            "An event recorded after the expected revision touched the subject of the command, \
             or the revision is not in the current segment of the ledger.",
            Pointer::root().join("expected_revision"),
            Reason::Stale,
        );
        match current(state) {
            Some(revision) => error.with_expected([revision.sha256().as_str()]),
            None => error,
        }
    })
}
