//! The cases of the rendering of the projection (SPEC-0003 section Storage; task T10b-1). Each
//! expected text is written by hand from the rule of section Storage, never produced by the code
//! under test.

use serde_json::{Map, Value, json};

use super::{mismatch, not_current, render, text};
use crate::state::model::State;
use wayloop_schemas::Reason;

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(members) => members,
        other => panic!("not an object: {other}"),
    }
}

#[test]
fn every_scalar_is_quoted_null_is_null_and_empty_collections_are_flow() {
    let document = object(json!({
        "revision": "ab", "seq": 24,
        "state": {"b": [], "a": {}, "c": null, "d": true, "e": false, "n": -3}
    }));
    let expected = "\
\"revision\": \"ab\"
\"seq\": \"24\"
\"state\":
  \"a\": {}
  \"b\": []
  \"c\": null
  \"d\": \"true\"
  \"e\": \"false\"
  \"n\": \"-3\"
";
    assert_eq!(render(&document), expected);
}

#[test]
fn nested_collections_are_indented_by_two_spaces_and_start_on_the_dash() {
    let document = object(json!({
        "f": {"g": [{"j": [], "h": "i"}, ["k", "l"], [], {}, null, [{"m": "n"}]]},
        "e": [1, "x"]
    }));
    let expected = "\
\"e\":
  - \"1\"
  - \"x\"
\"f\":
  \"g\":
    - \"h\": \"i\"
      \"j\": []
    - - \"k\"
      - \"l\"
    - []
    - {}
    - null
    - - \"m\": \"n\"
";
    assert_eq!(render(&document), expected);
}

#[test]
fn the_three_members_of_the_projection_come_in_their_fixed_order() {
    // SPEC-0003 R25 fixes `revision`, `seq`, `state`; it is also the canonical order of the
    // three keys, so the one rule of the order gives it.
    let document = object(json!({"state": {}, "seq": 0, "revision": "r"}));
    assert_eq!(
        render(&document),
        "\"revision\": \"r\"\n\"seq\": \"0\"\n\"state\": {}\n"
    );
}

#[test]
fn keys_are_in_the_canonical_order_of_utf_16_code_units() {
    // U+1F600, above U+FFFF, is written in UTF-16 from 0xD83D, so it sorts before U+FF61 in the
    // canonical order of RFC 8785, while code point order puts it after (question 7 of T10).
    let document = object(json!({"\u{FF61}": "2", "\u{1F600}": "1", "Z": "3", "a": "4"}));
    assert_eq!(
        render(&document),
        "\"Z\": \"3\"\n\"a\": \"4\"\n\"\u{1F600}\": \"1\"\n\"\u{FF61}\": \"2\"\n"
    );
}

#[test]
fn strings_use_the_escapes_of_canonical_json_and_escape_what_yaml_cannot_hold() {
    let text = "q\"b\\n\nt\tc\u{1}d\u{7f}\u{80}\u{85}\u{9f}\u{a0}\u{2028}\u{2029}\u{feff}\u{fffe}\u{ffff}\u{e9}";
    let document = object(json!({ "s": text, "k\n": "v" }));
    let expected = "\
\"k\\n\": \"v\"
\"s\": \"q\\\"b\\\\n\\nt\\tc\\u0001d\\u007f\\u0080\\u0085\\u009f\u{a0}\\u2028\\u2029\\ufeff\\ufffe\\uffff\u{e9}\"
";
    assert_eq!(render(&document), expected);
}

#[test]
fn numbers_are_written_as_canonical_json_writes_them_in_quotes() {
    let document = object(json!({"a": 1.5, "b": 1e21, "c": 0}));
    assert_eq!(
        render(&document),
        "\"a\": \"1.5\"\n\"b\": \"1e+21\"\n\"c\": \"0\"\n"
    );
}

#[test]
fn an_empty_document_is_an_empty_mapping() {
    assert_eq!(render(&Map::new()), "{}\n");
}

#[test]
fn a_document_of_any_depth_is_written_without_exhausting_the_stack() {
    // `render` is public: a document 100,000 sequences deep is written with an explicit stack,
    // each sequence starting on the dash of the one that holds it.
    const DEPTH: usize = 100_000;
    let mut value = json!(1);
    for _ in 0..DEPTH {
        value = Value::Array(vec![value]);
    }
    let mut document = Map::new();
    document.insert("a".to_owned(), value);
    let expected = format!("\"a\":\n  {}\"1\"\n", "- ".repeat(DEPTH));
    assert_eq!(render(&document), expected);
    // Dropping a Value this deep recurses in serde_json: take it apart by hand.
    let mut value = document.remove("a").unwrap_or(Value::Null);
    while let Value::Array(mut items) = value {
        value = items.pop().unwrap_or(Value::Null);
    }
}

#[test]
fn no_projection_exists_before_the_genesis_event_and_a_mismatch_is_a_warning_of_conflict() {
    assert_eq!(text(&State::default()).unwrap(), None);
    let warning = mismatch();
    assert_eq!(warning.code().id(), "projection_mismatch");
    assert_eq!(warning.reason(), Reason::Conflict);
    assert!(
        warning.message().contains("wayloop/state.yaml"),
        "{}",
        warning.message()
    );
}

#[test]
fn a_projection_the_storage_refused_is_a_warning_of_state_naming_the_operation() {
    let renamed = not_current("flush", "", "disk full", true);
    assert_eq!(renamed.code().id(), "projection_not_current");
    assert!(
        renamed.message().contains("holds the projection"),
        "{}",
        renamed.message()
    );
    let warning = not_current("rename", "state.yaml", "disk full", false);
    assert_eq!(warning.code().id(), "projection_not_current");
    assert_eq!(warning.reason(), Reason::State);
    for part in [
        "rename",
        "wayloop/state.yaml",
        "disk full",
        "previous projection",
    ] {
        assert!(
            warning.message().contains(part),
            "{part}: {}",
            warning.message()
        );
    }
}
