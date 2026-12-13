//! Checking a document against a loaded schema: one pass that finds every error, in document
//! order, and builds the first ones within the cap of a report (#423).

use core::convert::Infallible;
use std::collections::BTreeSet;

use serde_json::{Map, Value};
use wayloop_schemas::KeptErrors;

use super::Scope;
use super::closest::closest;
use super::format;
use super::load::{Compiled, Node, Rules, Type, Values};
use crate::artifacts::locations;
use crate::{Code, Error, Pointer, Reason};

pub(crate) use wayloop_schemas::number::{SAFE_INTEGER, integer, is_safe};

/// Whether `a` and `b` are the same JSON value; numbers compare by value.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(_), Value::Number(_)) => {
            a == b || matches!((integer(a), integer(b)), (Some(x), Some(y)) if x == y)
        }
        _ => a == b,
    }
}

fn type_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) if integer(value).is_some() => "an integer",
        Value::Number(_) => "a number with a fraction",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

fn has_type(kind: Type, value: &Value) -> bool {
    match kind {
        Type::Boolean => value.is_boolean(),
        Type::Integer => integer(value).is_some(),
        Type::String => value.is_string(),
        Type::Array => value.is_array(),
        Type::Object => value.is_object(),
    }
}

/// A size of the document as a `u64`, saturating on a platform where `usize` is wider.
fn size(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// The accepted `values`, written as JSON and separated by commas.
fn listed(values: &[Value]) -> String {
    values
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// One pass over a document; finds every error with `code`, keeps the first ones within the
/// cap of a report and counts the others without building them (#423).
pub(super) struct Checker<'s> {
    pub(super) schema: &'s Compiled,
    pub(super) code: Code,
    pub(super) errors: KeptErrors,
    /// What the caller asks beyond the errors.
    pub(super) scope: &'s Scope<'s>,
    /// The errors of the pointer and the reason of [`Scope::last`], reported after every other one.
    pub(super) last: Vec<Error>,
    /// For each pointer of [`Scope::watched`], whether an error was found at it.
    pub(super) watched_refused: Vec<bool>,
    /// Whether an error at a pointer of [`Scope::withheld`] was found and left out.
    pub(super) left_out: bool,
    /// Whether the string checked is the name of a member (`propertyNames`), not a value.
    pub(super) naming: bool,
    /// The bytes of the pointers written, for the tests of the work of the checker.
    #[cfg(test)]
    pub(super) written: usize,
}

impl<'s> Checker<'s> {
    /// A checker of `schema` that reports with `code` within `scope`, before any error.
    pub(super) fn new(schema: &'s Compiled, code: Code, scope: &'s Scope<'s>) -> Self {
        Self {
            schema,
            code,
            errors: KeptErrors::default(),
            scope,
            last: Vec::new(),
            watched_refused: scope.nothing_refused(),
            left_out: false,
            naming: false,
            #[cfg(test)]
            written: 0,
        }
    }

    /// Reports an error of `reason` at `pointer` with the text `message`, completed by
    /// `details`. It is the only place where the pointer the checker walks with is copied
    /// (#416), and it copies it only while the list of errors has room: once the list is full,
    /// the error is counted and neither it, its message nor its pointer is built, so that the
    /// work stays linear in the size of the document whatever the number of errors (#423). The
    /// scope applies to every error, kept or counted: an error at a withheld pointer is left
    /// out, a watched pointer is marked refused, and an error of the pointer and the reason of
    /// [`Scope::last`] waits for the end of the check.
    fn report(
        &mut self,
        pointer: &Pointer,
        reason: Reason,
        message: impl FnOnce() -> String,
        details: impl FnOnce(Error) -> Error,
    ) {
        let scope = self.scope;
        if scope.withheld.contains(pointer) {
            self.left_out = true;
            return;
        }
        for (refused, watched) in self.watched_refused.iter_mut().zip(scope.watched) {
            *refused |= watched == pointer;
        }
        let code = &self.code;
        let mut bytes = 0;
        let build = || {
            let error = details(Error::new(code.clone(), message(), pointer.clone(), reason));
            bytes = error.pointer().as_str().len()
                + error
                    .pointers()
                    .map_or(0, |all| all.iter().map(|p| p.as_str().len()).sum());
            error
        };
        if scope
            .last
            .is_some_and(|(at, r)| *r == reason && at == pointer)
        {
            // The pointer equals that of the scope, given by the caller: its copy is bounded.
            self.last.push(build());
        } else {
            let pushed = self.errors.push_with(|| Ok::<_, Infallible>(build()));
            let Ok(()) = pushed;
        }
        self.wrote(bytes);
    }

    /// Reports an error of `reason` at `pointer` with `message`, built only when it is kept.
    fn push(&mut self, pointer: &Pointer, reason: Reason, message: impl FnOnce() -> String) {
        self.report(pointer, reason, message, |error| error);
    }

    /// Counts `bytes` of pointers written, for the tests of the work of the checker.
    #[cfg_attr(not(test), allow(clippy::unused_self))]
    fn wrote(&mut self, bytes: usize) {
        #[cfg(test)]
        {
            self.written = self.written.saturating_add(bytes);
        }
        #[cfg(not(test))]
        let _ = bytes;
    }

    /// Reports an error of `reason` at the member `name` of the object at `pointer`, a member
    /// the document does not give, as [`Self::report`]; `pointer` is given back as it was. The
    /// walk to the member, a name of the schema, is taken for every error, kept or counted, so
    /// that the scope sees the pointer of the error.
    fn report_member(
        &mut self,
        pointer: &mut Pointer,
        name: &str,
        reason: Reason,
        message: impl FnOnce() -> String,
        details: impl FnOnce(Error) -> Error,
    ) {
        self.descend(pointer, |at| at.push(name));
        self.report(pointer, reason, message, details);
        pointer.pop();
    }

    /// Appends the token that `push` writes to `pointer`, in place.
    fn descend(&mut self, pointer: &mut Pointer, push: impl FnOnce(&mut Pointer)) {
        let before = pointer.as_str().len();
        push(pointer);
        self.wrote(pointer.as_str().len().saturating_sub(before));
    }

    /// Checks `value`, found at `pointer`, against the node `node`. The recursion follows the
    /// schema, whose expanded depth is bounded when it is loaded. One pointer is walked through
    /// the whole check: a member or an element appends its token and removes it when checked,
    /// and `pointer` is given back as it was.
    pub(super) fn check(&mut self, node: usize, value: &Value, pointer: &mut Pointer) {
        match self.schema.nodes.get(node) {
            Some(Node::Ref(target)) => self.check(*target, value, pointer),
            Some(Node::Rules(rules)) => self.rules(rules, value, pointer),
            None => {}
        }
    }

    fn rules(&mut self, rules: &Rules, value: &Value, pointer: &mut Pointer) {
        if let Some(kind) = rules.kind {
            if !has_type(kind, value) {
                self.push(pointer, Reason::Type, || {
                    format!("Expected {}, found {}.", kind.name(), type_of(value))
                });
                return;
            }
        }
        if integer(value).is_some_and(|n| !is_safe(n)) {
            self.push(pointer, Reason::Range, || {
                format!(
                    "The integer {value} is beyond the accepted range, from -{SAFE_INTEGER} to {SAFE_INTEGER}."
                )
            });
            return;
        }
        // One error per value (#364): a failing `enum` or `const` is the error of the value, and
        // nothing else is checked on that value or inside it.
        if rules
            .values
            .as_ref()
            .is_some_and(|values| !self.accepts_value(values, value, pointer))
        {
            return;
        }
        match value {
            Value::String(text) => self.string(rules, text, pointer),
            Value::Number(_) => self.number(rules, value, pointer),
            Value::Array(items) => self.array(rules, items, pointer),
            Value::Object(members) => self.object(rules, members, pointer),
            Value::Null | Value::Bool(_) => {}
        }
    }

    /// Whether `value` is one of the accepted `values`; reports `enum` when it is not, with the
    /// closest accepted text in `fix` when the value is a text and one is close enough.
    fn accepts_value(&mut self, values: &Values, value: &Value, pointer: &Pointer) -> bool {
        if values.list.iter().any(|accepted| same(accepted, value)) {
            return true;
        }
        let message = || {
            if values.is_const {
                format!("The value must be {}.", listed(&values.list))
            } else {
                format!("The value must be one of {}.", listed(&values.list))
            }
        };
        self.report(pointer, Reason::Enum, message, |error| {
            let mut error = error.with_expected(values.list.iter().cloned());
            // The closest accepted text, as for a misspelt key (#416).
            if let Value::String(text) = value {
                let texts = values.list.iter().filter_map(Value::as_str);
                if let Some(fix) = closest(text, texts) {
                    error = error.with_fix(fix);
                }
            }
            error
        });
        false
    }

    /// Checks the name `key` of the member at `at` against the node `names`, a schema of
    /// strings (the loader refuses any other): its errors are reported at the member and told
    /// as errors of its name.
    fn name(&mut self, names: usize, key: &str, at: &mut Pointer) {
        self.naming = true;
        self.check(names, &Value::String(key.to_owned()), at);
        self.naming = false;
    }

    /// Checks the bounds of `text`, then its format: one error per value, so a failing bound
    /// stops the check of the format (#364, decided by the maintainer on 2026-11-28). The
    /// loader refuses `minLength` above `maxLength`, so at most one bound fails.
    fn string(&mut self, rules: &Rules, text: &str, pointer: &Pointer) {
        let subject = if self.naming {
            "The name of the member"
        } else {
            "The text"
        };
        let length = size(text.chars().count());
        if let Some(min) = rules.min_length.filter(|min| length < *min) {
            self.push(pointer, Reason::Length, || {
                format!("{subject} has {length} characters; at least {min} are required.")
            });
            return;
        }
        if let Some(max) = rules.max_length.filter(|max| length > *max) {
            self.push(pointer, Reason::Length, || {
                format!("{subject} has {length} characters; at most {max} are accepted.")
            });
            return;
        }
        if let Some(format) = rules.format {
            if !format::accepts(format, text) {
                let message = || {
                    format!(
                        "{subject} is not in the form of the format `{}`.",
                        format.id()
                    )
                };
                self.report(pointer, Reason::Syntax, message, |error| match format::fix(
                    format, text,
                ) {
                    Some(fix) => error.with_fix(fix),
                    None => error,
                });
            }
        }
    }

    fn number(&mut self, rules: &Rules, value: &Value, pointer: &Pointer) {
        // Numeric bounds exist only beside `type: integer`, which has been checked.
        let Some(number) = integer(value) else {
            return;
        };
        if let Some(min) = rules.minimum.filter(|min| number < i128::from(*min)) {
            self.push(pointer, Reason::Range, || {
                format!("The number {value} is below the minimum {min}.")
            });
        }
        if let Some(max) = rules.maximum.filter(|max| number > i128::from(*max)) {
            self.push(pointer, Reason::Range, || {
                format!("The number {value} is above the maximum {max}.")
            });
        }
    }

    fn array(&mut self, rules: &Rules, items: &[Value], pointer: &mut Pointer) {
        let length = size(items.len());
        if let Some(min) = rules.min_items.filter(|min| length < *min) {
            self.push(pointer, Reason::Length, || {
                format!("The list has {length} items; at least {min} are required.")
            });
        }
        if let Some(max) = rules.max_items.filter(|max| length > *max) {
            self.push(pointer, Reason::Length, || {
                format!("The list has {length} items; at most {max} are accepted.")
            });
        }
        if let Some(schema) = rules.items {
            for (i, item) in items.iter().enumerate() {
                self.descend(pointer, |at| at.push_index(i));
                self.check(schema, item, pointer);
                pointer.pop();
            }
        }
    }

    fn object(&mut self, rules: &Rules, members: &Map<String, Value>, pointer: &mut Pointer) {
        // ADR 0009 C2: a member set to null is not given, exactly as an absent one.
        let given = |key: &str| members.get(key).is_some_and(|v| !v.is_null());
        for (key, member) in members.iter().filter(|(_, v)| !v.is_null()) {
            self.descend(pointer, |at| at.push(key));
            if let Some(names) = rules.names {
                self.name(names, key, pointer);
            }
            if let Some(&schema) = rules.properties.get(key) {
                self.check(schema, member, pointer);
            } else if let Some(schema) = rules.additional {
                self.check(schema, member, pointer);
            } else if rules.closed {
                // The key comes from the input: the message quotes it within the bound (#416).
                let message = || format!("Unknown field `{}`.", locations::quoted(key));
                self.report(pointer, Reason::UnknownField, message, |error| {
                    let absent = rules
                        .properties
                        .keys()
                        .map(String::as_str)
                        .filter(|k| !given(k));
                    match closest(key, absent) {
                        Some(fix) => error.with_fix(fix),
                        None => error,
                    }
                });
            }
            pointer.pop();
        }
        let mut reported: BTreeSet<&str> = BTreeSet::new();
        for name in rules.required.iter().filter(|n| !given(n)) {
            reported.insert(name);
            let message = || format!("The required field `{name}` is missing.");
            self.report_member(pointer, name, Reason::Missing, message, |error| error);
        }
        for conditional in &rules.conditionals {
            if !self.matches_object(conditional.when, members) {
                continue;
            }
            // The members the condition tested, by `properties` or by `required`, that the
            // document gives: once each, in byte order.
            let tested: BTreeSet<&str> = self
                .schema
                .conditions
                .get(conditional.when)
                .map(|c| {
                    c.properties
                        .keys()
                        .chain(&c.required)
                        .map(String::as_str)
                        .filter(|k| given(k))
                        .collect()
                })
                .unwrap_or_default();
            for name in &conditional.then {
                if given(name) || !reported.insert(name) {
                    continue;
                }
                let message = || {
                    if tested.is_empty() {
                        format!("The field `{name}` is required by a condition of the schema.")
                    } else {
                        let fields: Vec<String> = tested.iter().map(|t| format!("`{t}`")).collect();
                        format!(
                            "The field `{name}` is required by the value of {}.",
                            fields.join(", ")
                        )
                    }
                };
                self.report_member(pointer, name, Reason::Requires, message, |error| {
                    // An empty list would say that no member is involved (ADR 0009 C2).
                    if tested.is_empty() {
                        return error;
                    }
                    // The pointers of the tested members, from the object of the error:
                    // built only for an error kept (#423).
                    let mut object = error.pointer().clone();
                    object.pop();
                    let involved: Vec<Pointer> = tested.iter().map(|t| object.join(t)).collect();
                    error.with_pointers(involved)
                });
            }
        }
    }

    /// Whether `value` matches the condition `index`: the semantics of JSON Schema for the
    /// keywords of a condition. Conditions are trees of bounded depth.
    fn matches(&self, index: usize, value: &Value) -> bool {
        let Some(condition) = self.schema.conditions.get(index) else {
            return true;
        };
        if condition.kind.is_some_and(|kind| !has_type(kind, value)) {
            return false;
        }
        if let Value::Object(members) = value {
            return self.matches_object(index, members);
        }
        let accepted = condition
            .values
            .as_ref()
            .is_none_or(|values| values.list.iter().any(|v| same(v, value)));
        let contains = match (value, condition.contains) {
            (Value::Array(items), Some(child)) => {
                items.iter().any(|item| self.matches(child, item))
            }
            _ => true,
        };
        accepted && contains
    }

    /// [`Self::matches`] for an object, without building a value of it. `enum` and `const`
    /// hold scalars only, so an object never matches them. A member set to null is absent
    /// (ADR 0009 C2).
    fn matches_object(&self, index: usize, members: &Map<String, Value>) -> bool {
        let Some(condition) = self.schema.conditions.get(index) else {
            return true;
        };
        condition.values.is_none()
            && condition
                .required
                .iter()
                .all(|n| members.get(n).is_some_and(|m| !m.is_null()))
            && condition.properties.iter().all(|(key, child)| {
                members
                    .get(key)
                    .filter(|m| !m.is_null())
                    .is_none_or(|m| self.matches(*child, m))
            })
    }
}
