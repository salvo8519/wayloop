//! The tests of the ledger as the writer reads it: verification resumed where it stopped, the
//! fold of each verified event, and the repair of a torn tail (SPEC-0003 R18, R20).

use core::num::NonZeroU64;
use std::sync::OnceLock;

use serde_json::{Map, Value, json};
use wayloop_schemas::event::Seq;
use wayloop_schemas::event::values::ByteLimit;
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::{CommonDirPath, Line};

use super::{Loaded, repair};
use crate::ledger::encode::{Last, finish};
use crate::ledger::verify::EventSchemas;
use crate::ledger::{FORMAT_VERSION, LEDGER_TORN_TAIL, LINE_LIMIT_BYTES, layout};
use crate::sha256::sha256;

const AT: &str = "2027-01-15T09:00:00Z";

fn schemas() -> &'static EventSchemas {
    static SCHEMAS: OnceLock<EventSchemas> = OnceLock::new();
    SCHEMAS.get_or_init(|| EventSchemas::load().unwrap())
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(members) => members,
        other => panic!("not an object: {other}"),
    }
}

fn genesis() -> Map<String, Value> {
    object(json!({
        "kind": "ledger_created", "schema_version": 1, "recorded_at": AT,
        "actor": {"kind": "engine", "id": "wayloop"},
        "payload": {
            "ledger_id": "5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54",
            "format_version": FORMAT_VERSION, "hash_algorithm": "sha256",
            "canonicalization": "rfc8785", "line_limit_bytes": LINE_LIMIT_BYTES,
            "min_engine_version": "0.1.0"
        }
    }))
}

fn ended(n: u8) -> Map<String, Value> {
    object(json!({
        "kind": "session_ended", "schema_version": 1, "recorded_at": AT,
        "actor": {"kind": "agent", "id": "agent-lane-1"},
        "session": "session-5b0c7a1e-2027-01-15-01",
        "input_hash": format!("{n:064x}"), "payload": {"outcome": "completed"}
    }))
}

fn limit() -> ByteLimit {
    ByteLimit::new(NonZeroU64::new(LINE_LIMIT_BYTES).unwrap())
}

/// The lines of `drafts` finished after `last`.
fn lines(drafts: Vec<Map<String, Value>>, last: Option<&Last>) -> Vec<String> {
    finish(drafts, last, limit())
        .unwrap()
        .iter()
        .map(|f| f.line().to_owned())
        .collect()
}

fn segment() -> CommonDirPath {
    layout::common_dir_path(&layout::segment(Seq::new(0)))
}

fn line(n: u64) -> Line {
    Line::new(NonZeroU64::new(n).unwrap())
}

#[test]
fn verification_resumes_after_the_lines_already_read_and_folds_each_event() {
    let text = lines(vec![genesis(), ended(1), ended(2), ended(3)], None).concat();
    let mut whole = Loaded::new(schemas());
    assert_eq!(
        whole.segment(&segment(), text.as_bytes(), true, line(1)),
        Ok(None)
    );
    let cut = text.match_indices('\n').nth(1).unwrap().0 + 1;
    let mut parts = Loaded::new(schemas());
    let (head, tail) = text.as_bytes().split_at(cut);
    assert_eq!(parts.segment(&segment(), head, true, line(1)), Ok(None));
    assert_eq!(parts.next_seq(), Some(Seq::new(2)));
    assert_eq!(parts.segment(&segment(), tail, true, line(3)), Ok(None));
    assert_eq!(parts.state(), whole.state());
    assert_eq!(parts.chain().last(), whole.chain().last());
    assert_eq!(parts.state().commands.len(), 3);
    assert_eq!(parts.chain().line_limit(), Some(LINE_LIMIT_BYTES));
    assert_eq!(parts.chain().recorded_at().map(Timestamp::as_str), Some(AT));
}

#[test]
fn an_error_names_the_line_of_the_segment_where_reading_resumed() {
    let mut text = lines(vec![genesis(), ended(1)], None).concat();
    text.push_str("{}\n");
    let cut = text.find('\n').unwrap() + 1;
    let mut loaded = Loaded::new(schemas());
    let (head, tail) = text.as_bytes().split_at(cut);
    assert_eq!(loaded.segment(&segment(), head, true, line(1)), Ok(None));
    let stopped = loaded.segment(&segment(), tail, true, line(2)).unwrap_err();
    let source = serde_json::to_value(stopped.report().errors().next().unwrap()).unwrap();
    assert_eq!(source["source"]["line"], 3, "{source}");
    // A ledger that stopped gives the same stop for every later part.
    let again = loaded.segment(&segment(), b"", true, line(4)).unwrap_err();
    assert_eq!(again, stopped);
}

#[test]
fn ac15_the_repair_of_a_torn_tail_quarantines_its_bytes_and_records_them() {
    let mut text = lines(vec![genesis(), ended(1)], None).concat();
    let torn_bytes = b"{\"kind\":\"session_ended\"";
    let at = text.len();
    text.push_str(core::str::from_utf8(torn_bytes).unwrap());
    let mut loaded = Loaded::new(schemas());
    let torn = loaded
        .segment(&segment(), text.as_bytes(), true, line(1))
        .unwrap()
        .unwrap();
    assert_eq!((torn.offset, torn.seq), (at, Seq::new(2)));
    let fixed = repair(&torn, torn_bytes, &Timestamp::parse(AT).unwrap()).unwrap();
    let sha = wayloop_schemas::hash::Sha256::from_digest(&sha256(torn_bytes));
    assert_eq!(fixed.file, layout::torn(Seq::new(2), &sha));
    assert_eq!(fixed.warning.code(), &LEDGER_TORN_TAIL);
    let payload = &fixed.draft["payload"];
    assert_eq!(payload["bytes"], torn_bytes.len());
    assert_eq!(payload["sha256"], sha.as_str());
    assert_eq!(
        payload["file"],
        format!("wayloop/quarantine/torn-000000000002-{}.bin", sha.as_str())
    );
    // The event of the repair follows the last whole line and verifies.
    let mut repaired = text.get(..at).unwrap().to_owned();
    repaired.push_str(&lines(vec![fixed.draft], loaded.chain().last()).concat());
    let mut again = Loaded::new(schemas());
    assert_eq!(
        again.segment(&segment(), repaired.as_bytes(), true, line(1)),
        Ok(None)
    );
    assert_eq!(again.next_seq(), Some(Seq::new(3)));
}
