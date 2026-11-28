//! The header of every ledger event (SPEC-0003, Common fields and Contracts of the ledger).
//!
//! [`Event<P>`] holds the common fields of every kind and the payload `P` of its kind, as
//! [`Envelope<D>`](crate::Envelope) holds the data of a command: the header is defined once,
//! whatever specification owns the payload. Each kind of the catalogue is a contract of the area
//! `events`, `schemas/events/<kind>/v<N>.json`, whose schema is the header with the payload of
//! that kind; the payloads and their contracts come with the kinds the engine builds.
//!
//! The engine reads back every event it wrote, so the contracts of the events are inputs: every
//! object is closed. An optional member is left out, never written `null` (ADR 0009 C2).

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize};

use crate::hash::{DispatchRef, Sha256};
use crate::time::Timestamp;
use crate::value::{ActorId, ExternalId, IssueNumber, SchemaVersion, SessionId};

crate::static_id! {
    /// The kind of an event, a `snake_case` identifier of the event catalogue of SPEC-0003; it
    /// selects the schema of the payload, and names the contract `events/<kind>`. A kind the
    /// engine does not register stops the loading of the ledger (SPEC-0003 R22). It serialises
    /// as its identifier.
    pub struct EventKind;
}

crate::count_integer! {
    /// Position of an event in the ledger, from 0 for the genesis event; each event is one more
    /// than the event before it (SPEC-0003 R60).
    pub struct Seq;
}

crate::contract_enum! {
    /// What kind of actor caused an event (SPEC-0003, Common fields).
    pub enum ActorKind {
        /// The engine, for its own decisions.
        Engine = "engine",
        /// The agent that holds the session, for its validated input.
        Agent = "agent",
        /// A person, by the tracker handle that acted.
        Person = "person",
        /// The tracker, for an observation.
        Tracker = "tracker",
    }
}

/// Who caused an event: its kind and its identifier (SPEC-0003, Common fields).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Actor {
    /// What kind of actor caused the event.
    pub kind: ActorKind,
    /// The identifier of the actor, as its kind spells it: the holder of an agent session, the
    /// tracker handle of a person, or the name of the engine or of the tracker.
    pub id: ActorId,
}

/// What caused an event, by the class of its input (SPEC-0003, Common fields; SPEC-0002 R3):
/// one member of the header, absent for the events returned by `due_events`, the integrity
/// events of the writer and `summary_published`, which have no cause of these classes.
///
/// It serialises as its one member, with no tag, because the name of the member tells the
/// classes apart; an event read with two of them is refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Cause {
    /// A command, by the hash of its input: the idempotency key of SPEC-0003 R52.
    Command {
        /// `meta.input_hash` of the command (SPEC-0004 R11).
        input_hash: Sha256,
    },
    /// A result, by the dispatch it answers.
    Result {
        /// The hash of the `step_started` event the result answers (SPEC-0002 R21).
        dispatch: DispatchRef,
    },
    /// An observation, by the identity of the fact observed.
    Observation {
        /// The identity of the observed fact, used to ignore duplicates (SPEC-0003 R30).
        external_id: ExternalId,
    },
}

/// The members of the cause of an event, each optional, and the form the cause is read from:
/// the subset of the core has no `oneOf` and no negation, so the schema cannot refuse two of
/// them; the type refuses them.
#[derive(Deserialize, JsonSchema)]
struct CauseForm {
    /// `meta.input_hash` of the command that caused the event, 64 lower-case hexadecimal
    /// digits; the idempotency key of SPEC-0003 R52. At most one of `input_hash`, `dispatch`
    /// and `external_id` is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    input_hash: Option<Sha256>,
    /// The hash of the `step_started` event that the result which caused the event answers, 64
    /// lower-case hexadecimal digits (SPEC-0002 R21). At most one of `input_hash`, `dispatch`
    /// and `external_id` is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    dispatch: Option<DispatchRef>,
    /// The identity of the observed fact that caused the event, used to ignore duplicates
    /// (SPEC-0003 R30). At most one of `input_hash`, `dispatch` and `external_id` is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    external_id: Option<ExternalId>,
}

/// Why the members of a cause are not one class.
const NOT_ONE_CAUSE: &str = "an event carries at most one of input_hash, dispatch and external_id";

impl CauseForm {
    /// The cause these members give, `None` when they give none; an error when they give more
    /// than one.
    fn read<E: serde::de::Error>(self) -> Result<Option<Cause>, E> {
        match (self.input_hash, self.dispatch, self.external_id) {
            (None, None, None) => Ok(None),
            (Some(input_hash), None, None) => Ok(Some(Cause::Command { input_hash })),
            (None, Some(dispatch), None) => Ok(Some(Cause::Result { dispatch })),
            (None, None, Some(external_id)) => Ok(Some(Cause::Observation { external_id })),
            _ => Err(E::custom(NOT_ONE_CAUSE)),
        }
    }
}

/// An event of the ledger: the common fields of every kind and the payload `P` of its kind
/// (SPEC-0003, Common fields). The engine writes it; it is read back with its schema first
/// (ADR 0030 G1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Event<P> {
    /// Position in the ledger, from 0 (SPEC-0003 R60).
    pub seq: Seq,
    /// Kind of the event; selects the payload schema.
    pub kind: EventKind,
    /// Version of the schema of this kind, from 1 (SPEC-0003 R8, R22).
    pub schema_version: SchemaVersion,
    /// When the writer recorded the event, in UTC, in whole seconds (SPEC-0003 R27).
    pub recorded_at: Timestamp,
    /// Who caused the event.
    pub actor: Actor,
    /// Session in which the event occurred; absent for an event of no session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
    /// Tracker number of the issue concerned; absent for an event of no issue.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<IssueNumber>,
    /// What caused the event, written as its one member; absent when none of the classes
    /// caused it.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    /// Fields of the kind; `{}` for a kind without fields.
    pub payload: P,
    /// Hash of the previous event; 64 zeros for the genesis event (SPEC-0003 R2).
    pub prev_hash: Sha256,
    /// Hash of this event (SPEC-0003 R58).
    pub hash: Sha256,
}

/// An event of the ledger: the common fields of every kind and the fields of its kind in
/// `payload` (SPEC-0003, Common fields). At most one of `input_hash`, `dispatch` and
/// `external_id` is given: `input_hash` for an event caused by a command, `dispatch` for one
/// caused by a result, `external_id` for one caused by an observation.
// The schema of `Event` and the form it is read from, with the members of the cause in the
// event itself. The schema is named after the payload, `Event_<P>`, so that each kind has one
// name whatever the order in which the generator visits the types (#355, decided by the
// maintainer on 2026-11-28).
#[derive(Deserialize, JsonSchema)]
#[schemars(rename = "Event_{P}")]
struct EventForm<P> {
    /// Position in the ledger, from 0 (SPEC-0003 R60).
    seq: Seq,
    /// Kind of the event, a `snake_case` identifier of the event catalogue of SPEC-0003; selects
    /// the payload schema.
    kind: EventKind,
    /// Version of the schema of this kind, from 1 (SPEC-0003 R8, R22).
    schema_version: SchemaVersion,
    /// When the writer recorded the event: a time in UTC in whole seconds,
    /// `YYYY-MM-DDTHH:MM:SSZ` (SPEC-0003 R27).
    recorded_at: Timestamp,
    /// Who caused the event.
    actor: Actor,
    /// Session in which the event occurred; absent for an event of no session.
    #[serde(skip_serializing_if = "Option::is_none")]
    session: Option<SessionId>,
    /// Tracker number of the issue concerned, from 1; absent for an event of no issue.
    #[serde(skip_serializing_if = "Option::is_none")]
    issue: Option<IssueNumber>,
    #[serde(flatten)]
    cause: CauseForm,
    /// Fields of the kind; `{}` for a kind without fields.
    payload: P,
    /// Hash of the previous event, 64 lower-case hexadecimal digits; 64 zeros for the genesis
    /// event (SPEC-0003 R2).
    prev_hash: Sha256,
    /// Hash of this event, 64 lower-case hexadecimal digits (SPEC-0003 R58).
    hash: Sha256,
}

impl<'de, P: Deserialize<'de>> Deserialize<'de> for Event<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let form = EventForm::<P>::deserialize(deserializer)?;
        Ok(Self {
            seq: form.seq,
            kind: form.kind,
            schema_version: form.schema_version,
            recorded_at: form.recorded_at,
            actor: form.actor,
            session: form.session,
            issue: form.issue,
            cause: form.cause.read()?,
            payload: form.payload,
            prev_hash: form.prev_hash,
            hash: form.hash,
        })
    }
}

impl<P: JsonSchema> JsonSchema for Event<P> {
    fn schema_name() -> Cow<'static, str> {
        EventForm::<P>::schema_name()
    }

    // Each payload type gives its own definition of the header, as for `Envelope<D>`.
    fn schema_id() -> Cow<'static, str> {
        EventForm::<P>::schema_id()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        EventForm::<P>::json_schema(generator)
    }
}

#[cfg(test)]
mod tests;
