//! The rendering of the projection `state.yaml` (SPEC-0003 R25, section Storage): the YAML text of
//! a JSON document, written deterministically, so that the same state gives the same bytes on
//! every platform.
//!
//! The rule of section Storage: block style; every scalar, a key, a string, a number or a boolean,
//! in double quotes with the escapes of canonical JSON ([`crate::canonical`]), and also as
//! `\uxxxx` the characters that a YAML file cannot hold or that a YAML 1.1 reader reads as a line
//! break; `null` as `null`; an empty sequence as `[]` and an empty mapping as `{}`; each level
//! indented by two spaces, a sequence under its key included; an element of a sequence that is a
//! non-empty collection on the line of its dash; the members of a mapping in the canonical order
//! of RFC 8785, by the UTF-16 code units of their keys, the order of canonical JSON; line feeds
//! and one final line feed (decided by the maintainer on 2026-11-25 and by the orchestrator on
//! 2026-12-25, #528).
//!
//! What is left to write is kept on an explicit stack, as canonical JSON keeps it, so that a
//! document of any depth is written without exhausting the call stack.

use serde_json::{Map, Value};

use wayloop_schemas::{Error, Pointer, Reason};

use super::{PROJECTION_MISMATCH, PROJECTION_NOT_CURRENT, layout};
use crate::ErrorReport;
use crate::canonical::{key_order, write_escaped, write_number};
use crate::state::document::projection;
use crate::state::model::State;

/// The text of the projection `state.yaml` of `state`: the object `{revision, seq, state}` of
/// [`projection`], rendered by [`render`] (R25); none before the genesis event.
///
/// # Errors
///
/// A failure of the engine when the state holds a fact the contract cannot hold, or when its
/// document is not a JSON object.
pub fn text(state: &State) -> Result<Option<String>, Box<ErrorReport>> {
    let Some(document) = projection(state)? else {
        return Ok(None);
    };
    match serde_json::to_value(document) {
        Ok(Value::Object(members)) => Ok(Some(render(&members))),
        Ok(_) | Err(_) => Err(Box::new(ErrorReport::single(Error::internal(
            "The projection of the state is not a JSON object.",
        )))),
    }
}

/// The warning of a stored projection that differs from the projection of the state, which the
/// writer rewrites (R25, AC22).
#[must_use]
pub fn mismatch() -> Error {
    Error::new(
        PROJECTION_MISMATCH,
        format!(
            "The file {} differed from the projection of the state, as after an edit by hand or \
             an interrupted write; it is written again from the ledger, the source of truth.",
            layout::common_dir_path(layout::PROJECTION).as_str()
        ),
        Pointer::root(),
        Reason::Conflict,
    )
}

/// The YAML text of `document`, under the rule of section Storage.
#[must_use]
pub fn render(document: &Map<String, Value>) -> String {
    let mut out = String::new();
    if document.is_empty() {
        out.push_str("{}\n");
        return out;
    }
    let mut steps = Vec::new();
    push_members(&mut steps, document, 0, false);
    while let Some(Line {
        entry,
        indent,
        first_inline,
    }) = steps.pop()
    {
        if !first_inline {
            pad(&mut out, indent);
        }
        let (value, starts_on_dash) = match entry {
            Entry::Member(key, value) => {
                quoted(&mut out, key);
                out.push(':');
                (value, false)
            }
            Entry::Element(value) => {
                out.push('-');
                (value, true)
            }
        };
        if fits_inline(value) {
            out.push(' ');
            write_inline(&mut out, value);
            out.push('\n');
            continue;
        }
        let inner = indent.saturating_add(2);
        if starts_on_dash {
            // A collection inside a sequence starts on the line of its dash.
            out.push(' ');
        } else {
            out.push('\n');
        }
        match value {
            Value::Object(members) => push_members(&mut steps, members, inner, starts_on_dash),
            Value::Array(items) => push_elements(&mut steps, items, inner, starts_on_dash),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
        }
    }
    out
}

/// One thing to write: a member of a mapping or an element of a sequence.
enum Entry<'a> {
    Member(&'a str, &'a Value),
    Element(&'a Value),
}

/// An entry with its indentation, and whether it starts on the current line, after the dash of
/// the element that holds it.
struct Line<'a> {
    entry: Entry<'a>,
    indent: usize,
    first_inline: bool,
}

/// Pushes the members of `members`, a non-empty mapping, at `indent` spaces, so that they are
/// written in the canonical order of their keys; the first on the current line when
/// `first_inline`.
fn push_members<'a>(
    steps: &mut Vec<Line<'a>>,
    members: &'a Map<String, Value>,
    indent: usize,
    first_inline: bool,
) {
    let mut sorted: Vec<(&String, &Value)> = members.iter().collect();
    sorted.sort_unstable_by(|(a, _), (b, _)| key_order(a, b));
    for (index, (key, value)) in sorted.into_iter().enumerate().rev() {
        steps.push(Line {
            entry: Entry::Member(key, value),
            indent,
            first_inline: first_inline && index == 0,
        });
    }
}

/// Pushes the elements of `items`, a non-empty sequence, at `indent` spaces, so that they are
/// written in their order; the first on the current line when `first_inline`.
fn push_elements<'a>(
    steps: &mut Vec<Line<'a>>,
    items: &'a [Value],
    indent: usize,
    first_inline: bool,
) {
    for (index, item) in items.iter().enumerate().rev() {
        steps.push(Line {
            entry: Entry::Element(item),
            indent,
            first_inline: first_inline && index == 0,
        });
    }
}

/// Whether `c` is written as `\uxxxx` in the projection beyond the escapes of canonical JSON:
/// the C1 controls and U+007F, which YAML 1.2 does not allow in a file but for U+0085; U+0085,
/// U+2028 and U+2029, which a YAML 1.1 reader reads as line breaks; the byte order mark, allowed
/// only at the start of a file; and U+FFFE and U+FFFF, which are not characters of a file
/// (#528, decided by the orchestrator on 2026-12-25).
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

/// Whether `value` is written on one line: a scalar or an empty collection.
fn fits_inline(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.is_empty(),
        Value::Object(members) => members.is_empty(),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => true,
    }
}

/// Writes `value`, which [`fits_inline`].
fn write_inline(out: &mut String, value: &Value) {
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
        Value::Array(_) => out.push_str("[]"),
        Value::Object(_) => out.push_str("{}"),
    }
}

/// Writes `indent` spaces.
fn pad(out: &mut String, indent: usize) {
    out.extend(core::iter::repeat_n(' ', indent));
}

/// The warning of a projection that the storage refused to rewrite, at the `operation` on
/// `path`, relative to the folder `wayloop`, with `detail`, after the events of the write were
/// flushed (R25; #528, decided by the maintainer on 2026-12-27). When `renamed`, the operation
/// failed after the new projection was renamed into place, the flush of its folder: the file
/// holds the projection, which may not be on stable storage; otherwise the file is the previous
/// one, or none (#528, wording corrected after review on 2026-12-27).
#[must_use]
pub fn not_current(operation: &str, path: &str, detail: &str, renamed: bool) -> Error {
    let file = layout::common_dir_path(layout::PROJECTION);
    let failed = layout::common_dir_path(path);
    let message = if renamed {
        format!(
            "The events are recorded and {} holds the projection of the state, but the storage \
             refused the operation {operation} on {} after the file was renamed into place: \
             {detail}. The file may not be on stable storage; the next append rewrites it.",
            file.as_str(),
            failed.as_str()
        )
    } else {
        format!(
            "The events are recorded, but the storage refused the operation {operation} on {} \
             while {} was rewritten: {detail}. The file is the previous projection, or none; the \
             next append rebuilds it from the ledger.",
            failed.as_str(),
            file.as_str()
        )
    };
    Error::new(
        PROJECTION_NOT_CURRENT,
        message,
        Pointer::root(),
        Reason::State,
    )
}

#[cfg(test)]
mod tests;
