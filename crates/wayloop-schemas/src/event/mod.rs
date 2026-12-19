//! The header of every ledger event (SPEC-0003, Common fields and Contracts of the ledger).
//!
//! [`Event<P>`] holds the common fields of every kind and the payload `P` of its kind, as
//! [`Envelope<D>`](crate::Envelope) holds the data of a command: the header is defined once,
//! whatever specification owns the payload. Each kind of the catalogue is a contract of the area
//! `events`, `schemas/events/<kind>/v<N>.json`, whose schema is the header with the payload of
//! that kind and the constants `kind` and `schema_version` of its contract ([`Payload`]). The
//! payloads of the kinds the engine builds are in [`kinds`] and [`checklist`] (owned by
//! SPEC-0003) and [`machine`] (owned by SPEC-0002), with the value forms only they use in
//! [`values`]; their contracts are listed once, in `contract::EVENTS`.
//!
//! The engine reads back every event it wrote, so the contracts of the events are inputs: every
//! object is closed. An optional member is left out, never written `null` (ADR 0009 C2).

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize};

use crate::Reason;
use crate::contract::{Contract, rules};
use crate::hash::{DispatchRef, Sha256};
use crate::time::Timestamp;
use crate::value::{ActorId, ExternalId, IssueNumber, SchemaVersion, SessionId, TrackerHandle};

pub use crate::contract::EventPayload;

pub mod checklist;
pub mod kinds;
pub mod machine;
pub mod values;

/// The payload of a kind of event: the contract of the kind, whose name is the kind and whose
/// current version is the `schema_version` of a current event of the kind. The registry of the
/// contracts (`contract::EVENTS`) implements it for every payload, once per kind.
pub trait Payload {
    /// The contract of the kind, `events/<kind>`.
    const CONTRACT: Contract;
    /// The kind, the name of its contract.
    const KIND: EventKind = EventKind::new(Self::CONTRACT.name);
}

/// The rules of a payload that its schema cannot state, because the subset of the interpreter has
/// no negation and no comparison of two values: a member that is given only under a condition,
/// or a value that must stand in a relation to another (ADR 0030 G1, as amended on 2026-11-28).
/// Reading an [`Event<P>`] calls [`Rules::check`] after its members are read, and a payload
/// that breaks a rule is refused with the reason `conflict`, which the loader of the ledger
/// reports with the code `event_schema` (SPEC-0003, Contracts of the ledger). Each rule is also
/// written in the description of its member, so that a client reads it. A payload without such
/// a rule keeps the default, which accepts it.
pub trait Rules {
    /// Whether the payload keeps its rules; `issue` is the issue of the header of its event,
    /// which a payload names by leaving its subject out.
    ///
    /// # Errors
    ///
    /// The rule the payload breaks, in words, when it breaks one.
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        let _ = issue;
        Ok(())
    }
}

/// `Ok` when `holds`, the rule `why` broken otherwise: the one form of a rule of [`Rules`], and
/// of the rules of the fold of the ledger in the core.
///
/// # Errors
///
/// `why` when the rule does not hold.
pub const fn rule(holds: bool, why: &'static str) -> Result<(), &'static str> {
    if holds { Ok(()) } else { Err(why) }
}

/// The rule of an event about one issue, which a payload names by leaving its subject out: the
/// header gives the issue.
pub(crate) const fn of_an_issue(issue: Option<IssueNumber>) -> Result<(), &'static str> {
    rule(
        issue.is_some(),
        "the event is about the issue of the header, which is given",
    )
}

/// The rule of a choice written as a discriminant and one member per value (ADR 0009 C4): of
/// the values `all`, the member of `chosen` is given and the member of no other value, as
/// `given` tells for each value. The schema requires the member of the chosen value; this rule
/// refuses the others, which the subset cannot state.
pub(crate) fn one_member_of<K: Copy + PartialEq>(
    all: &[K],
    chosen: K,
    given: impl Fn(K) -> bool,
    why: &'static str,
) -> Result<(), &'static str> {
    rule(
        all.iter().all(|value| given(*value) == (*value == chosen)),
        why,
    )
}

/// The reasons with which a contract type refuses a document that its schema accepts: a value
/// out of its form (`syntax`), a list with a repeated key (`duplicate`), and a rule of
/// [`Rules`] or of the cause (`conflict`).
pub const RULE_REASONS: [Reason; 3] = [Reason::Syntax, Reason::Duplicate, Reason::Conflict];

/// The words that start the message of every refusal of [`refuse`], before the reason.
const REFUSED: &str = "refused with the reason ";

/// The error that refuses a document breaking a rule its schema cannot state, with `reason`, one
/// of [`RULE_REASONS`], and `why`: the one form of such an error, which [`refusal_reason`]
/// reads back.
pub(crate) fn refuse<E: serde::de::Error>(reason: Reason, why: &str) -> E {
    E::custom(format_args!("{REFUSED}{}: {why}", reason.id()))
}

/// The reason of a refusal written by `refuse` of this module, read from the message of the
/// error of reading a document into its type; `None` for any other failure, which is internal
/// when the schema accepted the document (ADR 0030 G1). The loader of the ledger reports the
/// reason with the code `event_schema`.
#[must_use]
pub fn refusal_reason(message: &str) -> Option<Reason> {
    let (reason, _) = message.strip_prefix(REFUSED)?.split_once(':')?;
    Reason::from_id(reason).filter(|reason| RULE_REASONS.contains(reason))
}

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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Actor {
    /// What kind of actor caused the event.
    pub kind: ActorKind,
    /// The identifier of the actor, as its kind spells it: the holder of an agent session, the
    /// name of the engine or of the tracker, or, for a person, the tracker handle, `@` and the
    /// user name in lower case, the one spelling of a person (#356, decided by the maintainer on
    /// 2026-11-28); an actor of kind `person` with another spelling is refused.
    pub id: ActorId,
}

/// The members of an [`Actor`], read before the form of the identifier of a person is checked.
#[derive(Deserialize)]
struct ActorForm {
    kind: ActorKind,
    id: ActorId,
}

/// Why an actor of kind `person` is refused: its identifier is not a tracker handle.
const NOT_A_HANDLE: &str =
    "the identifier of a person is a tracker handle, @ and the user name in lower case";

impl<'de> Deserialize<'de> for Actor {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let ActorForm { kind, id } = ActorForm::deserialize(deserializer)?;
        if kind == ActorKind::Person && !TrackerHandle::accepts(id.as_str()) {
            return Err(refuse(Reason::Syntax, NOT_A_HANDLE));
        }
        Ok(Self { kind, id })
    }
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
            _ => Err(refuse(Reason::Conflict, NOT_ONE_CAUSE)),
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

impl<P> Event<P> {
    /// The same event with the payload `wrap` gives for its payload: the header unchanged.
    pub fn with_payload<Q>(self, wrap: impl FnOnce(P) -> Q) -> Event<Q> {
        Event {
            seq: self.seq,
            kind: self.kind,
            schema_version: self.schema_version,
            recorded_at: self.recorded_at,
            actor: self.actor,
            session: self.session,
            issue: self.issue,
            cause: self.cause,
            payload: wrap(self.payload),
            prev_hash: self.prev_hash,
            hash: self.hash,
        }
    }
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

impl<'de, P: Deserialize<'de> + Rules> Deserialize<'de> for Event<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let form = EventForm::<P>::deserialize(deserializer)?;
        form.payload
            .check(form.issue)
            .map_err(|why| refuse(Reason::Conflict, why))?;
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

impl<P: JsonSchema + Payload> JsonSchema for Event<P> {
    fn schema_name() -> Cow<'static, str> {
        EventForm::<P>::schema_name()
    }

    // Each payload type gives its own definition of the header, as for `Envelope<D>`.
    fn schema_id() -> Cow<'static, str> {
        EventForm::<P>::schema_id()
    }

    /// The header with the payload `P`, and the constants of the contract of its kind: `kind`
    /// is its name and `schema_version` its current version (ADR 0030 G5).
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = EventForm::<P>::json_schema(generator);
        rules::constants(&mut schema, &P::CONTRACT);
        schema
    }
}

#[cfg(test)]
mod tests;
