//! The checks of the generator, after the transform (ADR 0030 G1, G3): the rules of the
//! contracts that are not rules of the subset.
//!
//! The subset has one definition, the loader of the core (`wayloop_core::schema::Schema::load`):
//! a keyword outside it (`pattern`, `default`, `uniqueItems`, a boolean schema, a `null`
//! type, a format that is not named, a reference out of the file or a reference chain) is
//! refused there, and `wayloop_core::schema::contract_schema` runs both. These checks hold
//! what a schema of the subset can still break: a description on the root, every definition and
//! every member; the meaning of every enum value outside a condition (`if`, `then`,
//! `contains`), and every text value in `snake_case`; in a condition, every value named for a
//! member is one its declared schema accepts; at most four levels of objects; no
//! `additionalProperties` that closes an output (a pure map keeps the schema of its values);
//! and, in an input, `additionalProperties` on every object but the free objects of
//! [`FREE_OBJECTS`]: `false`, or the schema of every member of a map, such as the `lines` of
//! `validate`.

use serde_json::{Map, Value};

use super::transform::{is_object, meaning_line, value_text};
use super::{ContractError, Direction, Problem};
use crate::Pointer;
use crate::validate::FreeDocument;

/// Keywords whose value is one subschema that needs no description of its own.
const SUBSCHEMA: [&str; 3] = ["items", "additionalProperties", "propertyNames"];

/// Keywords whose value is a condition, or what a condition requires: their members are names
/// of the members of the object, described where they are declared.
const CONDITION: [&str; 3] = ["if", "then", "contains"];

/// Keywords whose value is a list of subschemas.
const SUBSCHEMAS: [&str; 3] = ["allOf", "anyOf", "oneOf"];

/// The definitions that may stay open in an input: documents of another schema, written by
/// hand with `value::free_object_schema` and checked by the core (ADR 0030 G2, as amended for
/// #256). Every other object of an input is closed, or a map whose members one schema checks.
pub(super) const FREE_OBJECTS: [&str; 1] = [FreeDocument::NAME];

/// Whether `text` is a `snake_case` value (ADR 0009 C4): lower-case ASCII letters and digits in
/// words joined by one `_`, starting with a letter.
pub(super) fn is_snake_case(text: &str) -> bool {
    text.split('_').enumerate().all(|(i, word)| {
        let mut chars = word.chars();
        chars
            .next()
            .is_some_and(|first| first.is_ascii_lowercase() || (i > 0 && first.is_ascii_digit()))
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    })
}

/// Whether an object of an input is closed: `additionalProperties: false`, or a map whose
/// schema of values, or the definition it refers to, states a type, so that no member goes
/// unchecked. A map of any value, such as `BTreeMap<String, Value>` or a map of a newtype over
/// it, stays open.
fn is_closed(root: &Value, schema: &Map<String, Value>) -> bool {
    match schema.get("additionalProperties") {
        Some(Value::Bool(false)) => true,
        Some(values @ Value::Object(_)) => definition(root, values)
            .unwrap_or(values)
            .get("type")
            .is_some(),
        _ => false,
    }
}

/// Most references followed on one path. A reference that reaches itself is refused by the
/// loader of the core; this bound only stops the walk.
const MAX_HOPS: usize = 64;

/// [`check_within`] the four levels of C4, for the tests.
#[cfg(test)]
pub(super) fn check(schema: &Value, direction: Direction) -> Result<(), ContractError> {
    check_within(schema, direction, super::MAX_OBJECT_LEVELS)
}

/// The first place of `schema` that leaves the rules of the contracts, its objects nested at
/// most `max_levels` deep.
pub(super) fn check_within(
    schema: &Value,
    direction: Direction,
    max_levels: usize,
) -> Result<(), ContractError> {
    walk(
        schema,
        schema,
        &Pointer::root(),
        Need::Description,
        direction,
    )?;
    let depth = Depth {
        root: schema,
        max: max_levels,
    };
    levels(&depth, schema, &Pointer::root(), 0, 0, false)
}

fn refuse(pointer: &Pointer, problem: Problem) -> ContractError {
    ContractError {
        pointer: pointer.clone(),
        problem,
    }
}

/// Whether a subschema needs a description of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    /// The root, a definition or a member.
    Description,
    /// Any other subschema outside a condition.
    Nothing,
    /// A subschema inside a condition, where members are only named.
    InCondition,
}

/// Checks the subschema `value` at `pointer` and every subschema below it. A value that is not
/// an object is not a schema of the subset; the loader of the core refuses it.
fn walk(
    root: &Value,
    value: &Value,
    pointer: &Pointer,
    need: Need,
    direction: Direction,
) -> Result<(), ContractError> {
    let Some(schema) = value.as_object() else {
        return Ok(());
    };
    let description = schema
        .get("description")
        .and_then(Value::as_str)
        .filter(|d| !d.trim().is_empty());
    if need == Need::Description && description.is_none() {
        return Err(refuse(pointer, Problem::MissingDescription));
    }
    if direction == Direction::Input
        && need != Need::InCondition
        && is_object(schema)
        && !is_closed(root, schema)
        && !FREE_OBJECTS
            .iter()
            .any(|name| *pointer == Pointer::root().join("$defs").join(name))
    {
        return Err(refuse(pointer, Problem::OpenInput));
    }
    let documented = need != Need::InCondition;
    own_keywords(schema, pointer, description, documented, direction)?;
    for keyword in ["properties", "$defs"] {
        if let Some(Value::Object(members)) = schema.get(keyword) {
            let at = pointer.join(keyword);
            let member_need = match need {
                Need::InCondition => Need::InCondition,
                Need::Description | Need::Nothing => Need::Description,
            };
            for (name, member) in members {
                walk(root, member, &at.join(name), member_need, direction)?;
            }
        }
    }
    let inner = match need {
        Need::InCondition => Need::InCondition,
        Need::Description | Need::Nothing => Need::Nothing,
    };
    for keyword in SUBSCHEMA {
        if let Some(sub) = schema.get(keyword) {
            walk(root, sub, &pointer.join(keyword), inner, direction)?;
        }
    }
    for keyword in CONDITION {
        if let Some(sub) = schema.get(keyword) {
            walk(
                root,
                sub,
                &pointer.join(keyword),
                Need::InCondition,
                direction,
            )?;
        }
    }
    for keyword in SUBSCHEMAS {
        if let Some(Value::Array(entries)) = schema.get(keyword) {
            let at = pointer.join(keyword);
            for (i, entry) in entries.iter().enumerate() {
                walk(root, entry, &at.join_index(i), inner, direction)?;
            }
        }
    }
    // After the walk of the conditions, so that a value out of spelling is told as such.
    condition_values(root, schema, pointer)
}

/// Whether an object of an output refuses members it does not declare: any
/// `additionalProperties` but the schema of the values of a pure map, an object that declares
/// no member. Beside declared members (a map flattened into a type), the schema of the map would
/// refuse a future member of another type (ADR 0009 C5).
fn closes_output(schema: &Map<String, Value>) -> bool {
    match schema.get("additionalProperties") {
        None => false,
        Some(Value::Object(_)) => schema.contains_key("properties"),
        Some(_) => true,
    }
}

/// The rules on the keywords of one subschema. The values of an `enum` are documented where the
/// member is declared: inside a condition (`if`, `then`, `contains`), which only names values
/// of declared members, `documented` is false and only their spelling is checked here; that
/// they are values of the member is checked by [`condition_values`].
fn own_keywords(
    schema: &Map<String, Value>,
    pointer: &Pointer,
    description: Option<&str>,
    documented: bool,
    direction: Direction,
) -> Result<(), ContractError> {
    let description = description.unwrap_or_default();
    if direction == Direction::Output && closes_output(schema) {
        let at = pointer.join("additionalProperties");
        return Err(refuse(&at, Problem::ClosedOutput));
    }
    if let Some(Value::Array(values)) = schema.get("enum") {
        let at = pointer.join("enum");
        for (i, value) in values.iter().enumerate() {
            if value.as_str().is_some_and(|text| !is_snake_case(text)) {
                return Err(refuse(
                    &at.join_index(i),
                    Problem::NotSnakeCase(value_text(value)),
                ));
            }
            let line = meaning_line(value, "");
            let explained = description.lines().any(|l| {
                l.strip_prefix(&line)
                    .is_some_and(|meaning| !meaning.trim().is_empty())
            });
            if documented && !explained {
                return Err(refuse(
                    &at.join_index(i),
                    Problem::UndocumentedValue(value_text(value)),
                ));
            }
        }
    }
    if let Some(Value::Array(entries)) = schema.get("oneOf") {
        let at = pointer.join("oneOf");
        for (i, entry) in entries.iter().enumerate() {
            let undocumented = entry
                .get("description")
                .and_then(Value::as_str)
                .is_none_or(|d| d.trim().is_empty());
            if let (Some(value), true) = (entry.get("const"), undocumented) {
                return Err(refuse(
                    &at.join_index(i),
                    Problem::UndocumentedValue(value_text(value)),
                ));
            }
        }
    }
    Ok(())
}

/// Refuses a value named by a condition of `schema` that the declared member it tests does not
/// accept: the `const` and `enum` of `allOf/<i>/if/properties/<m>`, checked against the schema
/// of `<m>` in the `properties` of `schema`, and those of its `contains`, checked against the
/// `items` of `<m>`. A misspelt value would make the condition never hold, and the requirement
/// it guards would be lost without an error. A member not declared is left to the loader of the
/// core.
fn condition_values(
    root: &Value,
    schema: &Map<String, Value>,
    pointer: &Pointer,
) -> Result<(), ContractError> {
    let (Some(Value::Array(entries)), Some(Value::Object(declared))) =
        (schema.get("allOf"), schema.get("properties"))
    else {
        return Ok(());
    };
    for (i, entry) in entries.iter().enumerate() {
        let Some(Value::Object(tests)) = entry.get("if").and_then(|c| c.get("properties")) else {
            continue;
        };
        let at = pointer
            .join("allOf")
            .join_index(i)
            .join("if")
            .join("properties");
        for (name, test) in tests {
            if let Some(member) = declared.get(name) {
                named_values(root, test, member, &at.join(name))?;
            }
        }
    }
    Ok(())
}

/// Checks the `const` and `enum` of the condition `test` at `pointer` against the declared
/// schema `member`, then its `contains` against the `items` of `member`.
fn named_values(
    root: &Value,
    test: &Value,
    member: &Value,
    pointer: &Pointer,
) -> Result<(), ContractError> {
    let member = resolved(root, member);
    if let (Some(tested), Some(declared)) = (test.get("type"), member.get("type"))
        && tested != declared
    {
        let detail = format!("the type {}, which its member is not", value_text(tested));
        return Err(refuse(&pointer.join("type"), Problem::Unmatchable(detail)));
    }
    if let Some(value) = test.get("const") {
        accepted(member, value, &pointer.join("const"))?;
    }
    if let Some(Value::Array(values)) = test.get("enum") {
        let at = pointer.join("enum");
        for (i, value) in values.iter().enumerate() {
            accepted(member, value, &at.join_index(i))?;
        }
    }
    match (test.get("contains"), member.get("items")) {
        (Some(inner), Some(items)) => named_values(root, inner, items, &pointer.join("contains")),
        // `contains` never holds on a member that is not a list: the rule would be lost.
        (Some(_), None) => Err(refuse(
            &pointer.join("contains"),
            Problem::Unmatchable("`contains` on a member that is not a list".to_owned()),
        )),
        (None, _) => Ok(()),
    }
}

/// The definition the `$ref` of `schema` names within `#/$defs/` of `root`, if any.
fn definition<'a>(root: &'a Value, schema: &Value) -> Option<&'a Value> {
    let name = schema.get("$ref")?.as_str()?.strip_prefix("#/$defs/")?;
    root.get("$defs")?.get(name)
}

/// `schema`, or the definition its references reach, `MAX_HOPS` at most.
fn resolved<'a>(root: &'a Value, schema: &'a Value) -> &'a Value {
    let mut current = schema;
    for _ in 0..MAX_HOPS {
        match definition(root, current) {
            Some(next) => current = next,
            None => break,
        }
    }
    current
}

/// Refuses `value` at `pointer` when the declared schema `member` does not accept it: not in its
/// `enum`, not its `const`, or not of its `type`. Null is the test of an absent member (ADR 0009
/// C2, [`rules::require_if_absent`](super::rules::require_if_absent)), accepted for any member.
fn accepted(member: &Value, value: &Value, pointer: &Pointer) -> Result<(), ContractError> {
    let accepts = value.is_null()
        || match (member.get("enum"), member.get("const"), member.get("type")) {
            (Some(Value::Array(values)), _, _) => values.contains(value),
            (_, Some(constant), _) => constant == value,
            (_, _, Some(Value::String(kind))) => has_type(kind, value),
            _ => true,
        };
    if accepts {
        Ok(())
    } else {
        Err(refuse(pointer, Problem::UnacceptedValue(value_text(value))))
    }
}

/// Whether `value` is of the JSON type `kind` of the subset; a type outside the subset is left
/// to the loader of the core.
fn has_type(kind: &str, value: &Value) -> bool {
    match kind {
        "boolean" => value.is_boolean(),
        "integer" => crate::number::integer(value).is_some(),
        "string" => value.is_string(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        _ => true,
    }
}

/// The schema whose depth is checked, and the deepest nesting of objects it may have.
struct Depth<'a> {
    /// The whole schema, whose definitions references name.
    root: &'a Value,
    /// [`MAX_OBJECT_LEVELS`](super::MAX_OBJECT_LEVELS), or
    /// [`MAX_RECORDED_LEVELS`](super::MAX_RECORDED_LEVELS) for a document as recorded.
    max: usize,
}

/// Refuses objects nested deeper than `depth.max` below `node`, which is inside `level` objects,
/// following references into the definitions of `depth.root`. `counted` tells that
/// `node` applies to a value already counted as an object, as an entry of `allOf`, `anyOf` or
/// `oneOf` applies to the object that holds it: its `properties` are then no new level (#393).
/// A reference out of `#/$defs/`, to a missing definition or reaching itself is left to the
/// loader of the core.
fn levels(
    depth: &Depth<'_>,
    node: &Value,
    pointer: &Pointer,
    level: usize,
    hops: usize,
    counted: bool,
) -> Result<(), ContractError> {
    let Some(schema) = node.as_object() else {
        return Ok(());
    };
    if let Some(target) = schema.get("$ref").and_then(Value::as_str) {
        let name = target.strip_prefix("#/$defs/").unwrap_or_default();
        return match definition(depth.root, node) {
            Some(definition) if hops < MAX_HOPS => {
                let at = Pointer::root().join("$defs").join(name);
                levels(
                    depth,
                    definition,
                    &at,
                    level,
                    hops.saturating_add(1),
                    counted,
                )
            }
            _ => Ok(()),
        };
    }
    // A schema that declares members checks an object with them, whatever its `type` says: one
    // without a `type` is a level of objects too (#393).
    let is_object = schema.get("type").and_then(Value::as_str) == Some("object")
        || schema.contains_key("properties");
    let level = if is_object && !counted {
        level.saturating_add(1)
    } else {
        level
    };
    if level > depth.max {
        return Err(refuse(pointer, Problem::TooDeep(depth.max)));
    }
    if let Some(Value::Object(members)) = schema.get("properties") {
        let at = pointer.join("properties");
        for (name, member) in members {
            levels(depth, member, &at.join(name), level, hops, false)?;
        }
    }
    // The values of a map nest like a member: an object there is one level deeper (#307).
    for keyword in ["items", "additionalProperties"] {
        if let Some(sub) = schema.get(keyword) {
            levels(depth, sub, &pointer.join(keyword), level, hops, false)?;
        }
    }
    // An entry of a list of subschemas checks the same value as `schema`.
    for keyword in SUBSCHEMAS {
        if let Some(Value::Array(entries)) = schema.get(keyword) {
            let at = pointer.join(keyword);
            for (i, entry) in entries.iter().enumerate() {
                levels(
                    depth,
                    entry,
                    &at.join_index(i),
                    level,
                    hops,
                    counted || is_object,
                )?;
            }
        }
    }
    Ok(())
}
