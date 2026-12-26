//! Rules the derive does not write, for the contract types (ADR 0030 G2).
//!
//! A conditional requirement is written by a function of the type, named in
//! `#[schemars(transform = ...)]`, that calls one helper of this module; a value form with a
//! named format implements `JsonSchema` by hand, once, with [`formatted`]; a typed map, whose
//! keys `schemars` does not describe, with [`map`]. The output stays
//! inside the subset of the core: an entry of `allOf` is a pair of `if` and `then`, the
//! condition tests declared members only, and `then` holds `required` only.

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde_json::{Map, Value, json};

use super::Contract;
use crate::Format;
use crate::ident::{enum_schema, string_schema};

/// The name of the member that holds the status of an artifact (SPEC-0001, Common rules), the
/// member the conditions on a status test.
pub const STATUS: &str = "status";
/// The name of the member that holds the type of an artifact (SPEC-0001, Common rules).
pub const KIND: &str = "kind";
/// The name of the member that holds the version of the schema of a document (SPEC-0001 R16).
pub const SCHEMA_VERSION: &str = "schema_version";
/// The name of the member that holds the identifier of an artifact (SPEC-0001 R2, R14).
pub const ID: &str = "id";
/// The name of the member that holds the title of an artifact (SPEC-0001, Common rules).
pub const TITLE: &str = "title";
/// The greatest length of the title of an artifact, in characters (Unicode code points).
pub const TITLE_MAX_CHARS: usize = 120;
/// The most errors an error report lists (100), in the order found; the others are counted in
/// its member `errors_omitted` (ADR 0009 C3, as amended on 2026-11-30; #416, decided by the
/// maintainer on 2026-11-30). The descriptions that state the bound are kept equal to it by a
/// test.
pub const REPORT_ERRORS_MAX: usize = 100;
/// The most characters (Unicode code points) of text written by a user, or reported by a
/// parser or the platform, that a message quotes; a longer text is cut and ends with `...`. The
/// descriptions that state the bound are kept equal to it by a test.
pub const QUOTED_CHARS: usize = 80;
/// The name of the member that lists the replacements of an artifact, required when it is
/// superseded and used as the fix of a link to it (SPEC-0001, Common rules, R4).
pub const SUPERSEDED_BY: &str = "superseded_by";

/// Requires the members `then` whenever the member `when` is present.
pub fn require_if_present(schema: &mut Schema, when: &str, then: &[&str]) {
    push(schema, json!({"required": [when]}), then);
}

/// Requires the members `then` whenever the member `when` is absent. A member set to null is
/// absent (ADR 0009 C2), and the condition `{"properties": {when: {"const": null}}}` holds for
/// exactly these two cases, in the core and in draft 2020-12: a member that is absent leaves
/// `properties` nothing to check, and no other value equals null. The subset has no `not`.
pub fn require_if_absent(schema: &mut Schema, when: &str, then: &[&str]) {
    push(schema, Value::Object(absent(when)), then);
}

/// The condition that the member `member` is absent or null, the one form of that test in the
/// subset, which has no `not` (see [`require_if_absent`]).
fn absent(member: &str) -> Map<String, Value> {
    let mut condition = Map::new();
    condition.insert("properties".to_owned(), json!({member: {"const": null}}));
    condition
}

/// Requires the members `then` whenever the member `when` is present and the member `without`
/// is absent, for example `file` beside a `line` that comes without `ledger`. Absent is tested
/// as in [`require_if_absent`]: a member set to null is absent (ADR 0009 C2).
pub fn require_if_present_without(schema: &mut Schema, when: &str, without: &str, then: &[&str]) {
    let mut condition = absent(without);
    condition.insert("required".to_owned(), json!([when]));
    push(schema, Value::Object(condition), then);
}

/// Requires the members `then` whenever the member `when` equals `value`, for example
/// `superseded_by` when `status` is `superseded`.
pub fn require_if_equals(schema: &mut Schema, when: &str, value: impl Into<Value>, then: &[&str]) {
    require_if_member(schema, when, &json!({"const": value.into()}), then);
}

/// Requires, for each pair `(value, member)` of `members`, the member `member` whenever the
/// member `when` equals `value`: the schema of a choice written as a discriminant and one member
/// per value (ADR 0009 C4), for example `head_sha` when the `form` of an evidence is `head_sha`.
/// The other members are refused by the rules of the type, since the subset has no negation.
pub fn require_member_of_each(schema: &mut Schema, when: &str, members: &[(&str, &str)]) {
    for (value, member) in members {
        require_if_equals(schema, when, *value, &[member]);
    }
}

/// Requires the members `then` whenever every member of `when` equals its value, for example
/// `artifact` when the `target` of a planned change is `tracker` and its `action` is `create`.
pub fn require_if_all(schema: &mut Schema, when: &[(&str, &str)], then: &[&str]) {
    let tests: Map<String, Value> = when
        .iter()
        .map(|(member, value)| ((*member).to_owned(), json!({"const": value})))
        .collect();
    let required: Vec<&str> = when.iter().map(|(member, _)| *member).collect();
    push(
        schema,
        json!({"properties": tests, "required": required}),
        then,
    );
}

/// Requires the members `then` whenever the member `when` equals one of `values`, for example
/// `issue` when `status` is `implementing` or `done`.
pub fn require_if_in(schema: &mut Schema, when: &str, values: &[&str], then: &[&str]) {
    require_if_member(schema, when, &json!({"enum": values}), then);
}

/// Requires the members `then` whenever the member `when` is a list that holds `value`, for
/// example `rubric` when `verification` holds `judge`. The condition states the type: in JSON
/// Schema `contains` holds for any value that is not a list, so without it a member of the
/// wrong type would also require `then`, beside its own error of type.
pub fn require_if_contains(
    schema: &mut Schema,
    when: &str,
    value: impl Into<Value>,
    then: &[&str],
) {
    let test = json!({"type": "array", "contains": {"const": value.into()}});
    require_if_member(schema, when, &test, then);
}

/// Requires the members `then` whenever the member `when` is present and passes `test`.
fn require_if_member(schema: &mut Schema, when: &str, test: &Value, then: &[&str]) {
    let condition = json!({"properties": {when: test}, "required": [when]});
    push(schema, condition, then);
}

/// The rules of an artifact the derive does not write (SPEC-0001, Common rules): its
/// [`constants`], and `superseded_by` required when `status` equals `superseded`, the spelling
/// of the terminal status of replacement of the type.
pub fn artifact(schema: &mut Schema, contract: &Contract, superseded: &str) {
    constants(schema, contract);
    require_if_equals(schema, STATUS, superseded, &[SUPERSEDED_BY]);
}

/// The constants of a document of `contract`: `kind` is the constant name of the contract, and
/// `schema_version` its [`version`]. An artifact without a status, such as the hand-over
/// record, has these rules only.
pub fn constants(schema: &mut Schema, contract: &Contract) {
    constant(schema, "kind", contract.name.into(), None);
    version(schema, contract);
}

/// `schema_version` is the constant of the current version of `contract` (ADR 0030 G5): the
/// rule of every versioned document, also of an input without `kind`, such as the hand-over
/// input, whose file is a part of the same contract and version.
pub fn version(schema: &mut Schema, contract: &Contract) {
    constant(
        schema,
        "schema_version",
        contract.version.get().into(),
        Some("integer"),
    );
}

/// The description of the member `member` among `properties`, kept when a rule replaces the
/// derived schema of the member.
fn description_of<'a>(properties: &'a Map<String, Value>, member: &str) -> Option<&'a Value> {
    properties.get(member).and_then(|m| m.get("description"))
}

/// The member `member` of `schema` becomes the constant `value`, of the JSON type `kind` when
/// given, keeping its description: the subset allows only annotations beside a `$ref`, so the
/// derived schema of the member is replaced, not extended. A type keeps a value of another type
/// refused with `type`, before `enum`, as the interpreter reports it. A schema without
/// `properties` gets them, so that the rule is never lost; `properties` that are not an object
/// are kept, for the loader of the core to refuse by their place.
fn constant(schema: &mut Schema, member: &str, value: Value, kind: Option<&str>) {
    let Some(properties) = properties(schema) else {
        return;
    };
    let description = description_of(properties, member).cloned();
    let mut replaced = Map::new();
    if let Some(description) = description {
        replaced.insert("description".to_owned(), description);
    }
    if let Some(kind) = kind {
        replaced.insert("type".to_owned(), kind.into());
    }
    replaced.insert("const".to_owned(), value);
    properties.insert(member.to_owned(), Value::Object(replaced));
}

/// The integer member `member` of `schema` is at least `min`, which replaces the bound its type
/// gives, for a value whose least is a rule of its contract rather than of its form, such as
/// the line limit of a ledger. A member the schema does not declare gets a schema without a
/// description, which the checks of the generator refuse, so that the rule is never lost.
pub fn at_least(schema: &mut Schema, member: &str, min: u64) {
    let Some(properties) = properties(schema) else {
        return;
    };
    let declared = properties
        .entry(member)
        .or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(declared) = declared {
        declared.insert("minimum".to_owned(), min.into());
    }
}

/// The member `member` of `schema` takes only `values`, each with its meaning, a part of the
/// values of its enum, keeping its description: for a member whose contract accepts fewer
/// values than its type, such as the waivable kinds of `gate_waived`. The derived schema of the
/// member is replaced, as in `constant`, since the subset allows only annotations beside a
/// `$ref`; the generator writes the values as an `enum` with their meanings.
pub fn only_values(schema: &mut Schema, member: &str, values: &[(&str, &str)]) {
    let Some(properties) = properties(schema) else {
        return;
    };
    let description = description_of(properties, member)
        .and_then(Value::as_str)
        .unwrap_or_default();
    properties.insert(
        member.to_owned(),
        enum_schema(description, values).to_value(),
    );
}

/// The optional boolean member `member` of `schema` is only ever `true`: a flag that is left
/// out when it does not hold (ADR 0009 C2), so that `false` has no second spelling.
pub fn only_true(schema: &mut Schema, member: &str) {
    constant(schema, member, true.into(), Some("boolean"));
}

/// An object without members declares that it has none, `properties: {}`, so that an input
/// closes it as it closes every object that declares its members: the derive writes no
/// `properties` for a struct without fields.
pub fn no_members(schema: &mut Schema) {
    properties(schema);
}

/// The `properties` of `schema`, added empty when it has none, so that a rule written into them
/// is never lost; `None` when they are not an object, which the loader of the core refuses by
/// its place.
fn properties(schema: &mut Schema) -> Option<&mut Map<String, Value>> {
    let properties = schema
        .ensure_object()
        .entry("properties")
        .or_insert_with(|| Value::Object(Map::new()));
    properties.as_object_mut()
}

/// The schema of a string in the named `format`, with its `description`, and its `maxLength`
/// when the format bounds the length of its values ([`Format::max_chars`]).
#[must_use]
pub fn formatted(format: Format, description: &str) -> Schema {
    let mut schema = string_schema(description);
    schema.insert("format".to_owned(), format.id().into());
    if let Some(min) = format.min_chars() {
        schema.insert("minLength".to_owned(), min.into());
    }
    if let Some(max) = format.max_chars() {
        schema.insert("maxLength".to_owned(), max.into());
    }
    schema
}

/// The schema of a map from `K` to `V`, with its `description`: `propertyNames` checks every
/// key by the schema of `K` and `additionalProperties` every value by the schema of `V` (#307).
/// The derive of `schemars` writes no `propertyNames` for a map, so a typed map uses this.
#[must_use]
pub fn map<K: JsonSchema, V: JsonSchema>(
    generator: &mut SchemaGenerator,
    description: &str,
) -> Schema {
    let mut schema = map_without_description::<K, V>(generator);
    schema.insert("description".to_owned(), description.into());
    schema
}

/// [`map`] without a description, for a map type inlined in a member that describes it.
#[must_use]
pub fn map_without_description<K: JsonSchema, V: JsonSchema>(
    generator: &mut SchemaGenerator,
) -> Schema {
    schemars::json_schema!({
        "type": "object",
        "propertyNames": generator.subschema_for::<K>(),
        "additionalProperties": generator.subschema_for::<V>(),
    })
}

/// Appends the pair of `condition` and the requirement of `then` to the `allOf` of `schema`.
/// An `allOf` that is not a list is kept as the first entry of the new list, so that the
/// loader of the core refuses it by its place instead of losing a rule.
fn push(schema: &mut Schema, condition: Value, then: &[&str]) {
    let mut pair = Map::new();
    pair.insert("if".to_owned(), condition);
    pair.insert("then".to_owned(), json!({"required": then}));
    let pair = Value::Object(pair);
    let entries = schema
        .ensure_object()
        .entry("allOf")
        .or_insert_with(|| Value::Array(Vec::new()));
    match entries {
        Value::Array(entries) => entries.push(pair),
        other => *other = Value::Array(vec![other.take(), pair]),
    }
}
