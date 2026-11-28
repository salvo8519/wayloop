//! The status transitions that each artifact type allows, as data (SPEC-0001, Statuses and
//! transitions; R13), with who takes each one: a person or the engine.
//!
//! The table is the lines "Transitions:" of SPEC-0001, one row per kind, source and target;
//! `tests/process/test_artifact_transitions.py` keeps it equal to them, since the crate embeds
//! no file outside its folder. The spellings of the kinds and statuses are those of the
//! contract enums of `wayloop-schemas`, and the actors those of [`ActorKind`].
//!
//! A transition is allowed only to the actor its row names. The actor is who decides the
//! change: a person transition recorded by the engine on the approval of a person (SPEC-0002
//! G2) is taken with the actor `person` (SPEC-0001, Statuses and transitions; #347). A change
//! outside the table is refused with `transition_refused`, the reason `state` at `/status` and
//! the targets that actor may reach from the source status in `expected` (R13), which is empty
//! from a terminal status. The engine takes its own transitions only on the triggers of
//! SPEC-0002 (R43); the guards of P10, P11 and I34 call [`check`] for a person.

use wayloop_schemas::artifact::{
    ArtifactKind, BriefStatus, ChangeStatus, CouncilStatus, GateStatus, PlanItemStatus,
    SpecificationStatus,
};
use wayloop_schemas::contract::rules::STATUS;
use wayloop_schemas::event::ActorKind;

use super::codes;
use crate::{Error, Pointer, Reason};

/// A status change that an artifact type allows, and who may take it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transition {
    /// The artifact type.
    pub kind: ArtifactKind,
    /// The status the artifact leaves.
    pub from: &'static str,
    /// The status the artifact enters.
    pub to: &'static str,
    /// Who may take it: a person, the engine, or either.
    pub by: &'static [ActorKind],
}

/// Taken by a person: an approval state that the loop cannot pass (constitution IV).
const PERSON: &[ActorKind] = &[ActorKind::Person];
/// Taken by the engine, on a trigger of SPEC-0002 (R43).
const ENGINE: &[ActorKind] = &[ActorKind::Engine];
/// Taken by a person, or by the engine on the trigger that SPEC-0001 names.
const PERSON_OR_ENGINE: &[ActorKind] = &[ActorKind::Person, ActorKind::Engine];

/// The rows of the table, one per transition: for each kind, its status enum and each
/// `<from> => <to> by <actors>;`, spelt by the enum, so that a status of another type does not
/// compile.
macro_rules! transitions {
    ($($kind:ident: $status:ident { $($from:ident => $to:ident by $by:ident;)+ })+) => {
        &[$($(
            Transition {
                kind: ArtifactKind::$kind,
                from: $status::$from.id(),
                to: $status::$to.id(),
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
        Draft => Superseded by PERSON_OR_ENGINE;
        Approved => Superseded by PERSON_OR_ENGINE;
        Implementing => Superseded by PERSON_OR_ENGINE;
    }
};

/// The statuses that `by` may move an artifact of `kind` to from the status `from`, in the
/// order of the table; none from a terminal status or a status the type does not have.
pub fn targets(
    kind: ArtifactKind,
    from: &str,
    by: ActorKind,
) -> impl Iterator<Item = &'static str> + '_ {
    TRANSITIONS
        .iter()
        .filter(move |t| t.kind == kind && t.from == from && t.by.contains(&by))
        .map(|t| t.to)
}

/// Whether `by` may move an artifact of `kind` from `from` to `to` (R13): `Ok` when the table
/// holds that row for that actor; otherwise the error `transition_refused` with the reason
/// `state` at `/status` and the targets of [`targets`] in `expected`. A change to the same
/// status is not a transition and is refused too.
///
/// # Errors
///
/// The refusal above, boxed.
pub fn check(kind: ArtifactKind, from: &str, to: &str, by: ActorKind) -> Result<(), Box<Error>> {
    let allowed: Vec<&str> = targets(kind, from, by).collect();
    if allowed.contains(&to) {
        return Ok(());
    }
    let message = if allowed.is_empty() {
        format!("A {by} cannot move a {kind} from {from} to any status.")
    } else {
        format!("A {by} cannot move a {kind} from {from} to {to}; the allowed targets are listed.")
    };
    let error = Error::new(
        codes::TRANSITION_REFUSED,
        message,
        Pointer::root().join(STATUS),
        Reason::State,
    )
    .with_expected(allowed);
    Err(Box::new(error))
}

#[cfg(test)]
mod tests;
