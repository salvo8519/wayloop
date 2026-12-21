//! Tests of the schema interpreter (SPEC-0001 T4: R1, R12; ADR 0009 C3).
//!
//! Every schema and document of these tests goes through [`check`], which also asks the oracle,
//! a JSON Schema validator used only in tests (plan of SPEC-0001, D5), and fails when the two
//! disagree on the verdict. The oracle checks the named formats with regular expressions
//! written from the specification, independently of the hand-written parsers of the core.

use std::sync::OnceLock;

use proptest::prelude::*;
use regex::Regex;
use serde_json::{Value, json};
use wayloop_schemas::KeptErrors;
use wayloop_schemas::contract::rules::REPORT_ERRORS_MAX;

use super::{LoadError, MAX_DEPTH, Schema};
use crate::envelope::without_nulls;
use crate::{Code, Error, Pointer, Reason};

const CODE: Code = Code::new("artifact_schema");

// Oracle -----------------------------------------------------------------------------------

fn full(pattern: &str) -> Regex {
    Regex::new(&format!("^(?:{pattern})$")).unwrap()
}

/// The checks of the oracle, by format name, written from SPEC-0001 (Identifiers, fields).
fn oracle_format(name: &str, text: &str) -> bool {
    static SEQ: OnceLock<Regex> = OnceLock::new();
    static MILESTONE: OnceLock<Regex> = OnceLock::new();
    static HANDOVER: OnceLock<Regex> = OnceLock::new();
    static DATE_TIME: OnceLock<Regex> = OnceLock::new();
    static LANGUAGE: OnceLock<Regex> = OnceLock::new();
    static HANDLE: OnceLock<Regex> = OnceLock::new();
    let seq = SEQ.get_or_init(|| full("([A-Z]+)-([0-9]{4}|[1-9][0-9]{4,})"));
    let prefix = |p: &str| seq.captures(text).is_some_and(|c| &c[1] == p);
    let part_of = |p: &str| full(&format!("{p}[1-9][0-9]*")).is_match(text);
    match name {
        "brief-id" => prefix("BRIEF"),
        "council-id" => prefix("COUNCIL"),
        "brief-or-council-id" => prefix("BRIEF") || prefix("COUNCIL"),
        "gate-id" => prefix("GATE"),
        "epic-id" => prefix("EPIC"),
        "story-id" => prefix("STORY"),
        "spec-id" => prefix("SPEC"),
        "change-id" => prefix("CHANGE"),
        "task-id" => prefix("TASK"),
        "milestone-id" => MILESTONE
            .get_or_init(|| full("M(0|[1-9][0-9]*)"))
            .is_match(text),
        "handover-id" => HANDOVER
            .get_or_init(|| full("HANDOVER-[1-9][0-9]*-[1-9][0-9]*"))
            .is_match(text),
        "requirement-id" => part_of("R"),
        "criterion-id" => part_of("AC"),
        "decision-id" => part_of("D"),
        "question-id" => part_of("Q"),
        // The number of an item is bounded by its type, a `u32`.
        "item-id" => part_of("C") && text.get(1..).is_some_and(|n| n.parse::<u32>().is_ok()),
        "utc-date-time" => {
            let re = DATE_TIME.get_or_init(|| {
                full("([0-9]{4}-[0-9]{2}-[0-9]{2})T([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9](\\.[0-9]{1,9})?Z")
            });
            // The calendar date is checked by the oracle's own `date` format.
            re.captures(text)
                .is_some_and(|c| oracle_date().is_valid(&json!(&c[1])))
        }
        "timestamp" => {
            static TIMESTAMP: OnceLock<Regex> = OnceLock::new();
            let re = TIMESTAMP.get_or_init(|| {
                full("([0-9]{4}-[0-9]{2}-[0-9]{2})T([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]Z")
            });
            re.captures(text)
                .is_some_and(|c| oracle_date().is_valid(&json!(&c[1])))
        }
        "sha256" => {
            static SHA256: OnceLock<Regex> = OnceLock::new();
            SHA256.get_or_init(|| full("[0-9a-f]{64}")).is_match(text)
        }
        "session-id" => {
            static SESSION: OnceLock<Regex> = OnceLock::new();
            let re = SESSION.get_or_init(|| {
                full("session-[0-9a-f]{8}-([0-9]{4}-[0-9]{2}-[0-9]{2})-(0[1-9]|[1-9][0-9]+)")
            });
            re.captures(text)
                .is_some_and(|c| oracle_date().is_valid(&json!(&c[1])))
        }
        "language-tag" => LANGUAGE
            .get_or_init(|| {
                full("(?i)[a-z]{2,3}(-[a-z]{4})?(-([a-z]{2}|[0-9]{3}))?(-([a-z0-9]{5,8}|[0-9][a-z0-9]{3}))*")
            })
            .is_match(text),
        "project-path" | "common-dir-path" => {
            // Independent of the core: a regular expression per segment, written from the
            // conventions of the contract (one spelling per path).
            static SEGMENT: OnceLock<Regex> = OnceLock::new();
            static DRIVE: OnceLock<Regex> = OnceLock::new();
            let segment = SEGMENT.get_or_init(|| full(r"[^/\\]+"));
            !DRIVE.get_or_init(|| Regex::new("^[A-Za-z]:").unwrap()).is_match(text)
                && text
                    .split('/')
                    .all(|s| segment.is_match(s) && s != "." && s != "..")
        }
        "path-prefix" => is_path_prefix(text),
        "capability" => {
            static CAPABILITY: OnceLock<Regex> = OnceLock::new();
            CAPABILITY
                .get_or_init(|| full("[a-z0-9]+(-[a-z0-9]+)*"))
                .is_match(text)
        }
        "policy-name" => {
            static POLICY_NAME: OnceLock<Regex> = OnceLock::new();
            POLICY_NAME
                .get_or_init(|| full("[a-z][a-z0-9-]*"))
                .is_match(text)
        }
        "tracker-handle" => {
            HANDLE
                .get_or_init(|| full("@[a-z0-9](-?[a-z0-9])*"))
                .is_match(text)
                && text.len() <= 40
        }
        _ => oracle_ledger_format(name, text)
            .unwrap_or_else(|| panic!("the oracle has no check for the format {name}")),
    }
}

/// The checks of the oracle for the formats of the ledger and of the events, written from
/// SPEC-0003 (Common fields, Coverage and verification) and the standards they cite; `None` for
/// another format.
fn oracle_ledger_format(name: &str, text: &str) -> Option<bool> {
    let accepted = match name {
        "commit-sha" => {
            static COMMIT: OnceLock<Regex> = OnceLock::new();
            COMMIT
                .get_or_init(|| full("[0-9a-f]{40}|[0-9a-f]{64}"))
                .is_match(text)
        }
        "coverage-unit" => {
            static UNIT: OnceLock<Regex> = OnceLock::new();
            UNIT.get_or_init(|| full("([0-9]{4}|[1-9][0-9]{4,})/R[1-9][0-9]*/AC[1-9][0-9]*"))
                .is_match(text)
        }
        // SPEC-0002, table Evidence kinds (#393, decided by the maintainer on 2026-11-30).
        "requirement-ref" => {
            static REQUIREMENT: OnceLock<Regex> = OnceLock::new();
            REQUIREMENT
                .get_or_init(|| full("([0-9]{4}|[1-9][0-9]{4,})/R[1-9][0-9]*(/AC[1-9][0-9]*)?"))
                .is_match(text)
        }
        "project-name" => {
            static PROJECT: OnceLock<Regex> = OnceLock::new();
            PROJECT
                .get_or_init(|| full("[a-z0-9]+(-[a-z0-9]+)*"))
                .is_match(text)
        }
        "artifact-id" => is_artifact_id(text),
        "subject-id" => text == "configuration" || is_artifact_id(text),
        "currency" => {
            static CURRENCY: OnceLock<Regex> = OnceLock::new();
            CURRENCY.get_or_init(|| full("[A-Z]{3}")).is_match(text)
        }
        "uuid" => {
            static UUID: OnceLock<Regex> = OnceLock::new();
            UUID.get_or_init(|| {
                full("[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
            })
            .is_match(text)
        }
        "wayloop-variable" => text.starts_with("WAYLOOP_"),
        "semantic-version" => {
            // The regular expression that semver.org suggests for Semantic Versioning 2.0.0.
            static SEMVER: OnceLock<Regex> = OnceLock::new();
            SEMVER
                .get_or_init(|| {
                    full(
                        r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-((?:0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*)(?:\.(?:0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*))*))?(?:\+([0-9a-zA-Z-]+(?:\.[0-9a-zA-Z-]+)*))?",
                    )
                })
                .is_match(text)
        }
        _ => return None,
    };
    Some(accepted)
}

/// Whether `text` is a `path-prefix`, by the oracle: a project path, or a folder written with
/// one trailing `/` (SPEC-0002, Autonomy profiles; #415). Independent of the core: a regular
/// expression written from the decision of the maintainer.
fn is_path_prefix(text: &str) -> bool {
    static PREFIX: OnceLock<Regex> = OnceLock::new();
    static DRIVE: OnceLock<Regex> = OnceLock::new();
    PREFIX
        .get_or_init(|| full(r"([^/\\]+/)*[^/\\]+/?"))
        .is_match(text)
        && !DRIVE
            .get_or_init(|| Regex::new("^[A-Za-z]:").unwrap())
            .is_match(text)
        && text
            .trim_end_matches('/')
            .split('/')
            .all(|s| s != "." && s != "..")
}

/// Whether `text` is the identifier of an artifact, by the oracle, written from SPEC-0001
/// (Identifiers).
fn is_artifact_id(text: &str) -> bool {
    static ARTIFACT: OnceLock<Regex> = OnceLock::new();
    ARTIFACT
        .get_or_init(|| {
            full(
                "(BRIEF|COUNCIL|GATE|EPIC|STORY|SPEC|CHANGE|TASK)-([0-9]{4}|[1-9][0-9]{4,})|M(0|[1-9][0-9]*)|HANDOVER-[1-9][0-9]*-[1-9][0-9]*",
            )
        })
        .is_match(text)
}

/// Every named format, by its name: the one list of `wayloop_schemas::Format`. The oracle
/// checks each with its own regular expression, and `FORMAT_EXAMPLES` gives each its examples.
fn formats() -> Vec<&'static str> {
    wayloop_schemas::Format::ALL
        .iter()
        .map(|f| f.id())
        .collect()
}

/// The formats the oracle checks with its own builtin check, independent of the core.
const BUILTIN: [&str; 2] = ["date", "json-pointer"];

fn oracle_date() -> &'static jsonschema::Validator {
    static DATE: OnceLock<jsonschema::Validator> = OnceLock::new();
    DATE.get_or_init(|| {
        jsonschema::draft202012::options()
            .should_validate_formats(true)
            .build(&json!({"type": "string", "format": "date"}))
            .unwrap()
    })
}

pub(crate) fn oracle(schema: &Value) -> jsonschema::Validator {
    assert!(
        jsonschema::meta::is_valid(schema),
        "not a JSON Schema: {schema}"
    );
    let mut options = jsonschema::draft202012::options()
        .should_validate_formats(true)
        .should_ignore_unknown_formats(false);
    for name in formats().into_iter().filter(|n| !BUILTIN.contains(n)) {
        options = options.with_format(name, move |text: &str| oracle_format(name, text));
    }
    options.build(schema).unwrap()
}

/// The errors of `document` against `schema`, after checking that the oracle agrees on the
/// verdict and that a second run gives the same errors.
fn check(schema: &Value, document: &Value) -> Vec<Error> {
    let loaded = Schema::load(schema).unwrap();
    let errors = loaded.validate(document, CODE).kept().to_vec();
    // The oracle knows no bound on integers: the decision of the maintainer of 2026-11-20 is
    // added to its verdict, checked on every number of the document.
    assert_eq!(
        // ADR 0009 C2 reads a member set to null as absent, which JSON Schema does not: the
        // oracle is given the document as the interpreter reads it.
        oracle(schema).is_valid(&without_nulls(document)) && !beyond_safe(document),
        errors.is_empty(),
        "the oracle disagrees on {document} against {schema}: {errors:?}"
    );
    assert_eq!(
        loaded.validate(document, CODE).kept(),
        errors,
        "not deterministic"
    );
    errors
}

/// Whether `value` holds an integer beyond plus or minus (2^53 - 1), checked with the
/// arithmetic of floats, independently of the interpreter. It looks at every number, while
/// the interpreter checks only the numbers a schema describes: it matches the interpreter
/// only for documents that their schema describes fully, as every document of these tests
/// that holds such a number is (see `a_number_no_schema_describes_is_not_checked`).
fn beyond_safe(value: &Value) -> bool {
    match value {
        Value::Number(n) => {
            let f = n.as_f64().unwrap();
            f.fract() == 0.0 && f.abs() > 9_007_199_254_740_991.0
                || n.as_i64()
                    .is_some_and(|i| i.unsigned_abs() > 9_007_199_254_740_991)
                || n.as_u64().is_some_and(|u| u > 9_007_199_254_740_991)
        }
        Value::Array(items) => items.iter().any(beyond_safe),
        Value::Object(members) => members.values().any(beyond_safe),
        _ => false,
    }
}

fn at(pointer: &str) -> Pointer {
    Pointer::parse(pointer).unwrap()
}

/// The pointer and the reason of each error, in order.
fn found(errors: &[Error]) -> Vec<(String, Reason)> {
    errors
        .iter()
        .map(|e| (e.pointer().to_string(), e.reason()))
        .collect()
}

fn only(errors: &[Error]) -> &Error {
    assert_eq!(errors.len(), 1, "{errors:?}");
    &errors[0]
}

// Schemas of the tests ----------------------------------------------------------------------

fn brief() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "A brief, reduced",
        "type": "object",
        "additionalProperties": false,
        "required": ["kind", "title", "status", "problem", "goals"],
        "properties": {
            "kind": {"const": "brief"},
            "title": {"type": "string", "minLength": 1, "maxLength": 120},
            "status": {"enum": ["draft", "approved", "superseded"]},
            "problem": {"type": "string"},
            "owner": {"type": "string", "format": "tracker-handle"},
            "goals": {"type": "array", "minItems": 1, "items": {"type": "string"}},
            "schema_version": {"type": "integer", "minimum": 1},
            "superseded_by": {
                "type": "array",
                "minItems": 1,
                "items": {"type": "string", "format": "brief-id"}
            }
        },
        "allOf": [
            {
                "if": {"properties": {"status": {"const": "superseded"}}, "required": ["status"]},
                "then": {"required": ["superseded_by"]}
            }
        ]
    })
}

fn valid_brief() -> Value {
    json!({
        "kind": "brief",
        "title": "Freelancers record their working time",
        "status": "draft",
        "problem": "Recording time breaks the flow.",
        "owner": "@example-owner",
        "goals": ["Record a time entry with one command"],
        "schema_version": 1
    })
}

fn with(mut document: Value, key: &str, value: Value) -> Value {
    document[key] = value;
    document
}

fn without(mut document: Value, key: &str) -> Value {
    document.as_object_mut().unwrap().remove(key);
    document
}

// Valid documents ---------------------------------------------------------------------------

#[test]
fn a_valid_document_gives_no_error() {
    assert_eq!(check(&brief(), &valid_brief()), []);
}

// One reason per keyword ----------------------------------------------------------------------

#[test]
fn required_maps_to_missing() {
    let errors = check(&brief(), &without(valid_brief(), "problem"));
    let error = only(&errors);
    assert_eq!(error.code(), &CODE);
    assert_eq!(error.pointer(), &at("/problem"));
    assert_eq!(error.reason(), Reason::Missing);
    assert_eq!(error.expected(), None);
    assert_eq!(error.fix(), None);
}

#[test]
fn a_required_inside_then_maps_to_requires_with_the_condition_in_pointers() {
    let superseded = with(valid_brief(), "status", json!("superseded"));
    let errors = check(&brief(), &superseded);
    let error = only(&errors);
    assert_eq!(error.pointer(), &at("/superseded_by"));
    assert_eq!(error.reason(), Reason::Requires);
    assert_eq!(error.pointers(), Some(&[at("/status")][..]));
    // The condition does not hold: nothing is required.
    assert_eq!(check(&brief(), &valid_brief()), []);
    let given = with(superseded, "superseded_by", json!(["BRIEF-0002"]));
    assert_eq!(check(&brief(), &given), []);
}

#[test]
fn a_field_missing_under_required_and_then_is_reported_once_as_missing() {
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["a", "b"],
        "properties": {"a": {"type": "string"}, "b": {"type": "string"}},
        "if": {"properties": {"a": {"const": "x"}}},
        "then": {"required": ["b"]}
    });
    let errors = check(&schema, &json!({"a": "x"}));
    assert_eq!(found(&errors), [("/b".to_owned(), Reason::Missing)]);
}

#[test]
fn the_pointers_of_requires_name_the_members_the_condition_tested() {
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {"a": {}, "b": {}, "c": {}},
        "if": {"required": ["c", "a"], "properties": {"a": {"const": "x"}}},
        "then": {"required": ["b"]}
    });
    // `a` is tested by `properties` and by `required`: listed once, in byte order.
    let errors = check(&schema, &json!({"c": 1, "a": "x"}));
    let error = only(&errors);
    assert_eq!(error.pointer(), &at("/b"));
    assert_eq!(error.pointers(), Some(&[at("/a"), at("/c")][..]));
    let by_required = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {"a": {}, "b": {}},
        "if": {"required": ["a"]},
        "then": {"required": ["b"]}
    });
    let errors = check(&by_required, &json!({"a": "x"}));
    assert_eq!(only(&errors).pointers(), Some(&[at("/a")][..]));
}

#[test]
fn a_condition_true_by_an_absent_member_gives_no_pointers() {
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {"a": {}, "b": {}},
        "if": {"properties": {"a": {"const": "x"}}},
        "then": {"required": ["b"]}
    });
    let errors = check(&schema, &json!({}));
    let error = only(&errors);
    assert_eq!(error.pointer(), &at("/b"));
    assert_eq!(error.reason(), Reason::Requires);
    // C2: an empty list would say that no member is involved; the field is left out.
    assert_eq!(error.pointers(), None);
    assert!(
        serde_json::to_value(error)
            .unwrap()
            .get("pointers")
            .is_none()
    );
}

#[test]
fn contains_in_a_condition_selects_a_requirement() {
    // AC35 of SPEC-0001: a rubric is required when the verification contains judge.
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["verification"],
        "properties": {
            "verification": {
                "type": "array",
                "minItems": 1,
                "items": {"enum": ["tdd", "property", "judge"]}
            },
            "rubric": {"type": "string"}
        },
        "allOf": [{
            "if": {"properties": {"verification": {"contains": {"const": "judge"}}}},
            "then": {"required": ["rubric"]}
        }]
    });
    let errors = check(&schema, &json!({"verification": ["tdd", "judge"]}));
    let error = only(&errors);
    assert_eq!(error.pointer(), &at("/rubric"));
    assert_eq!(error.reason(), Reason::Requires);
    assert_eq!(error.pointers(), Some(&[at("/verification")][..]));
    assert_eq!(check(&schema, &json!({"verification": ["tdd"]})), []);
}

#[test]
fn a_type_in_a_condition_keeps_contains_to_lists() {
    // Review of T7: `contains` holds for a value that is not a list, so the condition states
    // `type: array`; a verification written as a text gives its error of type only.
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "verification": {"type": "array", "items": {"enum": ["tdd", "judge"]}},
            "rubric": {"type": "string"}
        },
        "allOf": [{
            "if": {"properties": {"verification": {"type": "array", "contains": {"const": "judge"}}}},
            "then": {"required": ["rubric"]}
        }]
    });
    let errors = check(&schema, &json!({"verification": "judge"}));
    let error = only(&errors);
    assert_eq!(error.pointer(), &at("/verification"));
    assert_eq!(error.reason(), Reason::Type);
    assert_eq!(
        only(&check(&schema, &json!({"verification": ["judge"]}))).reason(),
        Reason::Requires
    );
    // A type outside the subset is refused in a condition as elsewhere.
    let mut wrong = schema;
    wrong["allOf"][0]["if"]["properties"]["verification"]["type"] = json!("list");
    assert_eq!(
        invalid(&wrong),
        at("/allOf/0/if/properties/verification/type")
    );
}

#[test]
fn additional_properties_false_maps_to_unknown_field_with_the_closest_key() {
    // SPEC-0001 AC9 and brief.invalid.yaml: the unknown key first, then the missing one.
    let document = with(without(valid_brief(), "problem"), "problema", json!("..."));
    let errors = check(&brief(), &document);
    assert_eq!(
        found(&errors),
        [
            ("/problema".to_owned(), Reason::UnknownField),
            ("/problem".to_owned(), Reason::Missing),
        ]
    );
    assert_eq!(errors[0].fix(), Some(&json!("problem")));
    let titolo = with(
        without(valid_brief(), "title"),
        "titolo",
        json!("Un titolo"),
    );
    let errors = check(&brief(), &titolo);
    assert_eq!(errors[0].pointer(), &at("/titolo"));
    assert_eq!(errors[0].fix(), Some(&json!("title")));
}

#[test]
fn an_unknown_key_far_from_every_known_key_has_no_fix() {
    let errors = check(&brief(), &with(valid_brief(), "zzzz", json!(1)));
    let error = only(&errors);
    assert_eq!(error.reason(), Reason::UnknownField);
    assert_eq!(error.fix(), None);
}

#[test]
fn the_message_of_an_unknown_key_quotes_it_within_the_bound() {
    // #416: a key of 1 MiB is quoted within `QUOTED_CHARS` characters, not copied whole; the
    // pointer keeps the whole key, since it locates the member.
    use crate::artifacts::locations::{QUOTED_CHARS, quoted};
    let key = "z".repeat(1 << 20);
    let errors = check(&brief(), &with(valid_brief(), &key, json!(1)));
    let error = only(&errors);
    assert_eq!(
        error.message(),
        format!("Unknown field `{}`.", quoted(&key))
    );
    assert!(
        error.message().len() < QUOTED_CHARS + 40,
        "{}",
        error.message().len()
    );
    assert_eq!(error.pointer().as_str().len(), key.len() + 1);
    let short = check(&brief(), &with(valid_brief(), "zzzz", json!(1)));
    assert_eq!(only(&short).message(), "Unknown field `zzzz`.");
}

#[test]
fn the_fix_never_names_a_key_already_present() {
    // `titles` is one edit from `title`, which the document already has.
    let errors = check(&brief(), &with(valid_brief(), "titles", json!("x")));
    assert_eq!(only(&errors).fix(), None);
}

#[test]
fn type_maps_to_type_and_stops_at_the_value() {
    let errors = check(&brief(), &with(valid_brief(), "title", json!(42)));
    let error = only(&errors);
    assert_eq!(error.pointer(), &at("/title"));
    assert_eq!(error.reason(), Reason::Type);
    // A wrong type is one error: the keywords of the value are not checked further.
    let errors = check(&brief(), &json!(["not", "an", "object"]));
    assert_eq!(found(&errors), [(String::new(), Reason::Type)]);
}

#[test]
fn an_optional_member_set_to_null_is_absent() {
    // ADR 0009 C2, SPEC-0001: absent and null mean not given.
    assert_eq!(
        check(&brief(), &with(valid_brief(), "owner", Value::Null)),
        []
    );
    assert_eq!(
        check(&brief(), &with(valid_brief(), "superseded_by", Value::Null)),
        []
    );
    // An unknown member set to null is not given either.
    assert_eq!(
        check(&brief(), &with(valid_brief(), "titolo", Value::Null)),
        []
    );
}

#[test]
fn a_required_member_set_to_null_is_missing() {
    let errors = check(&brief(), &with(valid_brief(), "problem", Value::Null));
    let error = only(&errors);
    assert_eq!(error.pointer(), &at("/problem"));
    assert_eq!(error.reason(), Reason::Missing);
    // A condition reads null as absent: a null status selects nothing.
    assert_eq!(
        found(&check(
            &brief(),
            &with(valid_brief(), "status", Value::Null)
        )),
        [("/status".to_owned(), Reason::Missing)]
    );
    // A member required by a `then` and set to null is reported as absent.
    let superseded = with(
        with(valid_brief(), "status", json!("superseded")),
        "superseded_by",
        Value::Null,
    );
    assert_eq!(
        found(&check(&brief(), &superseded)),
        [("/superseded_by".to_owned(), Reason::Requires)]
    );
}

#[test]
fn a_null_element_of_an_array_is_a_value() {
    let errors = check(
        &brief(),
        &with(valid_brief(), "goals", json!(["One", null])),
    );
    assert_eq!(found(&errors), [("/goals/1".to_owned(), Reason::Type)]);
    assert_eq!(only(&errors).message(), "Expected string, found null.");
}

#[test]
fn the_fix_may_name_a_member_set_to_null() {
    let document = with(
        with(valid_brief(), "problem", Value::Null),
        "problema",
        json!("..."),
    );
    let errors = check(&brief(), &document);
    assert_eq!(
        found(&errors),
        [
            ("/problema".to_owned(), Reason::UnknownField),
            ("/problem".to_owned(), Reason::Missing)
        ]
    );
    assert_eq!(errors[0].fix(), Some(&json!("problem")));
}

#[test]
fn an_integer_is_any_number_without_a_fraction() {
    let schema = json!({"type": "integer", "minimum": 1, "maximum": 3});
    for valid in [json!(1), json!(3), json!(2.0), json!(1e0)] {
        assert_eq!(check(&schema, &valid), [], "{valid}");
    }
    let errors = check(&schema, &json!(1.5));
    assert_eq!(found(&errors), [(String::new(), Reason::Type)]);
    for wrong in [json!("1"), json!(true), Value::Null, json!([1])] {
        assert_eq!(
            found(&check(&schema, &wrong)),
            [(String::new(), Reason::Type)]
        );
    }
    let huge = json!({"type": "integer", "maximum": 3});
    assert_eq!(
        found(&check(&huge, &json!(1e300))),
        [(String::new(), Reason::Range)]
    );
    assert_eq!(
        found(&check(&huge, &json!(u64::MAX))),
        [(String::new(), Reason::Range)]
    );
    let low = json!({"type": "integer", "minimum": -3});
    assert_eq!(
        found(&check(&low, &json!(-1e300))),
        [(String::new(), Reason::Range)]
    );
    assert_eq!(
        found(&check(&low, &json!(i64::MAX))),
        [(String::new(), Reason::Range)]
    );
}

/// 2^53 - 1: the range in which an IEEE 754 double holds every integer exactly (RFC 7493,
/// I-JSON).
const SAFE: i64 = 9_007_199_254_740_991;

#[test]
fn a_number_no_schema_describes_is_not_checked() {
    // Called directly: the oracle with the bound added would refuse it. The member of an open
    // object is described by no schema, so its integer is not bounded (canonical JSON keeps a
    // canonical form for it, RFC 8785).
    let schema = Schema::load(&json!({"type": "object"})).unwrap();
    let document = json!({"any": 9_007_199_254_740_993_u64});
    assert_eq!(schema.validate(&document, CODE).kept(), []);
}

#[test]
fn digits_beyond_the_precision_of_a_double_are_not_seen() {
    // Numbers are read as IEEE 754 doubles, as RFC 8785 reads them: this one is 1.0.
    let document: Value = serde_json::from_str("1.0000000000000001").unwrap();
    assert_eq!(check(&json!({"type": "integer"}), &document), []);
}

#[test]
fn integers_are_bounded_to_the_safe_range_whatever_the_schema_says() {
    // Decision of the maintainer, 2026-11-20: an integer beyond plus or minus (2^53 - 1) is
    // refused with the reason range, by one error, before any other keyword of the value.
    let integer = json!({"type": "integer"});
    for valid in [json!(SAFE), json!(-SAFE), json!(4364.0), json!(0)] {
        assert_eq!(check(&integer, &valid), [], "{valid}");
    }
    for beyond in [
        json!(SAFE + 1),
        json!(-SAFE - 1),
        json!(9_007_199_254_740_992.0),
        json!(u64::MAX),
        json!(1e300),
    ] {
        let errors = check(&integer, &beyond);
        assert_eq!(found(&errors), [(String::new(), Reason::Range)], "{beyond}");
    }
    let bounded = json!({"type": "integer", "minimum": 0, "maximum": 3});
    assert_eq!(
        found(&check(&bounded, &json!(SAFE + 1))),
        [(String::new(), Reason::Range)]
    );
    let listed = json!({"enum": [1, 2]});
    assert_eq!(
        found(&check(&listed, &json!(-SAFE - 1))),
        [(String::new(), Reason::Range)]
    );
    let untyped = json!({"type": "array", "items": {}});
    assert_eq!(
        found(&check(&untyped, &json!([1, SAFE + 1]))),
        [("/1".to_owned(), Reason::Range)]
    );
}

#[test]
fn numbers_compare_by_value() {
    let schema = json!({"type": "integer", "minimum": 4364, "maximum": 4364});
    assert_eq!(check(&schema, &json!(4364.0)), []);
    assert_eq!(
        found(&check(&schema, &json!(4363.0))),
        [(String::new(), Reason::Range)]
    );
    assert_eq!(
        found(&check(&schema, &json!(4365))),
        [(String::new(), Reason::Range)]
    );
    assert_eq!(check(&json!({"const": 4364}), &json!(4364.0)), []);
}

#[test]
fn integers_of_a_schema_are_within_the_safe_range() {
    let beyond = SAFE + 1;
    let cases = [
        (json!({"type": "integer", "maximum": beyond}), "/maximum"),
        (json!({"type": "integer", "minimum": -beyond}), "/minimum"),
        (json!({"enum": [1, beyond]}), "/enum/1"),
        (json!({"const": -beyond}), "/const"),
    ];
    for (schema, pointer) in cases {
        assert_eq!(invalid(&schema), at(pointer), "{schema}");
    }
    assert!(Schema::load(&json!({"type": "integer", "minimum": -SAFE, "maximum": SAFE})).is_ok());
}

#[test]
fn every_type_of_the_subset_is_checked() {
    let cases = [
        ("boolean", json!(true), json!("true")),
        ("integer", json!(7), json!(7.5)),
        ("string", json!("s"), json!(1)),
        ("array", json!([]), json!({})),
        ("object", json!({}), json!([])),
    ];
    for (name, valid, wrong) in cases {
        let schema = json!({"type": name});
        assert_eq!(check(&schema, &valid), [], "{name}");
        let errors = check(&schema, &wrong);
        assert_eq!(found(&errors), [(String::new(), Reason::Type)], "{name}");
    }
}

#[test]
fn enum_maps_to_enum_with_the_accepted_values_in_expected() {
    let errors = check(
        &brief(),
        &with(valid_brief(), "status", json!("implementing")),
    );
    let error = only(&errors);
    assert_eq!(error.pointer(), &at("/status"));
    assert_eq!(error.reason(), Reason::Enum);
    assert_eq!(
        error.expected(),
        Some(&[json!("draft"), json!("approved"), json!("superseded")][..])
    );
}

#[test]
fn a_misspelt_enum_value_gets_the_closest_value_as_fix() {
    // #416: as for a misspelt key, the closest accepted value when one is close enough.
    let fix = |value: Value| {
        let errors = check(&brief(), &with(valid_brief(), "status", value));
        only(&errors).fix().cloned()
    };
    assert_eq!(fix(json!("approve")), Some(json!("approved")));
    assert_eq!(fix(json!("Draft")), Some(json!("draft")));
    assert_eq!(fix(json!("implementing")), None);
    assert_eq!(fix(json!("")), None);
    // A value that is not a string gets the type error, never a fix.
    let schema = json!({"enum": ["one", 1]});
    assert_eq!(only(&check(&schema, &json!(2))).fix(), None);
    assert_eq!(
        only(&check(&schema, &json!("ones"))).fix(),
        Some(&json!("one"))
    );
    // A const is the one accepted value: its fix when the value is close.
    let errors = check(&brief(), &with(valid_brief(), "kind", json!("brif")));
    assert_eq!(only(&errors).fix(), Some(&json!("brief")));
}

#[test]
fn const_maps_to_enum_with_its_value_in_expected() {
    let errors = check(&brief(), &with(valid_brief(), "kind", json!("story")));
    let error = only(&errors);
    assert_eq!(error.reason(), Reason::Enum);
    assert_eq!(error.expected(), Some(&[json!("brief")][..]));
}

#[test]
fn enum_compares_numbers_by_value() {
    let schema = json!({"enum": [1, "one", true, null]});
    for valid in [json!(1), json!(1.0), json!("one"), json!(true), Value::Null] {
        assert_eq!(check(&schema, &valid), [], "{valid}");
    }
    for wrong in [
        json!(2),
        json!(1.5),
        json!("1"),
        json!(false),
        json!([1]),
        json!({}),
    ] {
        assert_eq!(
            found(&check(&schema, &wrong)),
            [(String::new(), Reason::Enum)]
        );
    }
}

#[test]
fn length_keywords_map_to_length() {
    let errors = check(&brief(), &with(valid_brief(), "title", json!("")));
    assert_eq!(found(&errors), [("/title".to_owned(), Reason::Length)]);
    let long = "x".repeat(121);
    let errors = check(&brief(), &with(valid_brief(), "title", json!(long)));
    assert_eq!(found(&errors), [("/title".to_owned(), Reason::Length)]);
    let errors = check(&brief(), &with(valid_brief(), "goals", json!([])));
    assert_eq!(found(&errors), [("/goals".to_owned(), Reason::Length)]);
    let at_most = json!({"type": "array", "maxItems": 1});
    assert_eq!(
        found(&check(&at_most, &json!([1, 2]))),
        [(String::new(), Reason::Length)]
    );
}

#[test]
fn a_length_counts_characters_not_bytes() {
    let schema = json!({"type": "string", "maxLength": 3});
    assert_eq!(check(&schema, &json!("\u{e8}\u{e8}\u{e8}")), []);
    assert_eq!(check(&schema, &json!("\u{1f600}ab")), []);
    assert_eq!(
        found(&check(&schema, &json!("\u{e8}\u{e8}\u{e8}\u{e8}"))),
        [(String::new(), Reason::Length)]
    );
}

#[test]
fn numeric_bounds_map_to_range() {
    let errors = check(&brief(), &with(valid_brief(), "schema_version", json!(0)));
    assert_eq!(
        found(&errors),
        [("/schema_version".to_owned(), Reason::Range)]
    );
}

#[test]
fn format_maps_to_syntax_with_a_fix_when_one_can_be_derived() {
    let errors = check(
        &brief(),
        &with(valid_brief(), "owner", json!("example-owner")),
    );
    let error = only(&errors);
    assert_eq!(error.pointer(), &at("/owner"));
    assert_eq!(error.reason(), Reason::Syntax);
    assert_eq!(error.expected(), None);
    assert_eq!(error.fix(), Some(&json!("@example-owner")));
    let document = with(
        with(valid_brief(), "status", json!("superseded")),
        "superseded_by",
        json!(["BRIEF-0002", "brief-7"]),
    );
    let errors = check(&brief(), &document);
    let error = only(&errors);
    assert_eq!(error.pointer(), &at("/superseded_by/1"));
    assert_eq!(error.fix(), Some(&json!("BRIEF-0007")));
    let errors = check(&brief(), &with(valid_brief(), "owner", json!("@ no way")));
    assert_eq!(only(&errors).fix(), None);
}

/// One value, one error: the most basic rule it breaks, in the order type, enum, length,
/// format (the order of the errors in `mod.rs`; #364, decided by the maintainer on 2026-11-28).
#[test]
fn a_failing_length_stops_the_check_of_the_format() {
    let schema = json!({"type": "string", "minLength": 10, "maxLength": 10, "format": "date"});
    assert_eq!(check(&schema, &json!("2026-11-28")), []);
    for short_or_long in ["26-1-1", "not-a-date-at-all"] {
        assert_eq!(
            found(&check(&schema, &json!(short_or_long))),
            [(String::new(), Reason::Length)],
            "{short_or_long}"
        );
    }
    assert_eq!(
        found(&check(&schema, &json!("2026-02-30"))),
        [(String::new(), Reason::Syntax)]
    );
    assert_eq!(
        found(&check(&schema, &json!(20_261_128))),
        [(String::new(), Reason::Type)]
    );
    // The name of a member follows the same order, at the pointer of the member.
    let names = json!({
        "type": "object",
        "propertyNames": {"type": "string", "maxLength": 3, "format": "json-pointer"}
    });
    assert_eq!(
        found(&check(&names, &json!({"abcd": 1}))),
        [("/abcd".to_owned(), Reason::Length)]
    );
}

/// A failing `enum` or `const` stops every other check of the value and inside it: the accepted
/// values already fix its length and its form (#364, decided by the maintainer on 2026-11-28).
#[test]
fn a_failing_enum_stops_the_bounds_and_the_format() {
    let formatted = json!({"type": "string", "enum": ["2026-11-28"], "format": "date"});
    assert_eq!(check(&formatted, &json!("2026-11-28")), []);
    assert_eq!(
        found(&check(&formatted, &json!("2026-02-30"))),
        [(String::new(), Reason::Enum)]
    );
    let bounded = json!({"type": "string", "const": "ab", "maxLength": 2});
    assert_eq!(check(&bounded, &json!("ab")), []);
    assert_eq!(
        found(&check(&bounded, &json!("abc"))),
        [(String::new(), Reason::Enum)]
    );
    let integer = json!({"type": "integer", "enum": [1, 2], "maximum": 2});
    assert_eq!(
        found(&check(&integer, &json!(3))),
        [(String::new(), Reason::Enum)]
    );
    // The type comes first.
    assert_eq!(
        found(&check(&formatted, &json!(7))),
        [(String::new(), Reason::Type)]
    );
    // Nothing inside the value is checked: no members of a closed object, no elements.
    let closed = json!({
        "type": "object",
        "enum": ["never"],
        "properties": {"a": {"type": "string"}},
        "additionalProperties": false,
        "required": ["a"],
        "propertyNames": {"type": "string", "maxLength": 1}
    });
    assert_eq!(
        found(&check(&closed, &json!({"a": 1, "bb": 2}))),
        [(String::new(), Reason::Enum)]
    );
    let list = json!({
        "type": "array",
        "enum": ["never"],
        "maxItems": 1,
        "items": {"type": "string"}
    });
    assert_eq!(
        found(&check(&list, &json!([1, 2]))),
        [(String::new(), Reason::Enum)]
    );
}

#[test]
fn a_format_applies_to_strings_only() {
    let schema = json!({"format": "date"});
    assert_eq!(check(&schema, &json!(20_261_120)), []);
    assert_eq!(check(&schema, &json!("2026-11-20")), []);
    assert_eq!(
        found(&check(&schema, &json!("2026-02-30"))),
        [(String::new(), Reason::Syntax)]
    );
}

#[test]
fn the_formats_of_the_tests_are_every_named_format() {
    let named = formats();
    let examples: Vec<&str> = FORMAT_EXAMPLES.iter().map(|(name, _, _)| *name).collect();
    let mut sorted = examples.clone();
    sorted.sort_unstable();
    let mut all = named.clone();
    all.sort_unstable();
    assert_eq!(sorted, all);
    // The oracle has a check of its own for every format it does not know as a builtin; it
    // panics on a format it has none for.
    for name in named.into_iter().filter(|n| !BUILTIN.contains(n)) {
        oracle_format(name, "");
    }
}

#[test]
fn every_named_format_is_known_to_the_interpreter_and_to_the_oracle() {
    for name in formats() {
        let schema = json!({"type": "string", "format": name});
        assert!(Schema::load(&schema).is_ok(), "{name}");
        check(&schema, &json!("not one of them"));
    }
}

/// Accepted and refused examples of each named format.
const FORMAT_EXAMPLES: [(&str, &[&str], &[&str]); 39] = [
    (
        "wayloop-variable",
        &["WAYLOOP_", "WAYLOOP_LIMITS_ATTEMPTS", "WAYLOOP_x"],
        &[
            "",
            "WAYLOOP",
            "wayloop_limits",
            "MY_WAYLOOP_X",
            " WAYLOOP_X",
        ],
    ),
    (
        "requirement-ref",
        &["0002/R70", "0002/R70/AC100", "12345/R1", "12345/R1/AC1"],
        &[
            "0002",
            "002/R70",
            "01234/R1",
            "0002/R0",
            "0002/R07",
            "0002/R70/AC0",
            "0002/R70/",
            "0002/R70/AC1/AC2",
            "SPEC-0002/R70",
            "0002/r70",
            "",
        ],
    ),
    (
        "item-id",
        &["C1", "C9", "C10", "C4294967295"],
        &[
            "C0",
            "C01",
            "c1",
            "C",
            "1",
            "C-1",
            "C1a",
            "CC1",
            "C4294967296",
            "",
        ],
    ),
    (
        "commit-sha",
        &[
            "3f1c2a9b7d4e5f60718293a4b5c6d7e8f9012345",
            "0008101820283038404850586068707880889098a0a8b0b8c0c8d0d8e0e8f0f8",
        ],
        &[
            "3F1C2A9B7D4E5F60718293A4B5C6D7E8F9012345",
            "3f1c2a9",
            "3f1c2a9b7d4e5f60718293a4b5c6d7e8f90123450",
            "g f1c2a9b7d4e5f60718293a4b5c6d7e8f901234",
            "",
        ],
    ),
    (
        "coverage-unit",
        &["0009/R6/AC3", "0001/R12/AC10", "12345/R1/AC1"],
        &[
            "0009/R6",
            "009/R6/AC3",
            "01234/R6/AC3",
            "0009/R0/AC3",
            "0009/R6/AC03",
            "SPEC-0009/R6/AC3",
            "0009/r6/ac3",
            "0009/R6/AC3/",
        ],
    ),
    (
        "project-name",
        &["wayloop", "time-tracker-2"],
        &["", "Wayloop", "way_loop", "way--loop", "-way", "loop-"],
    ),
    (
        "artifact-id",
        &[
            "BRIEF-0001",
            "COUNCIL-0001",
            "GATE-0001",
            "M0",
            "M12",
            "EPIC-0003",
            "STORY-0042",
            "SPEC-0003",
            "CHANGE-0012",
            "TASK-10000",
            "HANDOVER-12-3",
        ],
        &[
            "",
            "configuration",
            "TASK-1",
            "task-0001",
            "M02",
            "HANDOVER-12",
            "RULING-0001",
            "12",
        ],
    ),
    (
        "subject-id",
        &["configuration", "SPEC-0003", "M1", "BRIEF-0001"],
        &["", "Configuration", "configurations", "SPEC-3", "12"],
    ),
    (
        "currency",
        &["USD", "EUR"],
        &["usd", "US", "USDT", "US1", ""],
    ),
    (
        "uuid",
        &[
            "5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54",
            "00000000-0000-0000-0000-000000000000",
        ],
        &[
            "5B0C7A1E-3D4F-4E8A-9B2C-6D1E0F3A7B54",
            "5b0c7a1e3d4f4e8a9b2c6d1e0f3a7b54",
            "5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b5",
            "{5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54}",
            "",
        ],
    ),
    (
        "semantic-version",
        &[
            "0.1.0",
            "1.20.3",
            "1.0.0-rc.1",
            "1.0.0-alpha-1+build.7",
            "1.0.0+20270115",
        ],
        &[
            "0.1",
            "01.0.0",
            "1.0.0-01",
            "1.0.0-",
            "1.0.0+",
            "1.0.0-a..b",
            "v1.0.0",
            "1.0.0.0",
            "",
        ],
    ),
    (
        "timestamp",
        &[
            "2026-11-20T08:30:00Z",
            "2024-02-29T23:59:59Z",
            "2027-01-15T00:00:00Z",
        ],
        &[
            "2026-11-20T08:30:00.5Z",
            "2026-11-20T08:30:00.000Z",
            "2026-11-20T08:30:00",
            "2026-11-20T08:30:00+00:00",
            "2026-11-20t08:30:00z",
            "2026-11-20T24:00:00Z",
            "2025-02-29T08:30:00Z",
            "2026-11-20",
        ],
    ),
    (
        "sha256",
        &[
            "0000000000000000000000000000000000000000000000000000000000000000",
            "0008101820283038404850586068707880889098a0a8b0b8c0c8d0d8e0e8f0f8",
        ],
        &[
            "0008101820283038404850586068707880889098A0A8B0B8C0C8D0D8E0E8F0F8",
            "0008101820283038404850586068707880889098a0a8b0b8c0c8d0d8e0e8f0f",
            "0008101820283038404850586068707880889098a0a8b0b8c0c8d0d8e0e8f0f80",
            "g008101820283038404850586068707880889098a0a8b0b8c0c8d0d8e0e8f0f8",
            "",
        ],
    ),
    (
        "session-id",
        &[
            "session-5b0c7a1e-2027-01-15-01",
            "session-5b0c7a1e-2027-01-16-02",
            "session-00000000-2024-02-29-99",
            "session-5b0c7a1e-2027-01-15-100",
        ],
        &[
            "session-5b0c7a1e-2027-01-15-1",
            "session-5b0c7a1e-2027-01-15-00",
            "session-5b0c7a1e-2027-01-15-000",
            "session-5b0c7a1e-2027-01-15-0100",
            "session-5B0C7A1E-2027-01-15-01",
            "session-5b0c7a1-2027-01-15-01",
            "session-5b0c7a1e-2027-02-30-01",
            "session-5b0c7a1e-2027-01-15",
            "SESSION-5b0c7a1e-2027-01-15-01",
            "5b0c7a1e-2027-01-15-01",
        ],
    ),
    (
        "common-dir-path",
        &["wayloop/ledger.jsonl", "wayloop/quarantine/ledger.1.jsonl"],
        &[
            "",
            "/wayloop/ledger.jsonl",
            "../ledger.jsonl",
            "wayloop\\ledger.jsonl",
            "a//b",
        ],
    ),
    (
        "project-path",
        &[
            "plan/briefs/BRIEF-0001.yaml",
            "spec.md",
            "specs/0001-artifact-model/spec.md",
            "..a/b..",
            ".hidden/a",
            "notes:2026.md",
        ],
        &[
            "",
            "/etc/passwd",
            "../outside.yaml",
            "plan/../../outside.yaml",
            "plan/..",
            "a//b",
            "a/./b",
            "./a",
            "a/",
            "plan\\briefs\\BRIEF-0001.yaml",
            "C:/Users/x.yaml",
            "c:relative.yaml",
        ],
    ),
    (
        "path-prefix",
        &[
            ".github/",
            "wayloop.toml",
            "scripts/",
            ".agents/skills/",
            "crates/wayloop-core/src/lib.rs",
        ],
        &[
            "",
            "/",
            "/.github/",
            "a//b",
            "../x",
            "scripts/../x",
            "./scripts/",
            ".github\\",
            "scripts//",
            "C:/x/",
        ],
    ),
    (
        "date",
        &[
            "2026-11-20",
            "2024-02-29",
            "2000-02-29",
            "2026-01-31",
            "2026-12-31",
            "2025-02-28",
        ],
        &[
            "2026-04-31",
            "2026-11-20T00:00:00Z",
            "2025-02-29",
            "1900-02-29",
            "2026-13-01",
            "2026-1-01",
            "26-11-20",
            "2026-11-00",
        ],
    ),
    (
        "utc-date-time",
        &["2026-11-20T08:30:00Z", "2026-11-20T23:59:59.123456789Z"],
        &[
            "2026-11-20T08:30:00+01:00",
            "2026-11-20t08:30:00z",
            "2026-11-20T24:00:00Z",
            "2026-11-20T08:60:00Z",
            "2026-11-20T08:30:60Z",
            "2026-11-20T08:30Z",
            "2026-11-20T08:30:00.Z",
            "2026-11-20T08:30:00.1234567890Z",
            "2026-02-30T08:30:00Z",
        ],
    ),
    (
        "language-tag",
        &[
            "en",
            "it",
            "IT",
            "en-GB",
            "zh-Hant-TW",
            "es-419",
            "de-CH-1901",
            "sl-rozaj-biske",
            "ast",
        ],
        &[
            "",
            "e",
            "english",
            "en_GB",
            "en-",
            "-en",
            "en--GB",
            "en-GB-x",
            "en-abcdefghi",
            "i-klingon",
            "en-1a",
            "en-abc",
            "en-ab.de",
        ],
    ),
    (
        "capability",
        &[
            "a",
            "time-entries",
            "csv-log",
            "rfc8785-canonical-json",
            "0",
        ],
        &[
            "",
            "-",
            "Time-entries",
            "time entries",
            "time_entries",
            "time--entries",
            "-time",
            "time-",
            "citt\u{e0}",
        ],
    ),
    (
        "policy-name",
        &["feat", "a", "area-2", "x-", "a--b", "breaking-change"],
        &[
            "",
            "-",
            "2fa",
            "Feat",
            "feat ",
            "fe_at",
            "feat/x",
            "-feat",
            "f\u{e9}at",
        ],
    ),
    (
        "tracker-handle",
        &["@a", "@example-owner", "@a1-b2-c3"],
        &[
            "a",
            "@",
            "@-a",
            "@a-",
            "@a--b",
            "@a_b",
            "@a.b",
            "example",
            "@A1-b2-c3",
            "@Example",
        ],
    ),
    (
        "brief-id",
        &["BRIEF-0001", "BRIEF-9999", "BRIEF-10000", "BRIEF-0000"],
        &[
            "BRIEF-1",
            "BRIEF-00001",
            "BRIEF-01000a",
            "brief-0001",
            "TASK-0001",
            "BRIEF0001",
            "BRIEF-",
        ],
    ),
    ("council-id", &["COUNCIL-0001"], &["COUNCIL-001"]),
    (
        "brief-or-council-id",
        &["BRIEF-0001", "COUNCIL-0001", "COUNCIL-10000"],
        &[
            "GATE-0001",
            "BRIEF-1",
            "council-0001",
            "BRIEFCOUNCIL-0001",
            "COUNCIL-",
        ],
    ),
    ("gate-id", &["GATE-0001"], &["GATE-1"]),
    ("epic-id", &["EPIC-0003"], &["EPIC-03"]),
    ("story-id", &["STORY-0042"], &["STORY-42"]),
    (
        "spec-id",
        &["SPEC-0003", "SPEC-12345"],
        &["SPEC-012345", "SPEC-3"],
    ),
    ("change-id", &["CHANGE-0012"], &["CHANGE-12"]),
    (
        "task-id",
        &["TASK-0107", "TASK-10000"],
        &["TASK-107", "TASK-00107", "TASK-0107 "],
    ),
    (
        "milestone-id",
        &["M0", "M2", "M12"],
        &["M", "M02", "m2", "Milestone 2", "M-2"],
    ),
    (
        "handover-id",
        &["HANDOVER-12-3", "HANDOVER-1-1"],
        &[
            "HANDOVER-0-1",
            "HANDOVER-12-0",
            "HANDOVER-012-3",
            "HANDOVER-12",
            "handover-12-3",
        ],
    ),
    (
        "requirement-id",
        &["R1", "R12"],
        &["R0", "R01", "r1", "R", "AC1", "R1a"],
    ),
    (
        "criterion-id",
        &["AC1", "AC30"],
        &["AC0", "A1", "R1", "ac1"],
    ),
    ("decision-id", &["D1", "D3"], &["D0", "d3", "D"]),
    ("question-id", &["Q1", "Q20"], &["Q0", "QQ1"]),
    (
        "json-pointer",
        &["", "/", "//", "/a~0b~1c", "/~01", "/documents/0/lines"],
        &["a", "#/a", "/~", "/~2", "~0", "a/b"],
    ),
];

#[test]
fn examples_of_each_format() {
    for (name, valid, invalid) in FORMAT_EXAMPLES {
        let schema = json!({"type": "string", "format": name});
        for text in valid {
            assert_eq!(check(&schema, &json!(text)), [], "{name}: {text}");
        }
        for text in invalid {
            let errors = check(&schema, &json!(text));
            assert_eq!(
                found(&errors),
                [(String::new(), Reason::Syntax)],
                "{name}: {text}"
            );
        }
    }
}

#[test]
fn fixes_of_formats() {
    let cases = [
        ("task-id", "TASK-107", Some("TASK-0107")),
        ("task-id", "TASK-00107", Some("TASK-0107")),
        ("task-id", "task 107", Some("TASK-0107")),
        ("task-id", "TASK_0107", Some("TASK-0107")),
        ("task-id", "TASK-010000", Some("TASK-10000")),
        ("task-id", "STORY-0107", None),
        ("task-id", "TASK-", None),
        ("brief-or-council-id", "brief-7", Some("BRIEF-0007")),
        ("brief-or-council-id", "Council 12", Some("COUNCIL-0012")),
        ("brief-or-council-id", "TASK-0001", None),
        ("milestone-id", "Milestone 2", Some("M2")),
        ("milestone-id", "m2", Some("M2")),
        ("milestone-id", "M02", Some("M2")),
        ("milestone-id", "M00", Some("M0")),
        ("milestone-id", "Mx", None),
        ("requirement-id", "r2", Some("R2")),
        ("requirement-id", "R02", Some("R2")),
        ("requirement-id", "R 2", Some("R2")),
        ("requirement-id", "R0", None),
        ("criterion-id", "ac3", Some("AC3")),
        ("item-id", "c3", Some("C3")),
        ("item-id", "C03", Some("C3")),
        ("item-id", "C-3", Some("C3")),
        ("item-id", "C 3", Some("C3")),
        ("item-id", "C0", None),
        ("item-id", "C04294967296", None),
        ("requirement-ref", "0002/r70", Some("0002/R70")),
        ("requirement-ref", "SPEC-0002/R70/ac3", Some("0002/R70/AC3")),
        ("requirement-ref", "2/R070", Some("0002/R70")),
        ("requirement-ref", "0002/R0", None),
        ("requirement-ref", "0002/R70/", None),
        ("requirement-ref", "0002/X70", None),
        // A coverage unit takes the fix of a requirement reference, with its three parts only.
        ("coverage-unit", "0009/r6/ac3", Some("0009/R6/AC3")),
        ("coverage-unit", "SPEC-9/R06/AC3", Some("0009/R6/AC3")),
        ("coverage-unit", "0009/r6", None),
        ("coverage-unit", "0009/R6/AC0", None),
        ("item-id", "D3", None),
        ("handover-id", "handover-012-3", Some("HANDOVER-12-3")),
        ("handover-id", "HANDOVER-12", None),
        (
            "project-path",
            "plan\\briefs\\a.yaml",
            Some("plan/briefs/a.yaml"),
        ),
        ("project-path", "a//b/./c/", Some("a/b/c")),
        ("project-path", "./a", Some("a")),
        ("project-path", "/etc/passwd", None),
        ("project-path", "\\etc", None),
        ("project-path", "../a.yaml", None),
        ("project-path", "C:/a.yaml", None),
        ("path-prefix", ".github\\", Some(".github/")),
        ("path-prefix", "a//b", Some("a/b")),
        ("path-prefix", "./scripts//", Some("scripts/")),
        ("path-prefix", "/.github/", None),
        ("path-prefix", "../x", None),
        ("capability", "Time Entries", Some("time-entries")),
        ("capability", "time_entries", Some("time-entries")),
        ("capability", " time -- entries ", Some("time-entries")),
        ("capability", "--", None),
        ("capability", "citt\u{e0}", None),
        ("policy-name", "Feat", Some("feat")),
        ("policy-name", "fe_at", None),
        ("policy-name", "2fa", None),
        ("tracker-handle", "example", Some("@example")),
        ("tracker-handle", "@@example", None),
        ("tracker-handle", "@Example-Owner", Some("@example-owner")),
        ("tracker-handle", "Example", Some("@example")),
        ("artifact-id", "task 107", Some("TASK-0107")),
        ("artifact-id", "m02", Some("M2")),
        ("artifact-id", "RULING-0001", None),
        ("subject-id", "spec-3", Some("SPEC-0003")),
        ("project-name", "Way Loop", Some("way-loop")),
        ("language-tag", "en_GB", Some("en-GB")),
        ("language-tag", "english", None),
        ("date", "2026-11-20T08:00:00Z", None),
        ("utc-date-time", "2026-11-20 08:00:00Z", None),
    ];
    for (name, text, fix) in cases {
        let schema = json!({"type": "string", "format": name});
        let errors = check(&schema, &json!(text));
        let error = only(&errors);
        assert_eq!(error.reason(), Reason::Syntax, "{name}: {text}");
        assert_eq!(
            error.fix(),
            fix.map(|f| json!(f)).as_ref(),
            "{name}: {text}"
        );
    }
}

/// A name of the policy is bounded by `maxLength`, which its schema takes from the format, so a
/// name one character too long gets one error of length; and no fix is longer than the bound
/// (#267, decided by the maintainer on 2026-11-25).
#[test]
fn a_policy_name_is_bounded_and_its_fix_never_exceeds_the_bound() {
    let max = wayloop_schemas::POLICY_NAME_MAX_CHARS;
    let schema =
        wayloop_schemas::contract::rules::formatted(wayloop_schemas::Format::PolicyName, "A name.")
            .to_value();
    assert_eq!(schema["maxLength"], json!(max));
    assert_eq!(check(&schema, &json!("a".repeat(max))).len(), 0);
    let long = check(&schema, &json!("a".repeat(max + 1)));
    assert_eq!(only(&long).reason(), Reason::Length);
    // Too long and out of the form: the length alone, so no fix of the form is offered that
    // would still be too long (#364, decided by the maintainer on 2026-11-28).
    let both = check(&schema, &json!("A".repeat(max + 1)));
    assert_eq!(only(&both).reason(), Reason::Length);
    assert_eq!(only(&both).fix(), None);
    let short = check(&schema, &json!(format!("F{}", "a".repeat(max - 1))));
    assert_eq!(
        only(&short).fix(),
        Some(&json!(format!("f{}", "a".repeat(max - 1))))
    );
}

// One pass, document order -----------------------------------------------------------------

#[test]
fn three_independent_faults_give_three_errors_in_document_order() {
    let document = json!({
        "kind": "brief",
        "title": "",
        "status": "open",
        "problem": "Recording time breaks the flow.",
        "goals": ["One", 2],
    });
    let errors = check(&brief(), &document);
    assert_eq!(
        found(&errors),
        [
            ("/goals/1".to_owned(), Reason::Type),
            ("/status".to_owned(), Reason::Enum),
            ("/title".to_owned(), Reason::Length),
        ]
    );
}

#[test]
fn errors_of_a_value_come_before_the_errors_inside_it() {
    let schema = json!({
        "type": "array",
        "maxItems": 1,
        "items": {"type": "string"}
    });
    let errors = check(&schema, &json!([1, "a", true]));
    assert_eq!(
        found(&errors),
        [
            (String::new(), Reason::Length),
            ("/0".to_owned(), Reason::Type),
            ("/2".to_owned(), Reason::Type),
        ]
    );
}

#[test]
fn absent_fields_follow_the_present_ones_of_their_object() {
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["z", "a"],
        "properties": {
            "a": {"type": "string"},
            "m": {
                "type": "object",
                "additionalProperties": false,
                "required": ["inner"],
                "properties": {"inner": {"type": "string"}}
            },
            "z": {"type": "string"}
        }
    });
    let errors = check(&schema, &json!({"m": {}, "b": 1}));
    assert_eq!(
        found(&errors),
        [
            ("/b".to_owned(), Reason::UnknownField),
            ("/m/inner".to_owned(), Reason::Missing),
            ("/z".to_owned(), Reason::Missing),
            ("/a".to_owned(), Reason::Missing),
        ]
    );
}

#[test]
fn pointers_escape_keys_as_rfc_6901_says() {
    let schema = json!({"type": "object", "additionalProperties": false, "properties": {}});
    let errors = check(&schema, &json!({"a/b~c": 1}));
    assert_eq!(only(&errors).pointer(), &at("/a~1b~0c"));
}

#[test]
fn a_ref_to_a_def_of_the_same_file_is_followed() {
    let schema = json!({
        "$defs": {
            "task": {"type": "string", "format": "task-id"},
            "tasks": {"type": "array", "items": {"$ref": "#/$defs/task", "description": "A task"}}
        },
        "type": "object",
        "additionalProperties": false,
        "properties": {"depends_on": {"$ref": "#/$defs/tasks"}}
    });
    assert_eq!(check(&schema, &json!({"depends_on": ["TASK-0001"]})), []);
    let errors = check(&schema, &json!({"depends_on": ["TASK-0001", "TASK-1"]}));
    assert_eq!(
        found(&errors),
        [("/depends_on/1".to_owned(), Reason::Syntax)]
    );
}

#[test]
fn an_open_object_checks_its_declared_members_and_accepts_the_others() {
    // Output snapshots are open (ADR 0009 C5, amended on 2026-11-20; ADR 0030 G2).
    let open = json!({
        "type": "object",
        "required": ["a"],
        "properties": {"a": {"type": "string"}, "b": {"type": "integer"}}
    });
    assert_eq!(check(&open, &json!({"a": "x", "unknown": [1]})), []);
    assert_eq!(
        found(&check(&open, &json!({"b": "x", "unknown": 1}))),
        [
            ("/b".to_owned(), Reason::Type),
            ("/a".to_owned(), Reason::Missing)
        ]
    );
}

#[test]
fn a_map_checks_every_member_by_its_name_and_its_value() {
    // #307: `additionalProperties` as a schema and `propertyNames`, as the `lines` of
    // `validate` use them; a declared member is checked by its own schema, not the map's.
    let map = json!({
        "type": "object",
        "properties": {"own": {"type": "string"}},
        "propertyNames": {"type": "string", "format": "json-pointer"},
        "additionalProperties": {"type": "integer", "minimum": 1},
    });
    assert_eq!(check(&map, &json!({"/a": 1, "": 2, "/b": null})), []);
    let errors = check(&map, &json!({"/a": 0, "x": 1, "y": "z", "own": "t"}));
    assert_eq!(
        found(&errors),
        [
            ("/~1a".to_owned(), Reason::Range),
            ("/own".to_owned(), Reason::Syntax),
            ("/x".to_owned(), Reason::Syntax),
            ("/y".to_owned(), Reason::Syntax),
            ("/y".to_owned(), Reason::Type),
        ]
    );
    let name = errors
        .iter()
        .find(|e| e.reason() == Reason::Syntax)
        .unwrap();
    assert_eq!(
        name.message(),
        "The name of the member is not in the form of the format `json-pointer`."
    );
    let short = json!({"type": "object", "propertyNames": {"type": "string", "minLength": 2, "maxLength": 3}});
    let messages: Vec<String> = check(&short, &json!({"a": 1, "abcd": 2, "abc": 3}))
        .iter()
        .map(|e| e.message().to_owned())
        .collect();
    assert_eq!(
        messages,
        [
            "The name of the member has 1 characters; at least 2 are required.",
            "The name of the member has 4 characters; at most 3 are accepted.",
        ]
    );
    // A value is checked as a value even beside a name check.
    let text = json!({"type": "object", "additionalProperties": {"type": "string", "format": "json-pointer"}});
    assert_eq!(
        check(&text, &json!({"k": "v"}))[0].message(),
        "The text is not in the form of the format `json-pointer`."
    );
}

#[test]
fn the_keywords_of_a_map_take_a_schema() {
    for (schema, pointer) in [
        (json!({"additionalProperties": 1}), "/additionalProperties"),
        (json!({"propertyNames": false}), "/propertyNames"),
        (
            json!({"propertyNames": {"type": "integer"}}),
            "/propertyNames",
        ),
        (
            json!({"propertyNames": {"format": "json-pointer"}}),
            "/propertyNames",
        ),
        (
            json!({"propertyNames": {"type": "string", "enum": ["a"]}}),
            "/propertyNames",
        ),
        (
            json!({"$defs": {"N": {"type": "integer"}}, "propertyNames": {"$ref": "#/$defs/N"}}),
            "/propertyNames",
        ),
    ] {
        let error = refused(&schema);
        assert!(error.to_string().contains(pointer), "{error}");
    }
}

#[test]
fn the_schemas_of_a_map_count_in_the_depth_of_the_schema() {
    let mut nested = json!({"type": "string"});
    for _ in 0..=MAX_DEPTH {
        nested = json!({"type": "object", "propertyNames": nested});
    }
    assert!(matches!(refused(&nested), LoadError::TooDeep { .. }));
    let mut nested = json!({"type": "string"});
    for _ in 0..=MAX_DEPTH {
        nested = json!({"type": "object", "additionalProperties": nested});
    }
    assert!(matches!(refused(&nested), LoadError::TooDeep { .. }));
}

#[test]
fn an_object_without_properties_is_open_and_a_closed_empty_one_takes_no_key() {
    assert_eq!(check(&json!({"type": "object"}), &json!({"any": 1})), []);
    let closed = json!({"type": "object", "additionalProperties": false});
    let errors = check(&closed, &json!({"any": 1}));
    assert_eq!(found(&errors), [("/any".to_owned(), Reason::UnknownField)]);
}

// Schemas outside the subset are refused when loaded ----------------------------------------

fn refused(schema: &Value) -> LoadError {
    match Schema::load(schema) {
        Ok(_) => panic!("accepted: {schema}"),
        Err(error) => error,
    }
}

#[test]
fn a_keyword_outside_the_subset_is_refused_with_its_place() {
    for keyword in [
        "pattern",
        "anyOf",
        "oneOf",
        "not",
        "else",
        "patternProperties",
        "exclusiveMinimum",
        "uniqueItems",
        "default",
        "unevaluatedProperties",
        "dependentRequired",
        "$anchor",
    ] {
        let schema = json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {"a": {"type": "string", keyword: "x"}}
        });
        assert_eq!(
            refused(&schema),
            LoadError::Unsupported {
                pointer: at("/properties/a"),
                keyword: keyword.to_owned()
            },
            "{keyword}"
        );
    }
}

#[test]
fn keywords_of_a_condition_are_limited() {
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {"a": {"type": "string"}, "b": {"type": "string"}},
        "if": {"properties": {"a": {"minLength": 2}}},
        "then": {"required": ["b"]}
    });
    assert_eq!(
        refused(&schema),
        LoadError::Unsupported {
            pointer: at("/if/properties/a"),
            keyword: "minLength".to_owned()
        }
    );
    let then_with_properties = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {"a": {"type": "string"}},
        "if": {"required": ["a"]},
        "then": {"properties": {"a": {"const": "x"}}}
    });
    assert_eq!(
        refused(&then_with_properties),
        LoadError::Unsupported {
            pointer: at("/then"),
            keyword: "properties".to_owned()
        }
    );
    let all_of_with_type = json!({"allOf": [{"type": "string"}]});
    assert_eq!(
        refused(&all_of_with_type),
        LoadError::Unsupported {
            pointer: at("/allOf/0"),
            keyword: "type".to_owned()
        }
    );
    let contains_outside = json!({"type": "array", "contains": {"const": 1}});
    assert_eq!(
        refused(&contains_outside),
        LoadError::Unsupported {
            pointer: Pointer::root(),
            keyword: "contains".to_owned()
        }
    );
}

fn invalid(schema: &Value) -> Pointer {
    match refused(schema) {
        LoadError::Invalid { pointer, .. } => pointer,
        other => panic!("{other:?} for {schema}"),
    }
}

#[test]
fn malformed_values_of_keywords_are_refused_with_their_place() {
    let cases = [
        (json!({"type": "number"}), "/type"),
        (json!({"type": "null"}), "/type"),
        (json!({"type": ["string", "null"]}), "/type"),
        (
            json!({"$schema": "http://json-schema.org/draft-07/schema#"}),
            "/$schema",
        ),
        (
            json!({"$id": "x", "type": "object", "properties": {"a": {"$id": "y"}}, "additionalProperties": false}),
            "/properties/a/$id",
        ),
        (
            json!({"type": "object", "additionalProperties": true}),
            "/additionalProperties",
        ),
        (
            json!({"type": "object", "additionalProperties": false, "properties": {}, "required": ["a"]}),
            "/required/0",
        ),
        (
            json!({"type": "object", "additionalProperties": false, "properties": {"a": {}}, "required": ["a", "a"]}),
            "/required/1",
        ),
        (
            json!({"type": "object", "additionalProperties": false, "properties": {"a": {}}, "required": "a"}),
            "/required",
        ),
        (json!({"enum": []}), "/enum"),
        (json!({"enum": [{"a": 1}]}), "/enum/0"),
        (json!({"enum": [1.5]}), "/enum/0"),
        (json!({"const": [1]}), "/const"),
        (json!({"type": "string", "minLength": -1}), "/minLength"),
        (json!({"type": "string", "maxLength": 1.5}), "/maxLength"),
        (
            json!({"type": "string", "minLength": 3, "maxLength": 2}),
            "/maxLength",
        ),
        (
            json!({"type": "array", "minItems": 2, "maxItems": 1}),
            "/maxItems",
        ),
        (json!({"minimum": 1}), "/minimum"),
        (json!({"type": "integer", "minimum": 0.5}), "/minimum"),
        (
            json!({"type": "integer", "minimum": 2, "maximum": 1}),
            "/maximum",
        ),
        (json!({"type": "string", "format": "email"}), "/format"),
        (json!({"type": "array", "items": [{}]}), "/items"),
        (json!({"if": {"required": []}}), ""),
        (json!({"then": {"required": []}}), ""),
        (
            json!({"type": "object", "additionalProperties": false, "properties": {"a": {}}, "if": {"required": ["a"]}, "then": {"required": ["b"]}}),
            "/then/required/0",
        ),
        (
            json!({"type": "object", "additionalProperties": false, "properties": {"a": {}}, "if": {"properties": {"b": {"const": 1}}}, "then": {"required": ["a"]}}),
            "/if/properties/b",
        ),
        (json!({"allOf": []}), "/allOf"),
        (json!({"$ref": "#/$defs/none"}), "/$ref"),
        (
            json!({"$ref": "other.json#/$defs/a", "$defs": {"a": {}}}),
            "/$ref",
        ),
        // Escaped and empty names are refused, never matched as written: `a~1b` means `a/b`.
        (
            json!({"$ref": "#/$defs/a~1b", "$defs": {"a~1b": {}}}),
            "/$ref",
        ),
        (json!({"$ref": "#/$defs/", "$defs": {"": {}}}), "/$ref"),
        // A percent-encoded name is refused too, never decoded or matched as written.
        (
            json!({"$ref": "#/$defs/a%20b", "$defs": {"a%20b": {}}}),
            "/$ref",
        ),
        (
            json!({"$ref": "#/$defs/a", "type": "string", "$defs": {"a": {}}}),
            "",
        ),
        (
            json!({"$ref": "#/$defs/a", "$defs": {"a": {"$ref": "#/$defs/b"}, "b": {}}}),
            "/$defs/a",
        ),
        (json!({"$defs": {"a": 1}}), "/$defs/a"),
        (
            json!({"type": "object", "additionalProperties": false, "properties": {"a": {"$defs": {}}}}),
            "/properties/a/$defs",
        ),
        (json!("not a schema"), ""),
        (json!(true), ""),
    ];
    for (schema, pointer) in cases {
        assert_eq!(invalid(&schema), at(pointer), "{schema}");
    }
}

#[test]
fn a_recursive_reference_is_refused() {
    let schema = json!({
        "$defs": {
            "node": {
                "type": "object",
                "additionalProperties": false,
                "properties": {"children": {"type": "array", "items": {"$ref": "#/$defs/node"}}}
            }
        },
        "$ref": "#/$defs/node"
    });
    assert!(matches!(refused(&schema), LoadError::Recursive { .. }));
}

/// A schema of `levels` nested arrays, each counting one level of depth.
fn nested(levels: usize) -> Value {
    let mut schema = json!({"type": "string"});
    for _ in 0..levels {
        schema = json!({"type": "array", "items": schema});
    }
    schema
}

#[test]
fn a_schema_deeper_than_the_bound_is_refused() {
    assert!(Schema::load(&nested(MAX_DEPTH)).is_ok());
    assert!(matches!(
        refused(&nested(MAX_DEPTH + 1)),
        LoadError::TooDeep { .. }
    ));
    // Depth counts through references, so that the bound holds for the expanded schema.
    let mut defs = serde_json::Map::new();
    defs.insert("d0".to_owned(), json!({"type": "string"}));
    for i in 1..=MAX_DEPTH {
        defs.insert(
            format!("d{i}"),
            json!({"type": "array", "items": {"$ref": format!("#/$defs/d{}", i - 1)}}),
        );
    }
    let schema = json!({"$defs": defs, "$ref": format!("#/$defs/d{MAX_DEPTH}")});
    assert!(matches!(refused(&schema), LoadError::TooDeep { .. }));
}

#[test]
fn a_document_deeper_than_the_schema_is_not_walked() {
    // The interpreter descends only where the schema does, so a deep document costs nothing.
    let mut deep = json!("leaf");
    for _ in 0..1_000 {
        deep = json!([deep]);
    }
    assert_eq!(check(&json!({"type": "array"}), &deep), []);
}

#[test]
fn load_errors_name_their_place_for_a_person() {
    let error = refused(&json!({"pattern": "x"}));
    assert_eq!(
        error.to_string(),
        "the keyword `pattern` at the root of the schema is outside the subset of the interpreter"
    );
    let error = refused(&json!({"type": "object", "additionalProperties": true}));
    assert!(
        error.to_string().starts_with("at /additionalProperties: "),
        "{error}"
    );
}

// Property tests -----------------------------------------------------------------------------

/// A schema with one slot for each independent fault, and a document that fills them all.
fn faults_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["kind", "name"],
        "properties": {
            "count": {"type": "integer", "minimum": 0, "maximum": 9},
            "kind": {"const": "brief"},
            "mode": {"enum": ["plain", "special"]},
            "name": {"type": "string", "minLength": 1, "maxLength": 10},
            "nested": {
                "type": "object",
                "additionalProperties": false,
                "properties": {"flag": {"type": "boolean"}}
            },
            "owner": {"type": "string", "format": "tracker-handle"},
            "reason": {"type": "string"},
            "status": {"enum": ["draft", "done"]},
            "tags": {"type": "array", "minItems": 1, "items": {"type": "string"}}
        },
        "allOf": [{
            "if": {"properties": {"mode": {"const": "special"}}, "required": ["mode"]},
            "then": {"required": ["reason"]}
        }]
    })
}

fn faults_document() -> Value {
    json!({
        "count": 3,
        "kind": "brief",
        "mode": "plain",
        "name": "ok",
        "nested": {"flag": true},
        "owner": "@someone",
        "status": "draft",
        "tags": ["a"]
    })
}

proptest! {
    /// ADR 0009 C3: n independent faults give n errors, every one with its pointer, in
    /// document order, in one pass; the oracle agrees on the verdict.
    #[test]
    fn n_independent_faults_give_n_errors_in_document_order(
        faults in proptest::collection::vec(any::<bool>(), 9),
        count in 10_i64..1_000_000,
        name_length in 11_usize..40,
        extra in "zz_[a-z]{1,8}",
    ) {
        let mut document = faults_document();
        // The expected errors, in document order: present keys in key order, then the absent.
        let mut expected: Vec<(String, Reason)> = Vec::new();
        if faults[0] { document["count"] = json!(count); expected.push(("/count".into(), Reason::Range)); }
        if faults[1] { document["name"] = json!("n".repeat(name_length)); expected.push(("/name".into(), Reason::Length)); }
        if faults[2] { document["nested"]["flag"] = json!("yes"); expected.push(("/nested/flag".into(), Reason::Type)); }
        if faults[3] { document["owner"] = json!("someone else"); expected.push(("/owner".into(), Reason::Syntax)); }
        if faults[4] { document["status"] = json!("open"); expected.push(("/status".into(), Reason::Enum)); }
        if faults[5] { document["tags"] = json!([]); expected.push(("/tags".into(), Reason::Length)); }
        if faults[6] { document[extra.as_str()] = json!(1); expected.push((format!("/{extra}"), Reason::UnknownField)); }
        if faults[7] { document.as_object_mut().unwrap().remove("kind"); expected.push(("/kind".into(), Reason::Missing)); }
        if faults[8] { document["mode"] = json!("special"); expected.push(("/reason".into(), Reason::Requires)); }
        let errors = check(&faults_schema(), &document);
        prop_assert_eq!(errors.len(), faults.iter().filter(|f| **f).count());
        prop_assert_eq!(found(&errors), expected);
        prop_assert!(errors.iter().all(|e| *e.code() == CODE));
    }

    /// ADR 0009 C2: setting optional members to null never adds an error, wherever the
    /// faults are.
    #[test]
    fn nulling_optional_members_adds_no_error(
        nulled in proptest::collection::vec(any::<bool>(), 7),
        faulty in any::<bool>(),
    ) {
        let mut document = faults_document();
        if faulty {
            document["status"] = json!("open");
        }
        let before = found(&check(&faults_schema(), &document));
        let optional = ["count", "mode", "nested", "owner", "reason", "status", "tags"];
        for (name, null) in optional.iter().zip(&nulled) {
            if *null {
                document[*name] = Value::Null;
            }
        }
        let after = found(&check(&faults_schema(), &document));
        prop_assert!(after.iter().all(|e| before.contains(e)), "{:?} then {:?}", before, after);
    }

    /// Every named format agrees with the check of the oracle, and a fix, when given, is a
    /// value the format accepts.
    #[test]
    fn formats_agree_with_the_oracle_and_fixes_are_accepted(
        format in proptest::sample::select(formats()),
        text in prop_oneof![
            "[A-Za-z]{0,9}[ _-]?[0-9]{0,6}(-[0-9]{1,3})?",
            "@?[A-Za-z0-9-]{0,42}",
            "[0-9]{4}-[0-9]{2}-[0-9]{2}(T[0-9]{2}:[0-9]{2}:[0-9]{2}(\\.[0-9]{1,10})?[Zz]?)?",
            "[a-zA-Z]{1,4}([-_][a-zA-Z0-9]{1,9}){0,3}",
            "([A-Za-z]:)?[/\\\\]?([a-z.]{0,4}[/\\\\]){0,3}[a-z.]{0,5}",
            "(BRIEF|COUNCIL|GATE|EPIC|STORY|SPEC|CHANGE|TASK|HANDOVER|M|R|AC|D|Q)[-_ ]?[0-9]{0,6}(-[0-9]{0,3})?",
            "#?(/([a-z~]|~[0-2]){0,3}){0,3}",
        ],
    ) {
        let schema = json!({"type": "string", "format": format});
        let errors = check(&schema, &json!(text));
        if let [error] = errors.as_slice() {
            prop_assert_eq!(error.reason(), Reason::Syntax);
            if let Some(fix) = error.fix() {
                prop_assert_ne!(fix, &json!(text));
                prop_assert_eq!(check(&schema, fix), Vec::<Error>::new());
            }
        } else {
            prop_assert!(errors.is_empty());
        }
    }
}

// Messages, boundaries and the places of load errors ------------------------------------------

#[test]
fn messages_name_the_types_and_the_values_for_a_person() {
    let cases = [
        (
            "string",
            json!(1.5),
            "Expected string, found a number with a fraction.",
        ),
        ("integer", json!("x"), "Expected integer, found a string."),
        ("string", json!(3), "Expected string, found an integer."),
        ("boolean", json!([]), "Expected boolean, found an array."),
        ("array", json!({}), "Expected array, found an object."),
        ("object", json!(true), "Expected object, found a boolean."),
        ("string", Value::Null, "Expected string, found null."),
    ];
    for (name, value, message) in cases {
        let errors = check(&json!({"type": name}), &value);
        assert_eq!(only(&errors).message(), message);
    }
    let errors = check(&json!({"enum": ["a", "b"]}), &json!("c"));
    assert_eq!(
        only(&errors).message(),
        "The value must be one of \"a\", \"b\"."
    );
    let errors = check(&json!({"const": "a"}), &json!("c"));
    assert_eq!(only(&errors).message(), "The value must be \"a\".");
}

#[test]
fn bounds_are_inclusive() {
    let text = json!({"type": "string", "minLength": 2, "maxLength": 2});
    assert_eq!(check(&text, &json!("ab")), []);
    let list = json!({"type": "array", "minItems": 2, "maxItems": 2});
    assert_eq!(check(&list, &json!([1, 2])), []);
    assert_eq!(
        found(&check(&list, &json!([1]))),
        [(String::new(), Reason::Length)]
    );
}

#[test]
fn load_errors_point_to_the_place_of_the_fault() {
    let mut beyond = String::new();
    for _ in 0..=MAX_DEPTH {
        beyond.push_str("/items");
    }
    assert_eq!(
        refused(&nested(MAX_DEPTH + 1)),
        LoadError::TooDeep {
            pointer: at(&beyond)
        }
    );
    let recursive = json!({
        "$defs": {"node": {"type": "array", "items": {"$ref": "#/$defs/node"}}},
        "$ref": "#/$defs/node"
    });
    assert_eq!(
        refused(&recursive),
        LoadError::Recursive {
            pointer: at("/$defs/node")
        }
    );
}

/// A condition `levels` levels of `properties` deep, testing the member `a` at each.
fn nested_condition(levels: usize) -> Value {
    let mut condition = json!({"const": 1});
    for _ in 0..levels {
        condition = json!({"properties": {"a": condition}});
    }
    condition
}

/// An object with the member `a`, required when the condition of `levels` levels holds.
fn conditional(levels: usize) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {"a": {}},
        "if": {"properties": {"a": nested_condition(levels)}},
        "then": {"required": ["a"]}
    })
}

#[test]
fn the_depth_of_a_condition_counts_toward_the_bound() {
    // `if` is at depth 1, its member `a` at 2, the innermost condition at 2 + levels.
    let deepest = MAX_DEPTH - 2;
    assert!(Schema::load(&conditional(deepest)).is_ok());
    assert!(matches!(
        refused(&conditional(deepest + 1)),
        LoadError::TooDeep { .. }
    ));
    // Through a reference, one more level: the definition at 1, `if` at 2, `a` at 3.
    let by_ref = |levels: usize| json!({"$defs": {"c": conditional(levels)}, "$ref": "#/$defs/c"});
    assert!(Schema::load(&by_ref(deepest - 1)).is_ok());
    assert!(matches!(
        refused(&by_ref(deepest)),
        LoadError::TooDeep { .. }
    ));
}

/// Definitions `d0` (a string) to `dn`, each an array of the one before.
fn chain(n: usize) -> serde_json::Map<String, Value> {
    let mut defs = serde_json::Map::new();
    defs.insert("d0".to_owned(), json!({"type": "string"}));
    for i in 1..=n {
        defs.insert(
            format!("d{i}"),
            json!({"type": "array", "items": {"$ref": format!("#/$defs/d{}", i - 1)}}),
        );
    }
    defs
}

#[test]
fn the_bound_holds_exactly_through_references() {
    // An array of `d15`: `d15` at 2, `d0` at 2 + 2 * 15 = 32.
    let at_bound = json!({"$defs": chain(15), "type": "array", "items": {"$ref": "#/$defs/d15"}});
    assert!(Schema::load(&at_bound).is_ok());
    // `d16` at 1, `d0` at 1 + 2 * 16 = 33.
    let beyond = json!({"$defs": chain(16), "$ref": "#/$defs/d16"});
    assert!(matches!(refused(&beyond), LoadError::TooDeep { .. }));
}

#[test]
fn a_definition_measured_once_is_bounded_where_it_is_used_again() {
    // `a` uses `d5` near the root; `z` uses it again under `levels` arrays: the reference at
    // 1 + levels, `d5` at 2 + levels, `d0` at 12 + levels.
    let schema = |levels: usize| {
        let mut deep = json!({"$ref": "#/$defs/d5"});
        for _ in 0..levels {
            deep = json!({"type": "array", "items": deep});
        }
        json!({
            "$defs": chain(5),
            "type": "object",
            "additionalProperties": false,
            "properties": {"a": {"$ref": "#/$defs/d5"}, "z": deep}
        })
    };
    assert!(Schema::load(&schema(MAX_DEPTH - 12)).is_ok());
    assert!(matches!(
        refused(&schema(MAX_DEPTH - 11)),
        LoadError::TooDeep { .. }
    ));
}

/// The errors of `document` against `schema`, kept and counted, and the bytes of the pointers
/// the checker wrote.
fn checked_with_work(schema: &Value, document: &Value) -> (KeptErrors, usize) {
    let loaded = Schema::load(schema).unwrap();
    let scope = super::Scope::default();
    let mut checker = super::check::Checker::new(&loaded.compiled, CODE, &scope);
    let mut pointer = Pointer::root();
    checker.check(loaded.compiled.root, document, &mut pointer);
    assert_eq!(
        pointer,
        Pointer::root(),
        "the pointer is given back as it was"
    );
    (checker.errors, checker.written)
}

#[test]
fn a_long_key_above_many_checked_values_is_written_once() {
    // #420, review: the checker walks one pointer and copies it only for an error, so a key of
    // 1 MiB above 16,000 checked values, or above 4,000 checked members, costs its bytes once,
    // not once per value.
    let key = "k".repeat(1 << 20);
    let schema = json!({
        "type": "object",
        "additionalProperties": {
            "type": "array",
            "items": {"type": "object", "additionalProperties": {"type": "integer"}}
        }
    });
    let members: serde_json::Map<String, Value> =
        (0..4_000).map(|i| (format!("m{i}"), json!(0))).collect();
    let mut items = vec![json!({}); 16_000];
    items[0] = Value::Object(members);
    let document = json!({ key.clone(): items });
    let (errors, written) = checked_with_work(&schema, &document);
    assert_eq!(errors.kept(), []);
    let indices: usize = (0..16_000).map(|i: usize| 1 + i.to_string().len()).sum();
    let names: usize = (0..4_000).map(|i: usize| 2 + i.to_string().len()).sum();
    assert_eq!(written, 1 + key.len() + indices + names);
    // One error copies the pointer once, for the error alone.
    items = vec![json!({}); 16_000];
    items[9] = json!({"m": "x"});
    let document = json!({ key.clone(): items });
    let (errors, written) = checked_with_work(&schema, &document);
    let pointer = format!("/{key}/9/m");
    assert_eq!(found(errors.kept()), [(pointer.clone(), Reason::Type)]);
    assert_eq!(
        written,
        1 + key.len() + indices + "/m".len() + pointer.len()
    );
}

#[test]
fn a_long_key_above_many_wrong_values_is_copied_at_most_the_cap_of_the_report() {
    // #423: the checker keeps the first `REPORT_ERRORS_MAX` errors and only counts the others,
    // so a key of 1 MiB above 16,000 wrong values is copied into at most that many pointers,
    // not once per error.
    let key = "k".repeat(1 << 20);
    let schema = json!({
        "type": "object",
        "additionalProperties": {"type": "array", "items": {"type": "integer"}}
    });
    let wrong = 16_000;
    let document = json!({ key.clone(): vec![json!("x"); wrong] });
    let (errors, written) = checked_with_work(&schema, &document);
    let listed: Vec<(String, Reason)> = (0..REPORT_ERRORS_MAX)
        .map(|i| (format!("/{key}/{i}"), Reason::Type))
        .collect();
    assert_eq!(found(errors.kept()), listed);
    assert_eq!(
        errors.counted(),
        u64::try_from(wrong - REPORT_ERRORS_MAX).unwrap()
    );
    let indices: usize = (0..wrong).map(|i: usize| 1 + i.to_string().len()).sum();
    let pointers: usize = listed.iter().map(|(pointer, _)| pointer.len()).sum();
    assert_eq!(written, 1 + key.len() + indices + pointers);
    // The same errors, in the same order, as the report of every error would list first.
    let loaded = Schema::load(&schema).unwrap();
    assert_eq!(loaded.validate(&document, CODE), errors);
    let report = errors.into_report().unwrap();
    assert_eq!(report.errors().count(), REPORT_ERRORS_MAX);
    assert_eq!(
        report.omitted().get(),
        u64::try_from(wrong - REPORT_ERRORS_MAX).unwrap()
    );
    // A missing member is reported at a pointer that names it: the walk appends the name, a
    // name of the schema, for every error, and the pointer is copied only for the errors kept.
    let schema = json!({
        "type": "object",
        "additionalProperties": {
            "type": "array",
            "items": {"type": "object", "required": ["r"], "properties": {"r": {"type": "integer"}}}
        }
    });
    let document = json!({ key.clone(): vec![json!({}); wrong] });
    let (errors, written) = checked_with_work(&schema, &document);
    let listed: Vec<(String, Reason)> = (0..REPORT_ERRORS_MAX)
        .map(|i| (format!("/{key}/{i}/r"), Reason::Missing))
        .collect();
    assert_eq!(found(errors.kept()), listed);
    assert_eq!(
        errors.counted(),
        u64::try_from(wrong - REPORT_ERRORS_MAX).unwrap()
    );
    let pointers: usize = listed.iter().map(|(pointer, _)| pointer.len()).sum();
    assert_eq!(
        written,
        1 + key.len() + indices + wrong * "/r".len() + pointers
    );
}

#[test]
fn a_scope_applies_to_every_error_kept_or_counted() {
    // #423: the withheld pointers are left out, the errors of a pointer and a reason of `last`
    // come after every other error, and a watched pointer is refused whether its error is kept
    // or only counted.
    use std::collections::BTreeSet;

    use super::Scope;
    let schema = json!({
        "type": "object",
        "properties": {
            "a": {"type": "array", "items": {"type": "integer"}},
            "id": {"type": "string", "format": "sha256"},
            "w": {"type": "integer"},
            "z": {"type": "integer"}
        }
    });
    let loaded = Schema::load(&schema).unwrap();
    let withheld: BTreeSet<Pointer> = [Pointer::parse("/w").unwrap()].into();
    let last = (Pointer::parse("/id").unwrap(), Reason::Syntax);
    let watched = [
        Pointer::parse("/w").unwrap(),
        Pointer::parse("/z").unwrap(),
        Pointer::parse("/a/149").unwrap(),
        Pointer::parse("/id").unwrap(),
    ];
    let scope = Scope {
        withheld: &withheld,
        last: Some(&last),
        watched: &watched,
    };
    // Room for every error: the error of `/id` comes after that of `/z`.
    let small = json!({"id": "x", "w": "x", "z": "x"});
    let found = loaded.validate_in(&small, CODE, &scope);
    assert_eq!(
        self::found(found.errors.kept()),
        [
            ("/z".to_owned(), Reason::Type),
            ("/id".to_owned(), Reason::Syntax)
        ]
    );
    assert_eq!(found.watched_refused, [false, true, false, true]);
    assert!(found.left_out);
    assert!(!found.is_valid());
    // An error of another reason at the same pointer keeps its place in document order.
    let found = loaded.validate_in(&json!({"id": 1, "z": "x"}), CODE, &scope);
    assert_eq!(
        self::found(found.errors.kept()),
        [
            ("/id".to_owned(), Reason::Type),
            ("/z".to_owned(), Reason::Type)
        ]
    );
    // More errors than the cap: the last error and the watched ones are counted, not listed.
    let wrong = REPORT_ERRORS_MAX + 50;
    let large = json!({"a": vec![json!("x"); wrong], "id": "x", "w": "x"});
    let found = loaded.validate_in(&large, CODE, &scope);
    let listed: Vec<(String, Reason)> = (0..REPORT_ERRORS_MAX)
        .map(|i| (format!("/a/{i}"), Reason::Type))
        .collect();
    assert_eq!(self::found(found.errors.kept()), listed);
    assert_eq!(
        found.errors.counted(),
        u64::try_from(wrong - REPORT_ERRORS_MAX + 1).unwrap()
    );
    assert_eq!(found.watched_refused, [false, false, true, true]);
    // Only a withheld error: the document is not valid, with nothing listed.
    let found = loaded.validate_in(&json!({"w": "x"}), CODE, &scope);
    assert_eq!(found.errors.kept(), []);
    assert!(!found.is_valid());
    assert!(
        loaded
            .validate_in(&json!({"w": 1}), CODE, &scope)
            .is_valid()
    );
}
