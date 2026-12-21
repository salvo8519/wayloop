//! Tests of the TOML reading rules (SPEC-0004 R34; plan, D8; tasks, T3).

use serde_json::{Value, json};
use wayloop_core::artifacts::locations::{MAX_DOCUMENT_BYTES, MAX_NESTING};
use wayloop_schemas::config::TomlType;
use wayloop_schemas::validate::ReadBound;

use super::Parsed;

/// `text` read within the room of a document, which must succeed.
fn parsed(text: &str) -> Parsed {
    super::parse(text, MAX_DOCUMENT_BYTES).unwrap_or_else(|e| panic!("{text:?}: {e:?}"))
}

/// The document of `text`, as a JSON value.
fn document(text: &str) -> Value {
    Value::Object(parsed(text).document)
}

/// The line and the message of the refusal of `text`, a refusal of its syntax, not of a bound.
fn refused(text: &str) -> (u64, String) {
    let Err(error) = super::parse(text, MAX_DOCUMENT_BYTES) else {
        panic!("{text:?} was accepted");
    };
    assert_eq!(error.bound, None, "{text:?}");
    (error.line.get().get(), error.message)
}

/// The lines of `text`, by pointer.
fn lines(text: &str) -> Vec<(String, u64)> {
    let lines = parsed(text).lines.0;
    lines
        .into_iter()
        .map(|(pointer, line)| (pointer.as_str().to_owned(), line.get().get()))
        .collect()
}

#[test]
fn tables_dotted_keys_and_inline_tables_build_one_document() {
    let text = "approvers = [\"@alice\"]\n\
                [limits]\n\
                attempts = 3\n\
                lease_minutes = 0x1e\n\
                [project]\n\
                name = 'demo'\n\
                channel.read_only = true\n\
                policy = { autonomy_profile = \"supervised\", kept_gates = [] }\n\
                [[policy_areas]]\n\
                name = \"core\"\n\
                [[policy_areas]]\n\
                name = \"docs\"\n";
    assert_eq!(
        document(text),
        json!({
            "approvers": ["@alice"],
            "limits": {"attempts": 3, "lease_minutes": 30},
            "project": {
                "name": "demo",
                "channel": {"read_only": true},
                "policy": {"autonomy_profile": "supervised", "kept_gates": []}
            },
            "policy_areas": [{"name": "core"}, {"name": "docs"}]
        })
    );
}

#[test]
fn the_lines_of_the_project_file_are_those_of_its_keys() {
    // T3: the line of a member is the line of its key; of a table of an array of tables, its
    // header; of an element of an array, where it starts.
    let text = "# comment\n\
                [limits]\n\
                attempts = 3\n\
                \n\
                budgets.sprint = 10\n\
                list = [\n  1,\n  2,\n]\n\
                [[areas]]\n\
                name = \"core\"\n";
    assert_eq!(
        lines(text),
        [
            ("/areas".to_owned(), 10),
            ("/areas/0".to_owned(), 10),
            ("/areas/0/name".to_owned(), 11),
            ("/limits".to_owned(), 2),
            ("/limits/attempts".to_owned(), 3),
            ("/limits/budgets".to_owned(), 5),
            ("/limits/budgets/sprint".to_owned(), 5),
            ("/limits/list".to_owned(), 6),
            ("/limits/list/0".to_owned(), 7),
            ("/limits/list/1".to_owned(), 8),
        ]
    );
}

#[test]
fn an_empty_file_is_an_empty_document() {
    assert_eq!(document(""), json!({}));
    assert_eq!(document("# only a comment\n\n"), json!({}));
}

#[test]
fn a_date_a_time_and_nan_reach_the_core_as_foreign_values() {
    // T3, R34: a value without a JSON form is listed with its pointer and its TOML type, keeps
    // its line, and is left out of the document; in an array it is null, so that the pointers
    // of the elements after it do not move.
    let text = "[limits]\n\
                attempts = 3\n\
                lease_minutes = 2026-12-21\n\
                [budgets]\n\
                sprint = nan\n\
                at = 2026-12-21T10:00:00Z\n\
                local = 2026-12-21T10:00:00\n\
                time = 10:00:00\n\
                list = [1, -inf, 2]\n\
                spaced = 2026-12-21 10:00:00+01:00\n";
    let parsed = parsed(text);
    assert_eq!(
        Value::Object(parsed.document),
        json!({"limits": {"attempts": 3}, "budgets": {"list": [1, null, 2]}})
    );
    let foreign: Vec<(&str, TomlType)> = parsed
        .foreign
        .iter()
        .map(|f| (f.pointer.as_str(), f.toml_type))
        .collect();
    assert_eq!(
        foreign,
        [
            ("/budgets/at", TomlType::OffsetDateTime),
            ("/budgets/list/1", TomlType::Float),
            ("/budgets/local", TomlType::LocalDateTime),
            ("/budgets/spaced", TomlType::OffsetDateTime),
            ("/budgets/sprint", TomlType::Float),
            ("/budgets/time", TomlType::LocalTime),
            ("/limits/lease_minutes", TomlType::LocalDate),
        ]
    );
    let line_of = |pointer: &str| {
        parsed
            .lines
            .0
            .iter()
            .find(|(p, _)| p.as_str() == pointer)
            .map(|(_, line)| line.get().get())
    };
    assert_eq!(line_of("/limits/lease_minutes"), Some(3));
    assert_eq!(line_of("/budgets/sprint"), Some(5));
}

#[test]
fn a_key_or_a_table_defined_twice_is_refused_with_its_line() {
    for (text, line) in [
        ("a = 1\na = 2\n", 2),
        ("[a]\nb = 1\n[a]\n", 3),
        ("[a]\nb.c = 1\n[a.b]\n", 3),
        ("[a.b]\nc = 1\n[a]\nb.d = 2\n", 4),
        ("a = {b = 1}\n[a.c]\n", 2),
        ("a = {b = 1}\na.c = 2\n", 2),
        ("a = [1]\n[[a]]\n", 2),
        ("[[a]]\n[a]\n", 2),
        ("x = {a.b = 1, a = 2}\n", 1),
        ("a.b = 1\na.b.c = 2\n", 2),
        ("[[t.arr]]\n[t]\narr.val = 1\n", 3),
    ] {
        let (at, message) = refused(text);
        assert_eq!(at, line, "{text:?}: {message}");
    }
}

#[test]
fn tables_valid_in_toml_are_accepted() {
    // A header may define a table created as a parent by an earlier header, and add a table
    // below one defined by dotted keys; an array of tables takes a header below its last table.
    assert_eq!(
        document("[a.b]\nc = 1\n[a]\nd = 2\n"),
        json!({"a": {"b": {"c": 1}, "d": 2}})
    );
    assert_eq!(
        document("[fruit]\napple.color = \"red\"\n[fruit.apple.texture]\nsmooth = true\n"),
        json!({"fruit": {"apple": {"color": "red", "texture": {"smooth": true}}}})
    );
    assert_eq!(
        document("[[a]]\nx = 1\n[a.b]\ny = 2\n[[a]]\nx = 3\n"),
        json!({"a": [{"x": 1, "b": {"y": 2}}, {"x": 3}]})
    );
    assert_eq!(
        document("x = {a.b = 1, a.c = 2}\n"),
        json!({"x": {"a": {"b": 1, "c": 2}}})
    );
}

#[test]
fn text_that_is_not_toml_is_refused_with_the_line_of_the_fault() {
    for (text, line) in [
        ("a = 1\nb = \n", 2),
        ("a = 1\n[b\n", 2),
        ("a = \"unclosed\n", 1),
        ("a = 1 2\n", 1),
    ] {
        let (at, message) = refused(text);
        assert_eq!(at, line, "{text:?}: {message}");
        assert!(message.contains("TOML"), "{message}");
    }
}

#[test]
fn an_integer_beyond_64_bits_and_a_float_beyond_a_double_are_refused() {
    let (_, message) = refused("a = 9223372036854775808\n");
    assert!(message.contains("64-bit"), "{message}");
    assert_eq!(
        document("a = -9223372036854775808\n"),
        json!({"a": i64::MIN})
    );
    let (_, message) = refused("a = 1e400\n");
    assert!(message.contains("double"), "{message}");
    assert_eq!(
        document("a = 1_000\nb = 0b101\nc = 0o17\nd = 1.5e3\n"),
        json!({"a": 1000, "b": 5, "c": 15, "d": 1500.0})
    );
}

#[test]
fn values_nested_deeper_than_the_bound_are_refused() {
    // T3, AC32: a file nested deeper than MAX_NESTING gives `syntax`; arrays and inline tables
    // in a value, headers and dotted keys all count, the root being level 1.
    let within = format!(
        "a = {}1{}\n",
        "[".repeat(MAX_NESTING - 1),
        "]".repeat(MAX_NESTING - 1)
    );
    parsed(&within);
    let beyond = format!(
        "a = {}1{}\n",
        "[".repeat(MAX_NESTING),
        "]".repeat(MAX_NESTING)
    );
    let (at, message) = refused(&beyond);
    assert_eq!(at, 1);
    assert!(message.contains("nested deeper"), "{message}");
    let keys = |n: usize| vec!["k"; n].join(".");
    parsed(&format!("[{}]\n", keys(MAX_NESTING - 1)));
    for text in [
        format!("[{}]\n", keys(MAX_NESTING)),
        format!("{} = 1\n", keys(MAX_NESTING + 1)),
        format!("[[{}]]\n", keys(MAX_NESTING - 1)),
        format!("[{}]\nx = {{y = {{}}}}\n", keys(MAX_NESTING - 2)),
        format!(
            "x = {}{{}}{}\n",
            "{a = ".repeat(MAX_NESTING),
            "}".repeat(MAX_NESTING)
        ),
    ] {
        let (_, message) = refused(&text);
        assert!(message.contains("nested deeper"), "{text}: {message}");
    }
}

#[test]
fn the_receiver_stops_the_parser_at_the_bound_under_a_small_stack() {
    // T3, plan D8 and its risk: a file nested 200000 levels deep is refused under a stack of
    // 1 MiB, half the stack of a thread of the standard library, in a debug build, whose frames
    // are the largest: the parser recurses no deeper than the bound, where one frame per level
    // of the file would need far more.
    let deep = 200_000;
    let text = format!("a = {}{}\n", "[".repeat(deep), "]".repeat(deep));
    let inline = format!("a = {}{}\n", "{b = ".repeat(deep), "}".repeat(deep));
    let refusal = std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(move || (refused(&text), refused(&inline)))
        .unwrap()
        .join()
        .unwrap();
    for (at, message) in [refusal.0, refusal.1] {
        assert_eq!(at, 1);
        assert!(message.contains("nested deeper"), "{message}");
    }
}

#[test]
fn a_document_beyond_its_room_is_refused_for_the_bound_of_a_document() {
    let text = format!("a = [{}]\n", vec!["1"; 1000].join(","));
    let error = super::parse(&text, 64 * 1024).unwrap_err();
    assert_eq!(error.bound, Some(ReadBound::Document));
    assert!(super::parse(&text, MAX_DOCUMENT_BYTES).is_ok());
}

#[test]
fn every_pair_under_a_long_header_counts_the_path_of_its_header() {
    // Review of #56, B1: a pair is placed by walking the path of its header, so each pair
    // counts the bytes of that path against the room of the document; a long header with many
    // short pairs stops at the bound of a document instead of costing the length of the header
    // times the number of pairs.
    let segment = "k".repeat(2_000);
    let header = vec![segment.as_str(); 50].join(".");
    let many = pairs(10_000);
    let text = format!("[{header}]\n{many}");
    assert!(text.len() < 300_000);
    let error = super::parse(&text, MAX_DOCUMENT_BYTES).unwrap_err();
    assert_eq!(error.bound, Some(ReadBound::Document));
    // Refused while the pairs are placed, in the order of the file, at one of the first 100
    // pairs: not after placing them all, when the document is written in the order of its keys.
    assert!(error.line.get().get() < 100, "{error:?}");
    // A few pairs under the same header fit.
    let few = pairs(3);
    assert!(super::parse(&format!("[{header}]\n{few}"), MAX_DOCUMENT_BYTES).is_ok());
}

/// `n` pairs `p<i> = 1`, one per line.
fn pairs(n: usize) -> String {
    use core::fmt::Write as _;
    (0..n).fold(String::new(), |mut text, i| {
        let _ = writeln!(text, "p{i} = 1");
        text
    })
}
