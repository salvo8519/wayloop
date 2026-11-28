//! The header of the ledger events (SPEC-0003, Common fields): its members, its cause of at
//! most one class, absent members left out, and its schema inside the rules of the contracts.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Actor, ActorKind, Cause, Event, EventKind, Seq};
use crate::contract::{Direction, schema_for};
use crate::fixtures::number;
use crate::hash::{DispatchRef, Sha256};
use crate::time::Timestamp;
use crate::value::{
    ActorId, EXTERNAL_ID_MAX_CHARS, ExternalId, IssueNumber, SchemaVersion, SessionId,
};

/// A payload of a test kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
struct Probe {
    /// A member of the test kind.
    note: String,
}

const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn event(cause: Option<Cause>) -> Event<Probe> {
    Event {
        seq: Seq::new(0),
        kind: EventKind::new("probe_recorded"),
        schema_version: SchemaVersion::new(number(1)),
        recorded_at: Timestamp::parse("2027-01-15T17:42:00Z").unwrap(),
        actor: Actor {
            kind: ActorKind::Engine,
            id: ActorId::new("wayloop"),
        },
        session: None,
        issue: None,
        cause,
        payload: Probe {
            note: "x".to_owned(),
        },
        prev_hash: Sha256::parse(ZEROS).unwrap(),
        hash: Sha256::from_digest(&[0xab; 32]),
    }
}

fn written(event: &Event<Probe>) -> Value {
    serde_json::to_value(event).unwrap()
}

#[test]
fn an_event_without_options_leaves_them_out_and_never_writes_null() {
    let value = written(&event(None));
    assert_eq!(
        value,
        json!({
            "seq": 0,
            "kind": "probe_recorded",
            "schema_version": 1,
            "recorded_at": "2027-01-15T17:42:00Z",
            "actor": {"kind": "engine", "id": "wayloop"},
            "payload": {"note": "x"},
            "prev_hash": ZEROS,
            "hash": Sha256::from_digest(&[0xab; 32]).as_str(),
        })
    );
    assert_eq!(
        serde_json::from_value::<Event<Probe>>(value).unwrap(),
        event(None)
    );
}

#[test]
fn each_cause_is_written_as_its_one_member() {
    let hash = Sha256::from_digest(&[7; 32]);
    let cases = [
        (
            Cause::Command {
                input_hash: hash.clone(),
            },
            "input_hash",
            json!(hash.as_str()),
        ),
        (
            Cause::Result {
                dispatch: DispatchRef::new(hash.clone()),
            },
            "dispatch",
            json!(hash.as_str()),
        ),
        (
            Cause::Observation {
                external_id: ExternalId::new("pull_request:12:opened"),
            },
            "external_id",
            json!("pull_request:12:opened"),
        ),
    ];
    for (cause, member, text) in cases {
        let mut full = event(Some(cause));
        full.session = Some(SessionId::new("session-5b0c7a1e-2027-01-15-01"));
        full.issue = Some(IssueNumber::new(number(12)));
        let value = written(&full);
        assert_eq!(value[member], text, "{member}");
        assert_eq!(value["session"], "session-5b0c7a1e-2027-01-15-01");
        assert_eq!(value["issue"], 12);
        let members = ["input_hash", "dispatch", "external_id"];
        let present: Vec<&str> = members
            .into_iter()
            .filter(|c| value.get(c).is_some())
            .collect();
        assert_eq!(present, [member]);
        assert_eq!(serde_json::from_value::<Event<Probe>>(value).unwrap(), full);
    }
}

#[test]
fn an_event_with_two_causes_is_refused() {
    let mut value = written(&event(None));
    value["input_hash"] = json!(ZEROS);
    value["external_id"] = json!("comment:1");
    let refused = serde_json::from_value::<Event<Probe>>(value).unwrap_err();
    assert!(refused.to_string().contains("at most one"), "{refused}");
}

#[test]
fn an_event_reads_its_time_only_in_whole_seconds() {
    let mut value = written(&event(None));
    value["recorded_at"] = json!("2027-01-15T17:42:00.5Z");
    assert!(serde_json::from_value::<Event<Probe>>(value).is_err());
}

#[test]
fn the_schema_of_the_header_is_a_closed_input_with_every_common_field() {
    let schema = schema_for::<Event<Probe>>(Direction::Input).unwrap();
    // Named after its payload (#355, decided by the maintainer on 2026-11-28).
    assert_eq!(schema["title"], "Event_Probe");
    assert_eq!(schema["additionalProperties"], false);
    let members: Vec<&str> = schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        members,
        [
            "actor",
            "dispatch",
            "external_id",
            "hash",
            "input_hash",
            "issue",
            "kind",
            "payload",
            "prev_hash",
            "recorded_at",
            "schema_version",
            "seq",
            "session",
        ]
    );
    assert_eq!(
        schema["required"],
        json!([
            "seq",
            "kind",
            "schema_version",
            "recorded_at",
            "actor",
            "payload",
            "prev_hash",
            "hash"
        ])
    );
    let format = |member: &str| schema["properties"][member]["format"].clone();
    assert_eq!(format("recorded_at"), "timestamp");
    for hash in ["hash", "prev_hash", "input_hash", "dispatch"] {
        assert_eq!(format(hash), "sha256", "{hash}");
    }
    assert_eq!(format("session"), "session-id");
    assert_eq!(
        schema["properties"]["external_id"]["maxLength"],
        EXTERNAL_ID_MAX_CHARS
    );
    assert_eq!(schema["properties"]["seq"]["minimum"], 0);
    // The output of a command that holds events uses the same type, open.
    let output = schema_for::<Event<Probe>>(Direction::Output).unwrap();
    assert!(output.get("additionalProperties").is_none());
}

/// A payload of a second test kind.
#[derive(JsonSchema)]
#[expect(dead_code, reason = "only its schema is generated")]
struct OtherProbe {
    /// A member of the second test kind.
    flag: bool,
}

/// A document that holds events of two kinds.
#[derive(JsonSchema)]
#[expect(dead_code, reason = "only its schema is generated")]
struct TwoKinds {
    /// An event of the first test kind.
    probe: Event<Probe>,
    /// An event of the second test kind.
    other: Event<OtherProbe>,
}

/// The document of [`TwoKinds`], with its members in the other order.
#[derive(JsonSchema)]
#[expect(dead_code, reason = "only its schema is generated")]
struct TwoKindsReversed {
    /// An event of the second test kind.
    other: Event<OtherProbe>,
    /// An event of the first test kind.
    probe: Event<Probe>,
}

/// The name of the definition that the member `member` of `schema` references.
fn definition_of(schema: &Value, member: &str) -> String {
    let reference = schema["properties"][member]["$ref"].as_str().unwrap();
    reference.strip_prefix("#/$defs/").unwrap().to_owned()
}

#[test]
fn the_header_of_each_payload_type_is_its_own_definition() {
    assert_ne!(
        Event::<Probe>::schema_id(),
        Event::<OtherProbe>::schema_id()
    );
    let schema = schemars::SchemaGenerator::default()
        .into_root_schema_for::<TwoKinds>()
        .to_value();
    let definition = |member: &str| {
        let name = definition_of(&schema, member);
        let payload = schema["$defs"][name.as_str()]["properties"]["payload"].clone();
        (name, payload)
    };
    let (probe, probe_payload) = definition("probe");
    let (other, other_payload) = definition("other");
    assert_ne!(probe, other);
    assert_eq!(probe_payload["$ref"], "#/$defs/Probe");
    assert_eq!(other_payload["$ref"], "#/$defs/OtherProbe");
}

#[test]
fn the_header_is_named_after_its_payload_whatever_the_order_of_the_types() {
    // `Event_<payload>`, never `Event2` by the order of the visit (#355, decided by the
    // maintainer on 2026-11-28).
    for schema in [
        schemars::SchemaGenerator::default()
            .into_root_schema_for::<TwoKinds>()
            .to_value(),
        schemars::SchemaGenerator::default()
            .into_root_schema_for::<TwoKindsReversed>()
            .to_value(),
    ] {
        assert_eq!(definition_of(&schema, "probe"), "Event_Probe");
        assert_eq!(definition_of(&schema, "other"), "Event_OtherProbe");
        assert!(schema["$defs"]["Event_Probe"].is_object(), "{schema}");
    }
}
