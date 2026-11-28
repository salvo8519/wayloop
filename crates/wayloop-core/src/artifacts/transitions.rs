//! The status transitions that each artifact type allows, as data (SPEC-0001, Statuses and
//! transitions; R13), with who takes each one: a person or the engine.
//!
//! The table is the lines "Transitions:" of SPEC-0001, one row per kind, source and target;
//! `tests/process/test_artifact_transitions.py` keeps it equal to them, since the crate embeds
//! no file outside its folder. The spellings of the kinds and statuses are those of the
//! contract enums of `wayloop-schemas`: each row is checked, when compiled, against the status
//! enum of its type and held as a [`Status`]; the actors are those of [`ActorKind`].
//!
//! A transition is allowed only to the actor its row names. The actor is who decides the
//! change: a transition that the engine records on the approval or the rejection of a person
//! (SPEC-0002 G2, G3, I34) is taken with the actor `person` (SPEC-0001, Statuses and
//! transitions; #347). A change outside the table is refused with `transition_refused`, the
//! reason `state` at `/status` and the targets that actor may reach from the source status in
//! `expected` (R13), which is empty from a terminal status. The engine takes its own
//! transitions only on the triggers of SPEC-0002 (R43); the guards of P10, P11 and I34 call
//! [`check`] for a person.
//!
//! `validate` sees a change of a document against the default branch, not who made it, so
//! [`change`] checks its form against the rows of every actor: a change that no row of the
//! type holds is refused, with the statuses any actor may reach in `expected`. That a person
//! transition was taken by a person, or under a recorded waiver, is checked by the engine where
//! the actor is known: [`check`] for the actor of a change it records, and the comparison of
//! each status change it observes in the files with the ledger (SPEC-0002, #376; #6, decided by
//! the maintainer on 2026-11-28). An unchanged status is no change.
//!
//! The initial statuses of each type are data too, in [`INITIAL`] (R19): an artifact created
//! in another status is refused by [`created`] with the code `initial_status`.

use wayloop_schemas::artifact::{
    ArtifactKind, BriefStatus, ChangeStatus, CouncilStatus, GateStatus, PlanItemStatus,
    SpecificationStatus,
};
use wayloop_schemas::contract::rules::STATUS;
use wayloop_schemas::event::ActorKind;
use wayloop_schemas::validate::Status;

use super::codes;
use crate::{Error, Pointer, Reason};

/// A status change that an artifact type allows, and who may take it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transition {
    /// The artifact type.
    pub kind: ArtifactKind,
    /// The status the artifact leaves.
    pub from: Status,
    /// The status the artifact enters.
    pub to: Status,
    /// Who may take it: a person, the engine, or either.
    pub by: &'static [ActorKind],
}

/// Taken by a person: an approval state that the loop cannot pass (constitution IV).
const PERSON: &[ActorKind] = &[ActorKind::Person];
/// Taken by the engine, on a trigger of SPEC-0002 (R43).
const ENGINE: &[ActorKind] = &[ActorKind::Engine];
/// Taken by a person, or by the engine on the trigger that SPEC-0001 names: the gate issue
/// whose subject is superseded (SPEC-0002 G5).
const PERSON_OR_ENGINE: &[ActorKind] = &[ActorKind::Person, ActorKind::Engine];

/// The status `$name` of the enum `$enum` of a kind, held as the [`Status`] of the same name:
/// a status the enum does not have does not compile. The one pattern of [`transitions!`] and
/// [`initial!`].
macro_rules! status {
    ($enum:ident :: $name:ident) => {{
        let _ = $enum::$name;
        Status::$name
    }};
}

/// The rows of the table, one per transition: for each kind, its status enum and each
/// `<from> => <to> by <actors>;`, each status checked by [`status!`].
macro_rules! transitions {
    ($($kind:ident: $status:ident { $($from:ident => $to:ident by $by:ident;)+ })+) => {
        &[$($(
            Transition {
                kind: ArtifactKind::$kind,
                from: status!($status::$from),
                to: status!($status::$to),
                by: $by,
            },
        )+)+]
    };
}

/// The allowed transitions of every artifact type, in the order of SPEC-0001. The hand-over
/// record has no status, so no row.
pub const TRANSITIONS: &[Transition] = transitions! {
    Brief: BriefStatus {
        Draft => Approved by PERSON;
        Draft => Superseded by PERSON;
        Approved => Superseded by PERSON;
    }
    CouncilReport: CouncilStatus {
        Draft => Approved by PERSON;
        Draft => Superseded by PERSON;
        Approved => Superseded by PERSON;
    }
    Gate: GateStatus {
        Draft => Done by PERSON;
        Draft => Superseded by PERSON_OR_ENGINE;
    }
    Milestone: PlanItemStatus {
        Draft => Approved by PERSON;
        Approved => Implementing by ENGINE;
        Implementing => Done by PERSON;
        Draft => Superseded by PERSON;
        Approved => Superseded by PERSON;
        Implementing => Superseded by PERSON;
    }
    Epic: PlanItemStatus {
        Draft => Approved by PERSON;
        Approved => Implementing by ENGINE;
        Implementing => Done by ENGINE;
        Draft => Superseded by PERSON;
        Approved => Superseded by PERSON;
        Implementing => Superseded by PERSON;
    }
    Story: PlanItemStatus {
        Draft => Approved by PERSON;
        Approved => Implementing by ENGINE;
        Implementing => Done by ENGINE;
        Draft => Superseded by PERSON;
        Approved => Superseded by PERSON;
        Implementing => Superseded by PERSON;
    }
    Specification: SpecificationStatus {
        Draft => Approved by PERSON;
        Surveyed => Approved by PERSON;
        Approved => Implementing by ENGINE;
        Implementing => Done by PERSON;
        Draft => Superseded by PERSON;
        Approved => Superseded by PERSON;
        Surveyed => Superseded by PERSON;
        Implementing => Superseded by PERSON;
    }
    Change: ChangeStatus {
        Draft => Approved by PERSON;
        Approved => Implementing by ENGINE;
        Implementing => Done by ENGINE;
        Draft => Superseded by PERSON;
        Approved => Superseded by PERSON;
        Implementing => Superseded by PERSON;
    }
    Task: PlanItemStatus {
        Draft => Approved by PERSON;
        Approved => Implementing by ENGINE;
        Implementing => Approved by ENGINE;
        Implementing => Done by ENGINE;
        Approved => Done by ENGINE;
        Draft => Superseded by PERSON;
        Approved => Superseded by PERSON;
        Implementing => Superseded by PERSON;
    }
};

/// The rows of the table that leave the status `from` of an artifact of `kind`, in its order.
fn leaving(kind: ArtifactKind, from: Status) -> impl Iterator<Item = &'static Transition> {
    TRANSITIONS
        .iter()
        .filter(move |t| t.kind == kind && t.from == from)
}

/// The statuses that `by` may move an artifact of `kind` to from the status `from`, in the
/// order of the table; none from a terminal status or a status the type does not have.
pub fn targets(kind: ArtifactKind, from: Status, by: ActorKind) -> impl Iterator<Item = Status> {
    leaving(kind, from)
        .filter(move |t| t.by.contains(&by))
        .map(|t| t.to)
}

/// The statuses that any actor may move an artifact of `kind` to from the status `from`, each
/// once, in the order of the table: the table holds one row per kind, source and target.
pub fn reachable(kind: ArtifactKind, from: Status) -> impl Iterator<Item = Status> {
    leaving(kind, from).map(|t| t.to)
}

/// Whether `by` may move an artifact of `kind` from `from` to `to` (R13): `Ok` when the table
/// holds that row for that actor; otherwise the error `transition_refused` with the reason
/// `state` at `/status` and the targets of [`targets`] in `expected`. A change to the same
/// status is not a transition and is refused too.
///
/// # Errors
///
/// The refusal above, boxed.
pub fn check(
    kind: ArtifactKind,
    from: Status,
    to: Status,
    by: ActorKind,
) -> Result<(), Box<Error>> {
    decide(kind, from, to, targets(kind, from, by).collect(), Some(by))
}

/// Whether a document may change the status of an artifact of `kind` from `from`, its status
/// on the default branch, to `to` (R13), whoever made the change: `Ok` when the status is
/// unchanged or some row of the table holds the change; otherwise the error
/// `transition_refused` with the reason `state` at `/status` and the statuses of [`reachable`]
/// in `expected`.
///
/// # Errors
///
/// The refusal above, boxed.
pub fn change(kind: ArtifactKind, from: Status, to: Status) -> Result<(), Box<Error>> {
    if from == to {
        return Ok(());
    }
    decide(kind, from, to, reachable(kind, from).collect(), None)
}

/// `Ok` when `allowed`, the statuses an artifact of `kind` may reach from `from`, by the actor
/// `by` or by any actor when it is `None`, holds `to`; otherwise the refusal
/// `transition_refused` with `allowed` in `expected`. The one decision of [`check`] and
/// [`change`].
fn decide(
    kind: ArtifactKind,
    from: Status,
    to: Status,
    allowed: Vec<Status>,
    by: Option<ActorKind>,
) -> Result<(), Box<Error>> {
    if allowed.contains(&to) {
        return Ok(());
    }
    let subject = match by {
        Some(actor) => format!("The actor {actor} cannot move the {kind}"),
        None => format!("The {kind} cannot move"),
    };
    let message = if allowed.is_empty() {
        format!("{subject} from `{from}` to any status.")
    } else {
        format!("{subject} from `{from}` to `{to}`; the statuses it may reach are listed.")
    };
    Err(refused(codes::TRANSITION_REFUSED, message, allowed))
}

/// The initial statuses of an artifact type (R19).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Initial {
    /// The artifact type.
    pub kind: ArtifactKind,
    /// The statuses an artifact of the type may be created in, in the order of its enum.
    pub statuses: &'static [Status],
}

/// The rows of the initial statuses, one per kind: its status enum and its statuses, each
/// checked by [`status!`].
macro_rules! initial {
    ($($kind:ident: $status:ident [$($s:ident),+];)+) => {
        &[$(
            Initial {
                kind: ArtifactKind::$kind,
                statuses: &[$(status!($status::$s)),+],
            },
        )+]
    };
}

/// The initial statuses of every artifact type, in the order of SPEC-0001 (Statuses and
/// transitions). A living specification written by the survey starts in `surveyed`
/// (SPEC-0011 R4). The hand-over record has no status, so no row.
pub const INITIAL: &[Initial] = initial! {
    Brief: BriefStatus [Draft];
    CouncilReport: CouncilStatus [Draft];
    Gate: GateStatus [Draft];
    Milestone: PlanItemStatus [Draft];
    Epic: PlanItemStatus [Draft];
    Story: PlanItemStatus [Draft];
    Specification: SpecificationStatus [Draft, Surveyed];
    Change: ChangeStatus [Draft];
    Task: PlanItemStatus [Draft];
};

/// The initial statuses of `kind`; none for a type without a status.
#[must_use]
pub fn initial(kind: ArtifactKind) -> &'static [Status] {
    INITIAL
        .iter()
        .find(|i| i.kind == kind)
        .map_or(&[], |i| i.statuses)
}

/// Whether an artifact of `kind` may be created in the status `status` (R19): `Ok` when it is
/// one of [`initial`]; otherwise the error `initial_status` with the reason `state` at
/// `/status` and the initial statuses in `expected`.
///
/// # Errors
///
/// The refusal above, boxed.
pub fn created(kind: ArtifactKind, status: Status) -> Result<(), Box<Error>> {
    let allowed = initial(kind);
    if allowed.contains(&status) {
        return Ok(());
    }
    let message = format!(
        "A new {kind} starts in an initial status of its type, not in `{status}`; the initial \
         statuses are listed."
    );
    Err(refused(codes::INITIAL_STATUS, message, allowed.to_vec()))
}

/// The refusal `code` of a status, with the reason `state` at `/status` and `allowed` in
/// `expected`.
fn refused(code: crate::Code, message: String, allowed: Vec<Status>) -> Box<Error> {
    let error = Error::new(code, message, Pointer::root().join(STATUS), Reason::State)
        .with_expected(allowed.into_iter().map(Status::id));
    Box::new(error)
}

#[cfg(test)]
mod tests;
