//! The rendering of the projection `state.yaml` (SPEC-0003 R25, section Storage): the YAML text of
//! a JSON document, written deterministically, so that the same state gives the same bytes on
//! every platform.
//!
//! The rule of section Storage: block style; every scalar, a key, a string, a number or a boolean,
//! in double quotes with the escapes of canonical JSON ([`crate::canonical`]); `null` as `null`;
//! an empty sequence as `[]` and an empty mapping as `{}`; each level indented by two spaces, a
//! sequence under its key included; the members of a mapping in the code point order of their
//! keys; line feeds and one final line feed (decided by the maintainer on 2026-11-25 and by the
//! orchestrator on 2026-12-25, #528). Pending the answers to questions 5 to 7 of T10: the
//! characters that a YAML file cannot hold or that a YAML 1.1 reader reads as a line break are
//! written as `\uxxxx`, and an element of a sequence that is a non-empty collection starts on
//! the line of its dash.
//!
//! The projection is written by the engine from its own state, whose depth the contract of the
//! state bounds, so the writer recurses over the levels of the document.

use serde_json::{Map, Value};

use crate::canonical::{write_escaped, write_number};

/// The YAML text of `document`, under the rule of section Storage.
#[must_use]
pub fn render(document: &Map<String, Value>) -> String {
    let mut out = String::new();
    if document.is_empty() {
        out.push_str("{}\n");
    } else {
        mapping(&mut out, document, 0, false);
    }
    out
}

/// Whether `c` is written as `\uxxxx` in the projection beyond the escapes of canonical JSON:
/// the C1 controls and U+007F, which YAML 1.2 does not allow in a file but for U+0085; U+0085,
/// U+2028 and U+2029, which a YAML 1.1 reader reads as line breaks; the byte order mark, allowed
/// only at the start of a file; and U+FFFE and U+FFFF, which are not characters of a file
/// (question 5 of T10).
fn escaped_for_yaml(c: char) -> bool {
    ('\u{7f}'..='\u{9f}').contains(&c)
        || matches!(
            c,
            '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}'
        )
}

/// Writes `text` as a double-quoted scalar.
fn quoted(out: &mut String, text: &str) {
    write_escaped(out, text, escaped_for_yaml);
}

/// Writes `value` when it fits on one line: a scalar or an empty collection; returns whether it
/// did.
fn inline(out: &mut String, value: &Value) -> bool {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("\"true\""),
        Value::Bool(false) => out.push_str("\"false\""),
        Value::Number(number) => {
            out.push('"');
            write_number(out, number);
            out.push('"');
        }
        Value::String(text) => quoted(out, text),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Object(members) if members.is_empty() => out.push_str("{}"),
        Value::Array(_) | Value::Object(_) => return false,
    }
    true
}

/// Writes the members of `members`, a non-empty mapping, one per line at `indent` spaces, the
/// first one on the current line when `first_inline`, in the code point order of their keys.
fn mapping(out: &mut String, members: &Map<String, Value>, indent: usize, first_inline: bool) {
    let mut sorted: Vec<(&String, &Value)> = members.iter().collect();
    // The order of `str` is the order of its UTF-8 bytes, which is the code point order.
    sorted.sort_unstable_by_key(|(key, _)| *key);
    for (index, (key, value)) in sorted.into_iter().enumerate() {
        if index > 0 || !first_inline {
            pad(out, indent);
        }
        quoted(out, key);
        out.push(':');
        out.push(' ');
        if inline(out, value) {
            out.push('\n');
        } else {
            // The space after the colon is written only before a value on the same line.
            out.pop();
            out.push('\n');
            nested(out, value, indent.saturating_add(2), false);
        }
    }
}

/// Writes the elements of `items`, a non-empty sequence, one per line at `indent` spaces after a
/// dash, the first one on the current line when `first_inline`.
fn sequence(out: &mut String, items: &[Value], indent: usize, first_inline: bool) {
    for (index, item) in items.iter().enumerate() {
        if index > 0 || !first_inline {
            pad(out, indent);
        }
        out.push_str("- ");
        if inline(out, item) {
            out.push('\n');
        } else {
            nested(out, item, indent.saturating_add(2), true);
        }
    }
}

/// Writes `value`, a non-empty collection, at `indent` spaces.
fn nested(out: &mut String, value: &Value, indent: usize, first_inline: bool) {
    match value {
        Value::Object(members) => mapping(out, members, indent, first_inline),
        Value::Array(items) => sequence(out, items, indent, first_inline),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

/// Writes `indent` spaces.
fn pad(out: &mut String, indent: usize) {
    out.extend(core::iter::repeat_n(' ', indent));
}

#[cfg(test)]
mod tests;
