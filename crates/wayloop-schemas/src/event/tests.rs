//! The header of the ledger events (SPEC-0003, Common fields): its members, its cause of at
//! most one class, absent members left out, and its schema inside the rules of the contracts.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use core::num::NonZeroU32;

use super::{
    Actor, ActorKind, Cause, Event, EventKind, Payload, RULE_REASONS, Rules, Seq, refusal_reason,
};
use crate::Reason;
use crate::contract::{Area, Contract, Direction, schema_for};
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

/// The contract of a test kind `name`, with no file.
const fn probe_contract(name: &'static str) -> Contract {
    Contract {
        area: Area::Events,
        name,
        version: NonZeroU32::MIN,
        files: &[],
    }
}

impl Payload for Probe {
    const CONTRACT: Contract = probe_contract("probe_recorded");
}

/// The rule of the test kind: its note is never `broken`.
impl Rules for Probe {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        if self.note == "broken" {
            Err("the note of a probe is never broken")
        } else {
            Ok(())
        }
    }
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

/// The reason with which reading `value` as an event of the test kind is refused.
fn refused(value: Value) -> Option<Reason> {
    let error = serde_json::from_value::<Event<Probe>>(value).unwrap_err();
    refusal_reason(&error.to_string())
}

#[test]
fn an_event_with_two_causes_is_refused_with_conflict() {
    let mut value = written(&event(None));
    value["input_hash"] = json!(ZEROS);
    value["external_id"] = json!("comment:1");
    assert_eq!(refused(value), Some(Reason::Conflict));
}

#[test]
fn a_payload_that_breaks_its_rule_is_refused_with_conflict() {
    let mut value = written(&event(None));
    value["payload"]["note"] = json!("broken");
    assert_eq!(refused(value), Some(Reason::Conflict));
}

#[test]
fn a_person_is_spelt_as_a_tracker_handle_in_lower_case() {
    // D1 of #356, decided by the maintainer on 2026-11-28: one spelling of a person.
    for (id, accepted) in [
        ("@example-owner", true),
        ("example-owner", false),
        ("@Example-Owner", false),
        ("@", false),
    ] {
        let mut value = written(&event(None));
        value["actor"] = json!({"kind": "person", "id": id});
        let read = serde_json::from_value::<Event<Probe>>(value.clone());
        assert_eq!(read.is_ok(), accepted, "{id}");
        if !accepted {
            assert_eq!(refused(value), Some(Reason::Syntax), "{id}");
        }
    }
    // Any other kind of actor keeps the spelling of its kind.
    let mut value = written(&event(None));
    value["actor"] = json!({"kind": "agent", "id": "Agent-Lane-1"});
    assert!(serde_json::from_value::<Event<Probe>>(value).is_ok());
}

#[test]
fn a_failure_that_is_not_a_refusal_of_a_rule_has_no_reason() {
    let mut value = written(&event(None));
    value["seq"] = json!("first");
    assert_eq!(refused(value), None);
    assert_eq!(refusal_reason("refused with the reason missing: x"), None);
    assert_eq!(refusal_reason("refused with the reason conflict"), None);
    for reason in RULE_REASONS {
        let message = format!("refused with the reason {reason}: why");
        assert_eq!(refusal_reason(&message), Some(reason));
    }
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

impl Payload for OtherProbe {
    const CONTRACT: Contract = probe_contract("other_probe_recorded");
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

#[test]
fn a_sorted_set_reads_only_a_list_sorted_by_code_point_without_duplicates() {
    use super::values::SortedSet;
    use crate::value::ToolName;
    let names = |list: &[&str]| list.iter().map(|n| ToolName::new(*n)).collect::<Vec<_>>();
    let sorted = SortedSet::new(names(&["Zeta", "alpha", "beta"])).unwrap();
    assert_eq!(sorted.items().len(), 3);
    assert_eq!(
        serde_json::to_value(&sorted).unwrap(),
        json!(["Zeta", "alpha", "beta"])
    );
    assert_eq!(
        SortedSet::<ToolName>::new(Vec::new()).map(|s| s.items().len()),
        Ok(0)
    );
    // D6 of #356: a repeated key is `duplicate`, a list out of order is `syntax`.
    assert_eq!(
        SortedSet::new(names(&["beta", "alpha"])),
        Err(Reason::Syntax)
    );
    assert_eq!(
        SortedSet::new(names(&["alpha", "alpha"])),
        Err(Reason::Duplicate)
    );
    assert_eq!(SortedSet::new(names(&["a", "b", "a"])), Err(Reason::Syntax));
    let read: SortedSet<ToolName> = serde_json::from_value(json!(["a", "b"])).unwrap();
    assert_eq!(read, SortedSet::new(names(&["a", "b"])).unwrap());
    for (list, reason) in [
        (json!(["b", "a"]), Reason::Syntax),
        (json!(["a", "a"]), Reason::Duplicate),
    ] {
        let refused = serde_json::from_value::<SortedSet<ToolName>>(list).unwrap_err();
        assert_eq!(refusal_reason(&refused.to_string()), Some(reason));
    }
    // Its schema is the schema of the list, inlined.
    assert!(<SortedSet<ToolName> as JsonSchema>::inline_schema());
    let mut generator = schemars::SchemaGenerator::default();
    let schema = SortedSet::<ToolName>::json_schema(&mut generator).to_value();
    assert_eq!(schema["type"], "array");
}

#[test]
fn a_list_in_any_order_is_sorted_into_a_set_or_gives_each_repeated_entry_once() {
    // #537, decided by the maintainer on 2026-12-27: the order of a list of the policy carries
    // no meaning, so the set is sorted from it, with the first entry of each key; each later entry
    // of a key is a repeat, named by its index with the index of the first entry of that key, in
    // the order given.
    use super::values::{Repeat, SortedSet};
    use crate::value::ToolName;
    let names = |list: &[&str]| list.iter().map(|n| ToolName::new(*n)).collect::<Vec<_>>();
    let (sorted, repeats) = SortedSet::sorted(names(&["rust", "docs", "Zeta"]));
    assert!(repeats.is_empty());
    assert_eq!(
        serde_json::to_value(&sorted).unwrap(),
        json!(["Zeta", "docs", "rust"])
    );
    let (empty, repeats) = SortedSet::<ToolName>::sorted(Vec::new());
    assert_eq!((empty.items().len(), repeats.len()), (0, 0));
    let repeat = |index, first| Repeat { index, first };
    let (kept, repeats) = SortedSet::sorted(names(&["b", "a", "b", "c", "a", "b"]));
    assert_eq!(serde_json::to_value(&kept).unwrap(), json!(["a", "b", "c"]));
    assert_eq!(repeats, [repeat(2, 0), repeat(4, 1), repeat(5, 0)]);
}

#[test]
fn two_sorted_sets_are_disjoint_when_no_key_is_in_both() {
    use super::values::SortedSet;
    use crate::value::ToolName;
    let set = |list: &[&str]| {
        SortedSet::new(list.iter().map(|n| ToolName::new(*n)).collect::<Vec<_>>()).unwrap()
    };
    for (a, b, disjoint) in [
        (set(&[]), set(&[]), true),
        (set(&["docs"]), set(&[]), true),
        (set(&["docs", "unit"]), set(&["rust", "zeta"]), true),
        (set(&["docs", "rust"]), set(&["rust"]), false),
        (set(&["a", "b", "z"]), set(&["c", "z"]), false),
    ] {
        assert_eq!(a.is_disjoint(&b), disjoint, "{a:?} {b:?}");
        assert_eq!(b.is_disjoint(&a), disjoint, "{b:?} {a:?}");
    }
}

/// The names of the members that the schema of `T` declares, in byte order.
fn members_of<T: JsonSchema>() -> Vec<String> {
    let schema = schema_for::<T>(Direction::Input).unwrap();
    schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect()
}

#[test]
fn a_change_of_the_configuration_has_the_members_of_the_configuration_each_optional() {
    use super::machine::{
        Budgets, BudgetsChange, ConfigurationChange, LedgerBudgets, LedgerBudgetsChange, Limits,
        LimitsChange, LimitsSet, PolicyRules, PolicyRulesChange, PolicySet, Settings,
        SettingsChange,
    };
    let pairs = [
        (members_of::<Limits>(), members_of::<LimitsChange>()),
        (members_of::<Budgets>(), members_of::<BudgetsChange>()),
        (
            members_of::<LedgerBudgets>(),
            members_of::<LedgerBudgetsChange>(),
        ),
        (members_of::<Settings>(), members_of::<SettingsChange>()),
        (
            members_of::<PolicyRules>(),
            members_of::<PolicyRulesChange>(),
        ),
    ];
    for (full, partial) in &pairs {
        assert_eq!(full, partial);
    }
    for schema in [
        schema_for::<LimitsChange>(Direction::Input).unwrap(),
        schema_for::<SettingsChange>(Direction::Input).unwrap(),
        schema_for::<PolicyRulesChange>(Direction::Input).unwrap(),
        schema_for::<ConfigurationChange>(Direction::Input).unwrap(),
    ] {
        assert!(schema.get("required").is_none(), "{schema}");
    }
    // A configuration change proposes the keys of `limits_set` and of `policy_set`, and only
    // those.
    let mut keys: Vec<String> = members_of::<Settings>()
        .into_iter()
        .chain(members_of::<PolicyRules>())
        .collect();
    keys.sort();
    assert_eq!(members_of::<ConfigurationChange>(), keys);
    let mut recorded: Vec<String> = members_of::<LimitsSet>()
        .into_iter()
        .chain(members_of::<PolicySet>())
        .filter(|k| !["approved_by", "gate", "policy_revision"].contains(&k.as_str()))
        .collect();
    recorded.sort();
    assert_eq!(recorded, keys);
}

#[test]
fn the_kinds_of_budget_scope_are_the_budgets_of_limits_set() {
    use super::machine::{BudgetKind, Budgets};
    let mut kinds: Vec<String> = BudgetKind::ALL.iter().map(|k| k.id().to_owned()).collect();
    kinds.sort();
    assert_eq!(members_of::<Budgets>(), kinds);
}

#[test]
fn the_header_of_a_kind_holds_its_kind_and_its_version_as_constants() {
    let schema = schema_for::<Event<Probe>>(Direction::Input).unwrap();
    assert_eq!(schema["properties"]["kind"]["const"], "probe_recorded");
    assert_eq!(schema["properties"]["schema_version"]["const"], 1);
    assert_eq!(Probe::KIND, EventKind::new("probe_recorded"));
}

/// An event of the kind `kind` with `payload`, as the ledger writes it.
fn ledger_event(kind: &str, payload: &Value) -> Value {
    json!({
        "seq": 3, "kind": kind, "schema_version": 1, "recorded_at": "2027-01-15T17:42:00Z",
        "actor": {"kind": "engine", "id": "wayloop"}, "issue": 7,
        "payload": payload, "prev_hash": ZEROS, "hash": ZEROS
    })
}

#[test]
fn the_closed_enum_of_the_payloads_names_every_registered_kind_once_in_its_order() {
    // #48, decided by the maintainer on 2026-12-19: `apply` matches on one closed enum of the
    // payloads, which the registry of the kinds generates, so that no kind is left out.
    use crate::contract::{EVENTS, EventPayload};
    let names: Vec<String> = EventPayload::KINDS
        .iter()
        .map(|k| k.id().to_owned())
        .collect();
    let registered: Vec<String> = EVENTS.iter().map(|c| c.name.to_owned()).collect();
    assert_eq!(names, registered);
}

#[test]
fn an_event_reads_into_the_variant_of_its_kind_and_writes_back_unchanged() {
    use super::machine::IssueBlocked;
    use crate::contract::EventPayload;
    use crate::state::HoldReason;
    let written = ledger_event("issue_blocked", &json!({"reason": "turn_limit"}));
    let read = EventPayload::read(&written).unwrap();
    assert_eq!(
        read.payload,
        EventPayload::IssueBlocked(IssueBlocked {
            reason: HoldReason::TurnLimit,
            gate: None,
        })
    );
    assert_eq!(read.payload.kind(), read.kind);
    assert_eq!(serde_json::to_value(&read).unwrap(), written);
    let empty = ledger_event("lease_renewed", &json!({}));
    let read = EventPayload::read(&empty).unwrap();
    assert_eq!(serde_json::to_value(&read).unwrap(), empty);
}

#[test]
fn an_event_of_a_kind_not_registered_or_without_a_kind_is_not_read() {
    use crate::contract::EventPayload;
    assert!(EventPayload::read(&ledger_event("probe_recorded", &json!({"note": "x"}))).is_err());
    let mut kindless = ledger_event("lease_renewed", &json!({}));
    kindless.as_object_mut().unwrap().remove("kind");
    assert!(EventPayload::read(&kindless).is_err());
}

#[test]
fn an_event_read_through_the_closed_enum_keeps_the_rules_of_its_payload() {
    // The rule of `issue_blocked`: a gate only for the reason `question`; refused with
    // `conflict` as by the type of the kind.
    use crate::contract::EventPayload;
    let broken = ledger_event(
        "issue_blocked",
        &json!({"reason": "turn_limit", "gate": ZEROS}),
    );
    let refused = EventPayload::read(&broken).unwrap_err().to_string();
    assert_eq!(
        refusal_reason(&refused),
        Some(Reason::Conflict),
        "{refused}"
    );
}

#[test]
fn an_executor_call_is_the_record_without_its_step_and_its_phase() {
    // SPEC-0002, the frame of a result (#426, decided by the maintainer on 2026-12-21, Q73 and
    // Q77): the runtime knows the members of `ExecutorCall`; the engine adds `step` and `phase`,
    // from the dispatch of a result or from the step of a late hand-over.
    use super::kinds::{ExecutorCall, ExecutorCallRecorded};
    let call = json!({
        "role": "implementer", "executor": "claude_code", "model": "model-a", "effort": "high",
        "model_turns": 3, "tokens_in": 1200, "tokens_out": 300, "duration_ms": 5400,
        "cost_source": "provider_reported", "cost": {"cost_micros": 12000, "currency": "USD"}
    });
    let read: ExecutorCall = serde_json::from_value(call.clone()).unwrap();
    assert_eq!(serde_json::to_value(&read).unwrap(), call);
    let mut recorded = call.clone();
    recorded["step"] = json!("build");
    recorded["phase"] = json!("delivery");
    let record: ExecutorCallRecorded = serde_json::from_value(recorded.clone()).unwrap();
    assert_eq!(record.call, read);
    assert_eq!(serde_json::to_value(&record).unwrap(), recorded);
    let members = |schema: &Value| -> Vec<String> {
        let mut names: Vec<String> = schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        names.sort_unstable();
        names
    };
    let of_call = schema_for::<ExecutorCall>(Direction::Input).unwrap();
    let of_record = schema_for::<ExecutorCallRecorded>(Direction::Input).unwrap();
    let mut expected = members(&of_call);
    expected.extend(["phase".to_owned(), "step".to_owned()]);
    expected.sort_unstable();
    assert_eq!(members(&of_record), expected);
    assert!(of_call["properties"].get("step").is_none());
    assert_eq!(of_call["allOf"], of_record["allOf"]);
}

#[test]
fn an_error_of_a_rejected_result_keeps_the_pointers_of_its_error() {
    // SPEC-0003 Payloads, SPEC-0002 section Errors (`objection_unruled`, AC130): the other
    // values involved, such as each objection without a ruling, are kept in `pointers`, left
    // out when the error names none (#48, decided by the maintainer on 2026-12-22).
    use super::kinds::RejectedError;
    use crate::error::{Code, Error, Pointer};
    let objections = Pointer::root().join("objections");
    let error = Error::new(
        Code::new("objection_unruled"),
        "An objection has no ruling.",
        objections.clone(),
        Reason::Missing,
    );
    let without = serde_json::to_value(RejectedError::from(&error)).unwrap();
    assert_eq!(
        without,
        json!({"code": "objection_unruled", "pointer": "/objections", "reason": "missing"})
    );
    let with = error.with_pointers([objections.join_index(1), objections.join_index(3)]);
    let written = serde_json::to_value(RejectedError::from(&with)).unwrap();
    assert_eq!(
        written["pointers"],
        json!(["/objections/1", "/objections/3"])
    );
    let read: RejectedError = serde_json::from_value(written.clone()).unwrap();
    assert_eq!(serde_json::to_value(&read).unwrap(), written);
    assert_eq!(
        members_of::<RejectedError>(),
        ["code", "expected", "found", "pointer", "pointers", "reason"]
    );
    let schema = schema_for::<RejectedError>(Direction::Input).unwrap();
    assert_eq!(schema["required"], json!(["code", "pointer", "reason"]));
}

#[test]
fn the_recorded_policy_holds_the_types_of_commits_and_branches_bounded_as_the_policy() {
    // #529, decided by the maintainer on 2026-12-26: the recorded policy carries the types of
    // the project policy, the list that a `branch_type` is checked against at a claim; sorted by
    // code point, each once, at most `Policy::TYPES_MAX`, each a name of the policy.
    use super::machine::{PolicyRules, PolicyRulesChange, PolicySet};
    use crate::validate::Policy;
    assert!(members_of::<PolicyRules>().contains(&"types".to_owned()));
    let schema = schema_for::<PolicySet>(Direction::Input).unwrap();
    assert!(
        schema["required"]
            .as_array()
            .unwrap()
            .contains(&json!("types")),
        "{schema}"
    );
    let types = &schema["properties"]["types"];
    assert_eq!(types["maxItems"], json!(Policy::TYPES_MAX), "{types}");
    // At least one type (#529, decided by the maintainer on 2026-12-26), and the bound written
    // in the description is the constant.
    assert_eq!(types["minItems"], json!(1), "{types}");
    let bound = format!("at most {}", Policy::TYPES_MAX);
    assert!(
        types["description"].as_str().unwrap().contains(&bound),
        "{types}"
    );
    assert_eq!(types["items"]["format"], "policy-name", "{types}");
    let change = schema_for::<PolicyRulesChange>(Direction::Input).unwrap();
    assert_eq!(
        change["properties"]["types"]["maxItems"],
        json!(Policy::TYPES_MAX)
    );
    let unsorted: Result<PolicyRulesChange, _> =
        serde_json::from_value(json!({"types": ["fix", "feat"]}));
    assert!(unsorted.is_err());
    let read: PolicyRulesChange =
        serde_json::from_value(json!({"types": ["feat", "fix"]})).unwrap();
    assert_eq!(
        serde_json::to_value(&read).unwrap(),
        json!({"types": ["feat", "fix"]})
    );
}
