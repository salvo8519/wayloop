//! The lines of the ledger in the core (SPEC-0002 T3): finishing the events to append and
//! verifying the lines of a ledger (SPEC-0003 R2, R4, R22, R23, R29, R57 to R60; SPEC-0002 R1).
//! The fixtures of `specs/0003-ledger/examples/` are read by the tests of `wayloop-cli`
//! (`tests/ledger_examples.rs`), since a test of the core reads no file; the tests here build
//! their ledgers with [`finish`].
// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use core::num::NonZeroU64;
use std::sync::OnceLock;

use proptest::prelude::*;
use serde_json::{Map, Value, json};
use sha2::Digest as _;
use wayloop_core::canonical::canonical_json;
use wayloop_core::ledger::encode::{Last, event_hash, finish, genesis_prev_hash, integer_errors};
use wayloop_core::ledger::verify::{Chain, EventSchemas, Stopped, TornTail};
use wayloop_core::ledger::{
    BROKEN_CHAIN, EVENT_KIND_UNKNOWN, EVENT_SCHEMA, EVENT_TOO_LARGE, EVENT_VERSION_UNKNOWN,
    FORMAT_VERSION, LEDGER_CHAIN_BROKEN, LEDGER_FORMAT_UNKNOWN, LEDGER_GENESIS,
    LEDGER_HASH_MISMATCH, LEDGER_LINE_MALFORMED, LEDGER_SEQUENCE_GAP, LINE_LIMIT_BYTES,
    UNSUPPORTED,
};
use wayloop_core::{Envelope, Error, ErrorReport, Reason, Source};
use wayloop_schemas::event::Seq;
use wayloop_schemas::event::kinds::LINE_LIMIT_MIN_BYTES;
use wayloop_schemas::event::values::ByteLimit;
use wayloop_schemas::hash::Sha256;
use wayloop_schemas::state::Integrity;
use wayloop_schemas::value::{CommonDirPath, EngineVersion, Line};

/// The path of the first segment, relative to the git common directory.
const SEGMENT: &str = "wayloop/ledger/000000000000.jsonl";

/// The time of the events of the tests.
const AT: &str = "2027-01-15T09:00:00Z";

fn segment() -> CommonDirPath {
    CommonDirPath::new(SEGMENT)
}

fn limit(bytes: u64) -> ByteLimit {
    ByteLimit::new(NonZeroU64::new(bytes).unwrap())
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(members) => members,
        other => panic!("not an object: {other}"),
    }
}

/// The genesis event of the tests, without `seq`, `prev_hash` and `hash`, with `payload` changed
/// by `change`.
fn genesis_with(change: impl FnOnce(&mut Map<String, Value>)) -> Map<String, Value> {
    let mut event = object(json!({
        "kind": "ledger_created", "schema_version": 1, "recorded_at": AT,
        "actor": {"kind": "engine", "id": "wayloop"},
        "input_hash": "d30bbf4301770f51bde2304313de574d603d6a5a19f625ef5a8069006476b1b8",
        "payload": {
            "ledger_id": "5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54",
            "format_version": FORMAT_VERSION, "hash_algorithm": "sha256",
            "canonicalization": "rfc8785", "line_limit_bytes": LINE_LIMIT_BYTES,
            "min_engine_version": "0.1.0"
        }
    }));
    change(event["payload"].as_object_mut().unwrap());
    event
}

fn genesis() -> Map<String, Value> {
    genesis_with(|_| {})
}

/// An event of the kind `kind` with `payload`, recorded at `at`.
fn event(kind: &str, at: &str, payload: &Value) -> Map<String, Value> {
    object(json!({
        "kind": kind, "schema_version": 1, "recorded_at": at,
        "actor": {"kind": "engine", "id": "wayloop"}, "payload": payload
    }))
}

fn renewal(at: &str) -> Map<String, Value> {
    let mut renewal = event("lease_renewed", at, &json!({}));
    renewal.insert(
        "session".to_owned(),
        "session-5b0c7a1e-2027-01-15-01".into(),
    );
    renewal.insert("issue".to_owned(), 12.into());
    renewal
}

/// The schemas of the kinds, loaded once for every test.
fn schemas() -> &'static EventSchemas {
    static SCHEMAS: OnceLock<EventSchemas> = OnceLock::new();
    SCHEMAS.get_or_init(|| EventSchemas::load().unwrap())
}

/// The verification of a ledger of one segment, its last: the chain as far as it verified and
/// the outcome of the segment.
struct Verified {
    chain: Chain<'static>,
    outcome: Result<Option<TornTail>, Box<Stopped>>,
}

impl Verified {
    fn chain(&self) -> &Chain<'static> {
        &self.chain
    }

    fn torn_tail(&self) -> Option<&TornTail> {
        self.outcome.as_ref().ok().and_then(Option::as_ref)
    }

    fn stopped(&self) -> Option<&Stopped> {
        self.outcome.as_ref().err().map(AsRef::as_ref)
    }

    /// The codes of the errors of the line that stopped the verification, in order.
    fn codes(&self) -> Vec<&str> {
        let report = self.stopped().unwrap().report();
        report.errors().map(|error| error.code().id()).collect()
    }

    /// The integrity of the ledger; a test that stops on a failure of the engine has none.
    fn integrity(&self) -> Integrity {
        self.stopped()
            .map_or(Some(Integrity::Valid), Stopped::integrity)
            .unwrap()
    }
}

/// Verifies `bytes` as the one segment of a ledger.
fn verify(segment: &CommonDirPath, bytes: &[u8]) -> Verified {
    let mut chain = Chain::new(schemas());
    let outcome = chain.segment(segment, bytes, true);
    Verified { chain, outcome }
}

/// The text of the ledger of `events`, finished from the genesis event.
fn ledger(events: Vec<Map<String, Value>>) -> String {
    finish(events, None, limit(LINE_LIMIT_BYTES))
        .unwrap()
        .iter()
        .map(|finished| finished.line().to_owned())
        .collect()
}

/// The first error that stops the verification of `text`.
fn first_error(text: &str) -> Error {
    let verified = verify(&segment(), text.as_bytes());
    verified.stopped().unwrap().report().first().clone()
}

/// Sets `member` of `object` to `value`, or removes it when `value` is `None`.
fn set_or_remove(object: &mut Map<String, Value>, member: &str, value: Option<Value>) {
    match value {
        Some(value) => object.insert(member.to_owned(), value),
        None => object.remove(member),
    };
}

/// The verification of `text` and the one error that stops it, checked to be an `event_schema`
/// error with `reason` (`member` names the case in the messages of the assertions).
fn the_one_schema_error(text: &str, member: &str, reason: Reason) -> (Verified, Error) {
    let verified = verify(&segment(), text.as_bytes());
    let report = verified.stopped().unwrap().report();
    assert_eq!(report.errors().count(), 1, "{member} {reason:?}");
    let error = report.first().clone();
    assert_eq!(error.code(), &EVENT_SCHEMA, "{member} {reason:?}");
    assert_eq!(error.reason(), reason, "{member}");
    (verified, error)
}

fn at_line(n: u64) -> Source {
    Source::Ledger {
        ledger: segment(),
        line: Line::new(NonZeroU64::new(n).unwrap()),
    }
}

#[test]
fn spec_0002_ac58_finished_events_follow_the_last_event_and_verify() {
    let h41 = Sha256::from_digest(&[41; 32]);
    let last = Last {
        seq: Seq::new(41),
        hash: h41.clone(),
    };
    let at = "2027-01-15T10:00:00Z";
    let drafts = vec![renewal(at), renewal(at), renewal(at)];
    let finished = finish(drafts, Some(&last), limit(LINE_LIMIT_BYTES)).unwrap();
    let mut previous = h41;
    for (finished, seq) in finished.iter().zip(42..) {
        let line = finished.line();
        assert!(line.ends_with('\n') && !line.trim_end_matches('\n').contains('\n'));
        let written: Value = serde_json::from_str(line).unwrap();
        assert_eq!(written["seq"], seq);
        assert_eq!(written["prev_hash"], previous.as_str());
        assert_eq!(written["recorded_at"], at);
        let hash = event_hash(written.as_object().unwrap());
        assert_eq!(written["hash"], hash.as_str());
        assert_eq!(finished.last().seq, Seq::new(seq));
        assert_eq!(finished.last().hash, hash);
        assert_eq!(format!("{}\n", canonical_json(&written)), line);
        previous = hash;
    }
    assert_eq!(finished.last().unwrap().last().seq, Seq::new(44));
}

#[test]
fn ac56_a_ledger_finished_from_its_genesis_event_verifies_to_its_last_event() {
    let events = vec![genesis(), renewal("2027-01-15T09:00:05Z"), renewal(AT)];
    let drafts = events.clone();
    let finished = finish(drafts, None, limit(LINE_LIMIT_BYTES)).unwrap();
    let first: Value = serde_json::from_str(finished[0].line()).unwrap();
    assert_eq!(first["seq"], 0);
    assert_eq!(first["prev_hash"], genesis_prev_hash().as_str());
    assert_eq!(genesis_prev_hash().as_str(), "0".repeat(64));
    // The third event is recorded earlier than the second: verification stops on it.
    let text = ledger(events);
    let verified = verify(&segment(), text.as_bytes());
    assert_eq!(verified.integrity(), Integrity::Broken);
    assert_eq!(verified.chain().last(), Some(finished[1].last()));
    let text = ledger(vec![
        genesis(),
        renewal(AT),
        renewal("2027-01-15T09:00:05Z"),
    ]);
    let verified = verify(&segment(), text.as_bytes());
    assert_eq!(verified.integrity(), Integrity::Valid);
    // A valid ledger takes appends; only a ledger whose verification stopped refuses them.
    assert!(!verified.chain().refuses_appends());
    assert_eq!(verified.chain().last().unwrap().seq, Seq::new(2));
    assert_eq!(
        verified
            .chain()
            .min_engine_version()
            .map(EngineVersion::as_str),
        Some("0.1.0")
    );
    assert_eq!(verified.torn_tail(), None);
}

#[test]
fn ac57_property_the_hash_ignores_the_order_of_the_members_and_their_hash() {
    // A fixed case before the property: the hash of R58 by an independent SHA-256.
    let event = object(json!({"seq": 1, "kind": "lease_renewed", "hash": "x", "payload": {}}));
    let body = r#"{"kind":"lease_renewed","payload":{},"seq":1}"#;
    let digest = sha2::Sha256::digest(body.as_bytes());
    assert_eq!(event_hash(&event), Sha256::from_digest(&digest.into()));
}

/// A JSON value of the members of an event: integers within the safe range, strings with
/// accented letters, booleans, and nested objects and arrays.
fn member_value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        any::<bool>().prop_map(Value::from),
        (-9_007_199_254_740_991_i64..=9_007_199_254_740_991).prop_map(Value::from),
        "[a-zàèéìòù ]{0,8}".prop_map(Value::from),
    ];
    leaf.prop_recursive(3, 16, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::from),
            prop::collection::btree_map("[a-z_é]{1,6}", inner, 0..4)
                .prop_map(|members| Value::Object(members.into_iter().collect())),
        ]
    })
}

/// The members of an event, each key once, in a random order.
fn shuffled_members() -> impl Strategy<Value = Vec<(String, Value)>> {
    prop::collection::btree_map("[a-z_é]{1,8}", member_value(), 1..8)
        .prop_filter("the member hash is written by the test", |members| {
            !members.contains_key("hash")
        })
        .prop_flat_map(|members| Just(members.into_iter().collect::<Vec<_>>()).prop_shuffle())
}

proptest! {
    #[test]
    fn ac57_any_order_of_the_members_gives_one_hash(
        members in shuffled_members(),
        hash in "[0-9a-f]{64}",
    ) {
        // The members written as JSON text in the shuffled order, with a `hash` member.
        let mut written: Vec<String> = members
            .iter()
            .map(|(key, value)| {
                let key = serde_json::to_string(key).unwrap();
                let value = serde_json::to_string(value).unwrap();
                format!("{key}:{value}")
            })
            .collect();
        written.push(format!("\"hash\":\"{hash}\""));
        let text = format!("{{{}}}", written.join(","));
        let permuted: Value = serde_json::from_str(&text).unwrap();
        let ordered = Value::Object(members.into_iter().collect());
        let expected = sha2::Sha256::digest(canonical_json(&ordered).as_bytes());
        let expected = Sha256::from_digest(&expected.into());
        prop_assert_eq!(event_hash(permuted.as_object().unwrap()), expected.clone());
        prop_assert_eq!(event_hash(ordered.as_object().unwrap()), expected);
    }
}

#[test]
fn ac26_a_number_to_append_is_read_by_value() {
    for (number, reason) in [
        (json!(1.5), Reason::Type),
        (json!(9_007_199_254_740_992_u64), Reason::Range),
        (json!(-9_007_199_254_740_992_i64), Reason::Range),
    ] {
        let draft = event("lease_renewed", AT, &json!({"duration_ms": number}));
        let report = finish(vec![genesis(), draft], None, limit(LINE_LIMIT_BYTES)).unwrap_err();
        let error = report.first();
        assert_eq!(error.code(), &EVENT_SCHEMA);
        assert_eq!(error.reason(), reason);
        assert_eq!(error.pointer().as_str(), "/payload/duration_ms");
        assert!(
            error.message().contains("event 2 of the 2"),
            "{}",
            error.message()
        );
        assert_eq!(error.found(), None);
    }
    let thousand: Value = serde_json::from_str("1e3").unwrap();
    let draft = event(
        "torn_tail_discarded",
        AT,
        &json!({
            "bytes": thousand, "file": QUARANTINED, "sha256": "a".repeat(64)
        }),
    );
    let text = ledger(vec![genesis(), draft]);
    assert!(text.contains(r#""payload":{"bytes":1000,"#), "{text}");
    assert_eq!(
        verify(&segment(), text.as_bytes()).integrity(),
        Integrity::Valid
    );
    // A stored line that holds `1000.0` is not canonical.
    let stored = text.replacen(r#""bytes":1000,"#, r#""bytes":1000.0,"#, 1);
    let error = first_error(&stored);
    assert_eq!(error.code(), LEDGER_LINE_MALFORMED.code());
    assert_eq!(error.reason(), Reason::Syntax);
    assert_eq!(error.location(), Some(&at_line(2)));
    // A stored number whose value is not an integer is refused with `type`, at its pointer.
    let stored = text.replacen(r#""bytes":1000,"#, r#""bytes":1000.5,"#, 1);
    let error = first_error(&stored);
    assert_eq!(error.code(), LEDGER_LINE_MALFORMED.code());
    assert_eq!(error.reason(), Reason::Type);
    assert_eq!(error.pointer().as_str(), "/payload/bytes");
}

/// A file of the quarantine, as a `torn_tail_discarded` names it.
const QUARANTINED: &str = "wayloop/quarantine/torn-000000000001-aaaa.bin";

/// The line of `event` stored after `previous` at `seq`, hashed as the writer hashes it, with
/// whatever numbers it holds: a line that `finish` would refuse to write.
fn stored_line(mut event: Map<String, Value>, seq: u64, previous: &str) -> String {
    event.insert("seq".to_owned(), seq.into());
    event.insert("prev_hash".to_owned(), previous.into());
    let hash = event_hash(&event);
    event.insert("hash".to_owned(), hash.as_str().into());
    format!("{}\n", canonical_json(&Value::Object(event)))
}

/// The ledger of the genesis event and one stored event holding `numbers` in its payload.
fn ledger_with_numbers(numbers: &[Value]) -> String {
    let genesis = ledger(vec![genesis()]);
    let first: Value = serde_json::from_str(genesis.trim_end()).unwrap();
    let event = event("lease_renewed", AT, &json!({"a": numbers}));
    genesis + &stored_line(event, 1, first["hash"].as_str().unwrap())
}

#[test]
fn a_stored_fraction_is_reported_before_any_number_of_integers_out_of_range() {
    // Review of #442: the integers beyond the safe range before it never hide a fraction; both
    // are refused at step 3, the fractions first (#441, decided by the maintainer on 2026-12-06).
    let mut numbers = vec![json!(9_007_199_254_740_992_u64); 100];
    numbers.push(json!(1.5));
    let verified = verify(&segment(), ledger_with_numbers(&numbers).as_bytes());
    let report = verified.stopped().unwrap().report();
    let found: Vec<(&str, Reason)> = report
        .errors()
        .map(|error| (error.pointer().as_str(), error.reason()))
        .collect();
    assert_eq!(found[0], ("/payload/a/100", Reason::Type));
    assert_eq!(found[1], ("/payload/a/0", Reason::Range));
    assert_eq!(found[99], ("/payload/a/98", Reason::Range));
    assert_eq!(found.len(), 100);
    assert_eq!(report.omitted().get(), 1);
    assert!(
        report
            .errors()
            .all(|error| error.code() == LEDGER_LINE_MALFORMED.code())
    );
    // More fractions than the report keeps: the others are counted.
    let verified = verify(
        &segment(),
        ledger_with_numbers(&vec![json!(1.5); 150]).as_bytes(),
    );
    let report = verified.stopped().unwrap().report();
    assert_eq!(report.errors().count(), 100);
    assert_eq!(report.omitted().get(), 50);
    assert_eq!(verified.integrity(), Integrity::Broken);
}

#[test]
fn ac26_a_stored_integer_beyond_the_safe_range_is_a_malformed_line() {
    // #441, decided by the maintainer on 2026-12-06, review of #442: 2^53 and above in
    // magnitude, refused at step 3 with one code, whatever the canonical form would write.
    let first: Value = serde_json::from_str(ledger(vec![genesis()]).trim_end()).unwrap();
    let previous = first["hash"].as_str().unwrap();
    let draft = event(
        "torn_tail_discarded",
        AT,
        &json!({"bytes": 1000, "file": QUARANTINED, "sha256": "a".repeat(64)}),
    );
    let line = stored_line(draft, 1, previous);
    for beyond in ["9007199254740992", "9007199254740993", "-9007199254740992"] {
        let stored = line.replacen(r#""bytes":1000,"#, &format!(r#""bytes":{beyond},"#), 1);
        let verified = verify(&segment(), (ledger(vec![genesis()]) + &stored).as_bytes());
        let report = verified.stopped().unwrap().report();
        assert_eq!(report.errors().count(), 1, "{beyond}");
        let error = report.first();
        assert_eq!(error.code(), LEDGER_LINE_MALFORMED.code(), "{beyond}");
        assert_eq!(error.reason(), Reason::Range);
        assert_eq!(error.pointer().as_str(), "/payload/bytes");
        assert_eq!(error.location(), Some(&at_line(2)));
        assert_eq!(error.found().unwrap()["seq"], 1);
        assert_eq!(verified.integrity(), Integrity::Broken);
        assert!(verified.chain().refuses_appends());
    }
    // The largest safe integer is read.
    let stored = line.replacen(r#""bytes":1000,"#, r#""bytes":9007199254740991,"#, 1);
    let error = first_error(&(ledger(vec![genesis()]) + &stored));
    assert_eq!(error.code(), LEDGER_HASH_MISMATCH.code());
}

#[test]
fn r8_a_stored_event_is_checked_against_the_schema_of_its_kind_and_its_type() {
    let first: Value = serde_json::from_str(ledger(vec![genesis()]).trim_end()).unwrap();
    let previous = first["hash"].as_str().unwrap();
    // A member that the schema does not know: a damaged event, which breaks the chain (#441,
    // decided by the maintainer on 2026-12-06, review of #442).
    let unknown = event("lease_renewed", AT, &json!({"note": "x"}));
    let text = ledger(vec![genesis()]) + &stored_line(unknown, 1, previous);
    let verified = verify(&segment(), text.as_bytes());
    let error = verified.stopped().unwrap().report().first().clone();
    assert_eq!(error.code(), &EVENT_SCHEMA);
    assert_eq!(error.reason(), Reason::UnknownField);
    assert_eq!(error.location(), Some(&at_line(2)));
    assert_eq!(error.found(), None);
    assert_eq!(verified.integrity(), Integrity::Broken);
    assert!(verified.chain().refuses_appends());
    // A rule of the type that the schema cannot state.
    let mut ended = event(
        "session_ended",
        AT,
        &json!({
            "outcome": "completed", "handover": "HANDOVER-12-1"
        }),
    );
    ended.insert(
        "session".to_owned(),
        "session-5b0c7a1e-2027-01-15-01".into(),
    );
    let text = ledger(vec![genesis()]) + &stored_line(ended, 1, previous);
    let verified = verify(&segment(), text.as_bytes());
    let error = verified.stopped().unwrap().report().first().clone();
    assert_eq!(error.code(), &EVENT_SCHEMA);
    assert_eq!(error.reason(), Reason::Conflict);
    assert_eq!(verified.integrity(), Integrity::Broken);
}

#[test]
fn ac17_a_missing_or_ill_typed_kind_or_version_is_a_damaged_event() {
    // #441, decided by the maintainer on 2026-12-06, review of #442: `event_schema`, never
    // `event_kind_unknown` or `event_version_unknown`, and the chain is broken.
    let first: Value = serde_json::from_str(ledger(vec![genesis()]).trim_end()).unwrap();
    let previous = first["hash"].as_str().unwrap();
    for (member, value, reason) in [
        ("kind", None, Reason::Missing),
        ("kind", Some(json!(7)), Reason::Type),
        ("schema_version", None, Reason::Missing),
        ("schema_version", Some(json!("1")), Reason::Type),
        ("schema_version", Some(json!(0)), Reason::Range),
    ] {
        let mut damaged = renewal(AT);
        set_or_remove(&mut damaged, member, value);
        let text = ledger(vec![genesis()]) + &stored_line(damaged, 1, previous);
        let (verified, error) = the_one_schema_error(&text, member, reason);
        assert_eq!(error.pointer().as_str(), format!("/{member}"));
        assert_eq!(error.location(), Some(&at_line(2)));
        assert_eq!(error.found(), None);
        assert_eq!(
            verified.integrity(),
            Integrity::Broken,
            "{member} {reason:?}"
        );
    }
    // A first line without a kind: the missing genesis event says it once, at `/kind` (review
    // of #442).
    let mut first = genesis();
    first.remove("kind");
    let verified = verify(&segment(), ledger(vec![first]).as_bytes());
    let codes = verified.codes();
    assert_eq!(codes, [LEDGER_GENESIS.code().id()]);
    assert_eq!(verified.integrity(), Integrity::Broken);
}

#[test]
fn a_line_that_is_not_utf8_or_holds_a_lone_surrogate_is_malformed() {
    let genesis = ledger(vec![genesis()]);
    for line in [&b"{\"s\":\"\xff\"}\n"[..], b"{\"s\":\"\\ud800\"}\n"] {
        let mut text = genesis.as_bytes().to_vec();
        text.extend_from_slice(line);
        let verified = verify(&segment(), &text);
        let error = verified.stopped().unwrap().report().first().clone();
        assert_eq!(error.code(), LEDGER_LINE_MALFORMED.code());
        assert_eq!(error.reason(), Reason::Syntax);
        assert_eq!(error.location(), Some(&at_line(2)));
    }
}

#[test]
fn the_genesis_event_is_finished_within_the_bound_of_the_reader() {
    // The genesis event is measured against the least line limit of any ledger, as the reader
    // measures it before it reads the limit (SPEC-0003, Hashing rule, step 2; #441, decided by
    // the maintainer on 2026-12-06, review of #442).
    let big = genesis_with(|payload| {
        payload.insert("ledger_id".to_owned(), "x".repeat(5_000).into());
    });
    let error = finish(vec![big], None, limit(LINE_LIMIT_BYTES))
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.code(), &EVENT_TOO_LARGE);
    assert_eq!(error.reason(), Reason::Length);
}

#[test]
fn every_number_beyond_the_rule_is_reported_in_one_pass() {
    let value: Value = serde_json::from_str(r#"{"a": [1, 2.5, {"b~/": 1e300}], "c": 3}"#).unwrap();
    let errors = integer_errors(&value);
    let found: Vec<(&str, Reason)> = errors
        .kept()
        .iter()
        .map(|error| (error.pointer().as_str(), error.reason()))
        .collect();
    assert_eq!(
        found,
        [("/a/1", Reason::Type), ("/a/2/b~0~1", Reason::Range)]
    );
}

#[test]
fn an_event_whose_line_exceeds_the_limit_is_refused_before_it_is_hashed() {
    let small = limit(LINE_LIMIT_MIN_BYTES);
    let note = "x".repeat(usize::try_from(LINE_LIMIT_MIN_BYTES).unwrap());
    let draft = event("lease_renewed", AT, &json!({"note": note}));
    let error = finish(vec![draft], None, small)
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.code(), &EVENT_TOO_LARGE);
    assert_eq!(error.reason(), Reason::Length);
    assert_eq!(error.pointer().as_str(), "");
    // The measure is exact: a line of the limit is accepted, one byte more is refused.
    let base = finish(
        vec![event("lease_renewed", AT, &json!({"note": ""}))],
        None,
        small,
    )
    .unwrap();
    let room = usize::try_from(LINE_LIMIT_MIN_BYTES).unwrap() - base[0].line().len();
    let fits = event("lease_renewed", AT, &json!({"note": "x".repeat(room)}));
    let finished = finish(vec![fits], None, small).unwrap();
    assert_eq!(
        finished[0].line().len(),
        usize::try_from(LINE_LIMIT_MIN_BYTES).unwrap()
    );
    let over = event("lease_renewed", AT, &json!({"note": "x".repeat(room + 1)}));
    assert!(finish(vec![over], None, small).is_err());
}

#[test]
fn ac58_a_line_above_the_line_limit_is_refused_without_being_parsed() {
    let small = genesis_with(|payload| {
        payload.insert("line_limit_bytes".to_owned(), LINE_LIMIT_MIN_BYTES.into());
    });
    let text = ledger(vec![small]);
    // One byte above the limit with its line feed, and not JSON: `length`, never `syntax`.
    let over = "{".repeat(usize::try_from(LINE_LIMIT_MIN_BYTES).unwrap());
    let error = first_error(&format!("{text}{over}\n"));
    assert_eq!(error.code(), LEDGER_LINE_MALFORMED.code());
    assert_eq!(error.reason(), Reason::Length);
    assert_eq!(error.location(), Some(&at_line(2)));
    let found = error.found().unwrap();
    assert_eq!(found.get("value"), None);
    assert_eq!(found.get("seq"), None);
    assert!(found["revision"].is_string());
    // Without any line feed in the last segment: the line is too long, not a torn tail.
    let error = first_error(&format!("{text}{over}"));
    assert_eq!(error.reason(), Reason::Length);
    // The first line is bounded before the genesis event gives the limit.
    let error = first_error(&format!("{over}\n"));
    assert_eq!(error.reason(), Reason::Length);
    assert_eq!(error.location(), Some(&at_line(1)));
}

/// A second genesis event that declares a foreign format is damage, never an unsupported
/// ledger: only the first line is read for its format (AC12, review of #442).
#[test]
fn ac12_a_second_genesis_event_of_a_foreign_format_is_damage() {
    let foreign = genesis_with(|payload| {
        payload.insert("hash_algorithm".to_owned(), json!("sha512"));
    });
    let verified = verify(&segment(), ledger(vec![genesis(), foreign]).as_bytes());
    let error = verified.stopped().unwrap().report().first().clone();
    assert_eq!(error.code(), LEDGER_GENESIS.code());
    assert_eq!(error.reason(), Reason::Conflict);
    assert_eq!(error.location(), Some(&at_line(2)));
    assert!(!verified.codes().contains(&LEDGER_FORMAT_UNKNOWN.id()));
    assert_eq!(verified.integrity(), Integrity::Broken);
}

#[test]
fn ac12_a_ledger_starts_with_one_genesis_event_of_a_known_format() {
    // The first event is another kind.
    let error = first_error(&ledger(vec![renewal(AT)]));
    assert_eq!(error.code(), LEDGER_GENESIS.code());
    assert_eq!(error.reason(), Reason::Missing);
    assert_eq!(error.pointer().as_str(), "/kind");
    assert_eq!(error.expected(), Some(&[json!("ledger_created")][..]));
    // A second genesis event.
    let error = first_error(&ledger(vec![genesis(), genesis()]));
    assert_eq!(error.code(), LEDGER_GENESIS.code());
    assert_eq!(error.reason(), Reason::Conflict);
    assert_eq!(error.location(), Some(&at_line(2)));
    // A second genesis event at the right `seq` and with a wrong `prev_hash`: both errors, in
    // the order of the hashing rule (review of #442).
    let text = ledger(vec![genesis()]) + &stored_line(genesis(), 1, &"0".repeat(64));
    let verified = verify(&segment(), text.as_bytes());
    let codes = verified.codes();
    assert_eq!(
        codes,
        [LEDGER_GENESIS.code().id(), LEDGER_CHAIN_BROKEN.code().id()]
    );
    assert!(verified.chain().refuses_appends());
    // A hash algorithm, a format version and a canonical form the engine does not know.
    for (member, value, expected) in [
        ("hash_algorithm", json!("sha512"), json!(["sha256"])),
        ("format_version", json!(2), json!([1])),
        ("canonicalization", json!("jcs2"), json!(["rfc8785"])),
    ] {
        let text = ledger(vec![genesis_with(|payload| {
            payload.insert(member.to_owned(), value);
        })]);
        let verified = verify(&segment(), text.as_bytes());
        // One condition, one error: the schema of the kind does not report it again (review of
        // #442).
        let report = verified.stopped().unwrap().report();
        assert_eq!(report.errors().count(), 1, "{member}");
        let error = report.first().clone();
        assert_eq!(error.code(), &LEDGER_FORMAT_UNKNOWN, "{member}");
        assert_eq!(error.reason(), Reason::Enum);
        assert_eq!(error.pointer().as_str(), format!("/payload/{member}"));
        assert_eq!(error.expected(), expected.as_array().map(Vec::as_slice));
        assert_eq!(error.found(), None);
        assert_eq!(verified.integrity(), Integrity::Unsupported);
        assert!(verified.chain().refuses_appends());
    }
    // A well-formed format value the engine does not know makes the ledger unsupported and is
    // never reported with damage: a format version it does not know is read first and no other
    // genesis value is checked, and with the current format version an unknown hash algorithm
    // or canonical form is reported whatever the other values are (#441, decided by the
    // maintainer on 2026-12-06).
    for (unknown, changes) in [
        (
            "format_version",
            [
                ("format_version", json!(2)),
                ("line_limit_bytes", json!(100)),
            ],
        ),
        (
            "format_version",
            [("format_version", json!(2)), ("hash_algorithm", json!(256))],
        ),
        (
            "hash_algorithm",
            [
                ("hash_algorithm", json!("sha512")),
                ("line_limit_bytes", json!(100)),
            ],
        ),
    ] {
        let text = ledger(vec![genesis_with(|payload| {
            for (member, value) in changes {
                payload.insert(member.to_owned(), value);
            }
        })]);
        let verified = verify(&segment(), text.as_bytes());
        let report = verified.stopped().unwrap().report();
        assert_eq!(verified.codes(), [LEDGER_FORMAT_UNKNOWN.id()], "{unknown}");
        assert_eq!(
            report.first().pointer().as_str(),
            format!("/payload/{unknown}")
        );
        assert_eq!(verified.integrity(), Integrity::Unsupported, "{unknown}");
        assert!(verified.chain().refuses_appends());
    }
    // A value that is not a format at all, such as a line limit below the least limit or a
    // format version of the wrong type, breaks the schema of the genesis event: a damaged
    // event, never an unsupported one (#441, decided by the maintainer on 2026-12-06, review of
    // #442).
    for (member, value, reason) in [
        ("line_limit_bytes", Some(json!(100)), Reason::Range),
        ("format_version", Some(json!("1")), Reason::Type),
        ("format_version", Some(json!(0)), Reason::Range),
        ("hash_algorithm", Some(json!(256)), Reason::Type),
        ("canonicalization", None, Reason::Missing),
    ] {
        let text = ledger(vec![genesis_with(|payload| {
            set_or_remove(payload, member, value);
        })]);
        let (verified, _) = the_one_schema_error(&text, member, reason);
        assert_eq!(verified.integrity(), Integrity::Broken, "{member}");
    }
}

/// The line of a genesis event written by an engine of another format: `payload` changed by
/// `change`, `prev_hash` and `hash` as given and never computed by [`event_hash`], and the text
/// of its canonical JSON changed by `write`.
fn foreign_genesis(
    change: impl FnOnce(&mut Map<String, Value>),
    hashes: (&str, &str),
    write: impl FnOnce(String) -> String,
) -> String {
    let mut event = genesis_with(change);
    event.insert("seq".to_owned(), 0.into());
    event.insert("prev_hash".to_owned(), hashes.0.into());
    event.insert("hash".to_owned(), hashes.1.into());
    format!("{}\n", write(canonical_json(&Value::Object(event))))
}

#[test]
fn ac12_a_genesis_event_of_a_foreign_format_is_reported_once_and_never_as_damage() {
    // A genuine foreign genesis: its format is read right after the line is parsed, before the
    // canonical form, the chain and the schema of its kind, which belong to the format of this
    // engine (#441, decided by the maintainer on 2026-12-07, review of #442).
    let sha512 = foreign_genesis(
        |payload| {
            payload.insert("hash_algorithm".to_owned(), "sha512".into());
        },
        (&"0".repeat(128), &"ab".repeat(64)),
        |text| text,
    );
    // A foreign canonical form, which this engine does not write: a space after every comma.
    let canonicalization = foreign_genesis(
        |payload| {
            payload.insert("canonicalization".to_owned(), "jcs2".into());
        },
        (&"0".repeat(64), &"cd".repeat(32)),
        |text| text.replace(",\"", ", \""),
    );
    // A foreign format version whose payload holds an integer beyond the safe range of this
    // engine, which a newer format may allow.
    let format_version = foreign_genesis(
        |payload| {
            payload.insert("format_version".to_owned(), 2.into());
            payload.insert("ledger_size".to_owned(), json!(9_007_199_254_740_993_u64));
        },
        (&"0".repeat(64), &"ef".repeat(32)),
        |text| text,
    );
    for (member, text) in [
        ("hash_algorithm", sha512),
        ("canonicalization", canonicalization),
        ("format_version", format_version),
    ] {
        let verified = verify(&segment(), text.as_bytes());
        assert_eq!(verified.codes(), [LEDGER_FORMAT_UNKNOWN.id()], "{member}");
        let error = verified.stopped().unwrap().report().first().clone();
        assert_eq!(error.reason(), Reason::Enum, "{member}");
        assert_eq!(error.pointer().as_str(), format!("/payload/{member}"));
        assert_eq!(error.location(), Some(&at_line(1)), "{member}");
        assert_eq!(verified.integrity(), Integrity::Unsupported, "{member}");
        assert!(verified.chain().refuses_appends(), "{member}");
        assert!(verified.chain().last().is_none(), "{member}");
    }
}

#[test]
fn ac17_a_kind_or_a_version_the_engine_does_not_know_stops_loading() {
    let raised = event(
        "min_engine_version_raised",
        AT,
        &json!({"min_engine_version": "0.3.0", "kind": "future_kind", "schema_version": 1}),
    );
    let future = event("future_kind", AT, &json!({}));
    let verified = verify(
        &segment(),
        ledger(vec![genesis(), raised, future]).as_bytes(),
    );
    let error = verified.stopped().unwrap().report().first().clone();
    assert_eq!(error.code(), EVENT_KIND_UNKNOWN.code());
    assert_eq!(error.reason(), Reason::Enum);
    assert_eq!(error.pointer().as_str(), "/kind");
    assert!(error.expected().unwrap().contains(&json!("ledger_created")));
    assert_eq!(error.found(), Some(&json!({"min_engine_version": "0.3.0"})));
    assert_eq!(error.location(), Some(&at_line(3)));
    assert_eq!(verified.integrity(), Integrity::Unsupported);
    assert!(verified.chain().refuses_appends());
    assert_eq!(
        verified
            .chain()
            .min_engine_version()
            .map(EngineVersion::as_str),
        Some("0.3.0")
    );
    assert_eq!(verified.chain().last().unwrap().seq, Seq::new(1));

    let mut later = renewal(AT);
    later.insert("schema_version".to_owned(), 99.into());
    let error = first_error(&ledger(vec![genesis(), later]));
    assert_eq!(error.code(), EVENT_VERSION_UNKNOWN.code());
    assert_eq!(error.reason(), Reason::Enum);
    assert_eq!(error.pointer().as_str(), "/schema_version");
    assert_eq!(error.expected(), Some(&[json!(1)][..]));
    assert_eq!(error.found(), Some(&json!({"min_engine_version": "0.1.0"})));
    // A genesis event of an unknown version reports the minimum of its own payload (R22).
    let mut genesis = genesis_with(|payload| {
        payload.insert("min_engine_version".to_owned(), "0.2.0".into());
    });
    genesis.insert("schema_version".to_owned(), 99.into());
    let verified = verify(&segment(), ledger(vec![genesis]).as_bytes());
    let error = verified.stopped().unwrap().report().first().clone();
    assert_eq!(error.code(), EVENT_VERSION_UNKNOWN.code());
    assert_eq!(error.found(), Some(&json!({"min_engine_version": "0.2.0"})));
    assert_eq!(verified.integrity(), Integrity::Unsupported);
    assert!(verified.chain().refuses_appends());
    // Its own minimum is reported only when it is a Semantic Version (review of #442).
    let mut genesis = genesis_with(|payload| {
        payload.insert("min_engine_version".to_owned(), "not a version".into());
    });
    genesis.insert("schema_version".to_owned(), 99.into());
    let error = first_error(&ledger(vec![genesis]));
    assert_eq!(error.code(), EVENT_VERSION_UNKNOWN.code());
    assert_eq!(error.found(), None);
}

#[test]
fn ac65_a_line_without_a_line_feed_is_a_torn_tail_only_at_the_end_of_the_last_segment() {
    let text = ledger(vec![genesis(), renewal(AT)]);
    let cut = text.len() - 20;
    let verified = verify(&segment(), &text.as_bytes()[..cut]);
    assert_eq!(verified.integrity(), Integrity::Valid);
    let torn = verified.torn_tail().unwrap();
    assert_eq!(torn.line, Line::new(NonZeroU64::new(2).unwrap()));
    assert_eq!(torn.seq, Seq::new(1));
    assert_eq!(torn.offset, text.find('\n').unwrap() + 1);
    // The same bytes in a segment that is not the last: the line is malformed.
    let mut chain = Chain::new(schemas());
    let stopped = chain
        .segment(&segment(), &text.as_bytes()[..cut], false)
        .unwrap_err();
    let error = stopped.report().first();
    assert_eq!(error.code(), LEDGER_LINE_MALFORMED.code());
    assert_eq!(error.reason(), Reason::Syntax);
    assert_eq!(stopped.integrity(), Some(Integrity::Broken));
    assert!(chain.refuses_appends());
    // A malformed line that is not the last line of the segment.
    let lines: Vec<&str> = text.lines().collect();
    let broken = format!("{}\nnot json\n{}\n", lines[0], lines[1]);
    let error = first_error(&broken);
    assert_eq!(error.code(), LEDGER_LINE_MALFORMED.code());
    assert_eq!(error.reason(), Reason::Syntax);
    assert_eq!(error.location(), Some(&at_line(2)));
}

#[test]
fn the_chain_continues_from_one_segment_to_the_next() {
    let text = ledger(vec![genesis(), renewal(AT), renewal(AT)]);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let first: String = lines[..2].concat();
    let next = CommonDirPath::new("wayloop/ledger/000000000002.jsonl");
    let mut chain = Chain::new(schemas());
    assert_eq!(chain.segment(&segment(), first.as_bytes(), false), Ok(None));
    assert_eq!(chain.segment(&next, lines[2].as_bytes(), true), Ok(None));
    assert_eq!(chain.last().unwrap().seq, Seq::new(2));
    // A segment that starts again from 0 is refused at its first line.
    let mut chain = Chain::new(schemas());
    chain.segment(&segment(), first.as_bytes(), false).unwrap();
    let stopped = chain.segment(&next, first.as_bytes(), true).unwrap_err();
    let codes: Vec<&str> = stopped
        .report()
        .errors()
        .map(|error| error.code().id())
        .collect();
    assert_eq!(
        codes,
        [
            LEDGER_SEQUENCE_GAP.code().id(),
            LEDGER_GENESIS.code().id(),
            LEDGER_CHAIN_BROKEN.code().id()
        ]
    );
    assert_eq!(
        stopped.report().first().location(),
        Some(&Source::Ledger {
            ledger: next,
            line: Line::new(NonZeroU64::MIN)
        })
    );
    assert_eq!(stopped.report().first().expected(), Some(&[json!(2)][..]));
    // A chain that stopped is not used again: a failure of the engine, which is neither broken
    // nor unsupported (#441, decided by the maintainer on 2026-12-06, review of #442).
    let failed = chain.segment(&segment(), b"", true).unwrap_err();
    assert_eq!(failed.integrity(), None);
    assert_eq!(failed.report().first().reason(), Reason::Internal);
    assert!(chain.refuses_appends());
}

#[test]
fn ac2_an_edited_line_whose_hash_was_not_written_again_is_a_hash_mismatch() {
    // The last line, so that no later `prev_hash` reveals the edit: only the hash does.
    let text = ledger(vec![genesis(), renewal(AT)]);
    let edited = text.replacen(r#""issue":12"#, r#""issue":13"#, 1);
    let error = first_error(&edited);
    assert_eq!(error.code(), LEDGER_HASH_MISMATCH.code());
    assert_eq!(error.reason(), Reason::Conflict);
    assert_eq!(error.pointer().as_str(), "/hash");
    assert_eq!(error.location(), Some(&at_line(2)));
    let event: Value = serde_json::from_str(edited.lines().nth(1).unwrap()).unwrap();
    let computed = event_hash(event.as_object().unwrap());
    assert_eq!(error.expected(), Some(&[json!(computed.as_str())][..]));
    assert_eq!(error.found().unwrap()["value"], event["hash"]);
}

#[test]
fn ac17_a_first_line_of_an_unknown_kind_has_no_minimum_to_report() {
    let verified = verify(
        &segment(),
        ledger(vec![event("future_kind", AT, &json!({}))]).as_bytes(),
    );
    let report = verified.stopped().unwrap().report();
    let unknown = report
        .errors()
        .find(|error| error.code() == EVENT_KIND_UNKNOWN.code())
        .unwrap();
    assert_eq!(unknown.found(), None);
    assert_eq!(verified.integrity(), Integrity::Broken);
}

#[test]
fn ac17_a_line_with_a_broken_code_and_an_unknown_kind_is_broken() {
    // The damage is recovered first, so a line that holds both is broken (section Integrity;
    // #441, review of #442).
    let future = event("future_kind", AT, &json!({}));
    let text = ledger(vec![genesis()]) + &stored_line(future, 1, &"0".repeat(64));
    let verified = verify(&segment(), text.as_bytes());
    assert_eq!(
        verified.codes(),
        [
            LEDGER_CHAIN_BROKEN.code().id(),
            EVENT_KIND_UNKNOWN.code().id()
        ]
    );
    assert_eq!(verified.integrity(), Integrity::Broken);
    assert!(verified.chain().refuses_appends());
}

#[test]
fn every_refusal_of_the_loader_is_located_in_the_ledger_and_exits_with_code_3() {
    // SPEC-0004 R23, R40 class 7 (#500, decided by the maintainer on 2026-12-22): every error of
    // every code of `BROKEN_CHAIN` and `UNSUPPORTED`, and `event_schema`, reported by the loader
    // of a real ledger has a source of kind ledger and exits with code 3, also once its envelope
    // is written and read back; the same errors without that source exit with code 1.
    let first: Value = serde_json::from_str(ledger(vec![genesis()]).trim_end()).unwrap();
    let previous = first["hash"].as_str().unwrap();
    let after_genesis = |event: Map<String, Value>, seq: u64, prev: &str| {
        ledger(vec![genesis()]) + &stored_line(event, seq, prev)
    };
    let mut later = renewal(AT);
    later.insert("schema_version".to_owned(), 99.into());
    let raised = event(
        "min_engine_version_raised",
        AT,
        &json!({"min_engine_version": "0.3.0", "kind": "future_kind", "schema_version": 1}),
    );
    let ledgers = [
        "{not json}\n".to_owned(),
        ledger(vec![genesis(), renewal(AT)]).replacen(r#""issue":12"#, r#""issue":13"#, 1),
        after_genesis(renewal(AT), 2, previous),
        after_genesis(renewal(AT), 1, &"0".repeat(64)),
        ledger(vec![renewal(AT)]),
        after_genesis(renewal("2027-01-15T08:00:00Z"), 1, previous),
        ledger(vec![genesis_with(|payload| {
            payload.insert("format_version".to_owned(), json!(2));
        })]),
        ledger(vec![
            genesis(),
            raised,
            event("future_kind", AT, &json!({})),
        ]),
        ledger(vec![genesis(), later]),
        after_genesis(
            event("lease_renewed", AT, &json!({"note": "x"})),
            1,
            previous,
        ),
    ];
    let accepted = wayloop_core::usage_error("init", "A stand-in for the envelope of a run.");
    let mut seen = Vec::new();
    for text in &ledgers {
        let verified = verify(&segment(), text.as_bytes());
        let report = verified.stopped().unwrap().report().clone();
        assert!(verified.stopped().unwrap().integrity().is_some(), "{text}");
        for error in report.errors() {
            let located = matches!(error.location(), Some(Source::Ledger { .. }));
            assert!(located, "{error:?}");
        }
        let loaded = wayloop_core::not_applied(&accepted, report.clone());
        assert_eq!(loaded.exit_code().code(), 3, "{text}");
        assert_eq!(loaded.outcome().report(), Some(&report));
        let written = serde_json::to_value(&loaded).unwrap();
        let read: Envelope<Value> = serde_json::from_value(written).unwrap();
        assert_eq!(read.exit_code().code(), 3, "{text}");
        let unlocated = report.errors().map(|error| {
            let mut error = serde_json::to_value(error).unwrap();
            error.as_object_mut().unwrap().remove("source");
            serde_json::from_value::<Error>(error).unwrap()
        });
        let input = ErrorReport::from_errors(unlocated).unwrap();
        let input = wayloop_core::not_applied(&accepted, input);
        assert_eq!(input.exit_code().code(), 1, "{text}");
        seen.extend(report.errors().map(|error| error.code().id().to_owned()));
    }
    let schema = EVENT_SCHEMA;
    let listed = BROKEN_CHAIN
        .iter()
        .map(|code| code.code())
        .chain(UNSUPPORTED)
        .chain([&schema]);
    for code in listed {
        assert!(
            seen.iter().any(|id| id == code.id()),
            "{code} is not covered"
        );
    }
}
