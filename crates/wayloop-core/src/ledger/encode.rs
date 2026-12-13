//! Finishing the events to append (SPEC-0002 R1; SPEC-0003 R2, R29, R58 to R60, Hashing rule).
//!
//! `decide` builds each event without its `seq`, `prev_hash` and `hash`; [`finish`] numbers the
//! events from the last event of the ledger, chains them, checks that every number is an
//! integer within `SAFE_INTEGER`, checks the size of each line against the line limit before it
//! hashes it, and writes the line: the canonical JSON of the event followed by one line feed.
//! The hash is the SHA-256 of the canonical JSON of the event without its `hash` member
//! ([`event_hash`]); the canonical JSON and the SHA-256 are those of the core
//! ([`crate::canonical`], [`crate::sha256`]), never a second implementation.

use core::convert::Infallible;

use serde_json::{Map, Value};

use wayloop_schemas::KeptErrors;
use wayloop_schemas::event::Seq;
use wayloop_schemas::event::values::ByteLimit;
use wayloop_schemas::hash::{Revision, Sha256};
use wayloop_schemas::number::{integer, is_safe};

use super::{EVENT_SCHEMA, EVENT_TOO_LARGE, line_limit, member};
use crate::canonical::canonical_json;
use crate::sha256::sha256;
use crate::{Error, ErrorReport, Pointer, Reason};

/// The bytes that the member `hash` and the final line feed add to the canonical JSON of an
/// event without `hash`: the comma before or after the member, the key in quotes, the colon,
/// the digest in quotes and the line feed. An event always has other members, so the comma is
/// always written.
const HASH_AND_LINE_FEED_BYTES: usize =
    1 + (member::HASH.len() + 2) + 1 + (Sha256::TEXT_LEN + 2) + 1;

/// The last event of a ledger, from which the next event is finished: its `seq` and its `hash`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Last {
    /// The position of the event in the ledger.
    pub seq: Seq,
    /// The hash of the event: the revision of the ledger (SPEC-0004 R12).
    pub hash: Sha256,
}

impl Last {
    /// The revision of the ledger whose last event this is.
    #[must_use]
    pub fn revision(&self) -> Revision {
        Revision::new(self.hash.clone())
    }

    /// The `seq` of the event after this one; `None` past the greatest `u64`.
    #[must_use]
    pub fn next_seq(&self) -> Option<Seq> {
        self.seq.get().checked_add(1).map(Seq::new)
    }
}

/// The `prev_hash` of the genesis event: 64 zeros (SPEC-0003 R2).
#[must_use]
pub fn genesis_prev_hash() -> Sha256 {
    Sha256::from_digest(&[0; Sha256::DIGEST_LEN])
}

/// An event finished to be appended: its position, its hash and its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    last: Last,
    line: String,
}

impl Finished {
    /// The position and the hash of the event, from which the next one is finished.
    #[must_use]
    pub const fn last(&self) -> &Last {
        &self.last
    }

    /// The line of the event: its canonical JSON, `hash` included, and one line feed
    /// (SPEC-0003 R59).
    #[must_use]
    pub fn line(&self) -> &str {
        &self.line
    }
}

/// The hash of `event`: the SHA-256, in lower-case hexadecimal, of the canonical JSON of the
/// event without its member `hash` (SPEC-0003 R58). Any `hash` the event holds is left out, so
/// the hash of a stored event is computed from the event as stored.
#[must_use]
pub fn event_hash(event: &Map<String, Value>) -> Sha256 {
    let mut body = event.clone();
    body.remove(member::HASH);
    hash_of(&canonical_json(&Value::Object(body)))
}

/// The SHA-256 of the UTF-8 bytes of `canonical`.
fn hash_of(canonical: &str) -> Sha256 {
    Sha256::from_digest(&sha256(canonical.as_bytes()))
}

/// The events `drafts` finished in order after `last`, the last event of the ledger, or from the
/// genesis event when the ledger has none (SPEC-0002 R1): each gets the next `seq`, the
/// `prev_hash` of the hash of the event before it (64 zeros for the genesis event), and its
/// `hash`; any `seq`, `prev_hash` or `hash` a draft holds is replaced. Before an event is hashed
/// its numbers are checked by value (SPEC-0003 R29), so that `1.0` and `1e3` are written `1`
/// and `1000`, and its line is measured against `limit`, the line limit of the ledger, its final
/// line feed included (R59); the genesis event, finished when there is no `last`, is measured
/// against the bound of [`line_limit`], as the reader measures it. The work is linear in the size
/// of the drafts.
///
/// # Errors
///
/// The report of the first draft refused, with pointers relative to that draft: [`EVENT_SCHEMA`]
/// with the reason `type` at each number whose value is not an integer and `range` at each
/// integer beyond `SAFE_INTEGER` in magnitude; otherwise [`EVENT_TOO_LARGE`] with the reason
/// `length` at the root when its line would exceed `limit`. A failure of the engine when the
/// `seq` would pass the greatest `u64`.
pub fn finish(
    drafts: Vec<Map<String, Value>>,
    last: Option<&Last>,
    limit: ByteLimit,
) -> Result<Vec<Finished>, Box<ErrorReport>> {
    let count = drafts.len();
    let mut finished: Vec<Finished> = Vec::with_capacity(count);
    for (index, mut event) in drafts.into_iter().enumerate() {
        let before = finished.last().map(Finished::last).or(last);
        let (seq, prev_hash) = match before {
            None => (Seq::new(0), genesis_prev_hash()),
            Some(before) => {
                let seq = before.next_seq().ok_or_else(|| {
                    Box::new(ErrorReport::single(Error::internal(
                        "The ledger holds the greatest sequence number: no event follows it.",
                    )))
                })?;
                (seq, before.hash.clone())
            }
        };
        let place = format!("event {} of the {count} to append", index.saturating_add(1));
        event.remove(member::HASH);
        event.insert(member::SEQ.to_owned(), seq.get().into());
        event.insert(member::PREV_HASH.to_owned(), prev_hash.as_str().into());
        let mut event = Value::Object(event);
        if let Some(report) = placed(integer_errors(&event), &place).into_report() {
            return Err(Box::new(report));
        }
        let body = canonical_json(&event);
        let bytes = body.len().saturating_add(HASH_AND_LINE_FEED_BYTES);
        let limit = line_limit(before.map(|_| limit.get().get()));
        if u64::try_from(bytes).map_or(true, |bytes| bytes > limit) {
            let message = format!(
                "The line of the {place} takes {bytes} bytes, more than the line limit of the \
                 ledger, {limit} bytes."
            );
            let error = Error::new(EVENT_TOO_LARGE, message, Pointer::root(), Reason::Length);
            return Err(Box::new(ErrorReport::single(error)));
        }
        let hash = hash_of(&body);
        if let Value::Object(members) = &mut event {
            members.insert(member::HASH.to_owned(), hash.as_str().into());
        }
        let mut line = canonical_json(&event);
        line.push('\n');
        debug_assert_eq!(line.len(), bytes, "the measure of a line is its length");
        finished.push(Finished {
            last: Last { seq, hash },
            line,
        });
    }
    Ok(finished)
}

/// `errors` with each message naming `place`, the event of the drafts they belong to.
fn placed(errors: KeptErrors, place: &str) -> KeptErrors {
    let (kept, counted) = errors.into_parts();
    let mut out = KeptErrors::default();
    for error in kept {
        let message = format!("{} ({place})", error.message());
        out.push(error.with_message(message));
    }
    // `out` holds as many errors as `errors` kept, so it is full whenever a count follows.
    let counted_all = out.omit(counted);
    debug_assert!(counted_all, "the errors counted follow a full list");
    out
}

/// One step of the walk of [`integer_errors`].
enum Visit<'a> {
    /// A value, entered through the key or the index of its parent, or the root.
    Value(&'a Value, Option<Step<'a>>),
    /// The end of a value entered through a step: the pointer leaves it.
    Leave,
}

/// The key or the index through which a value is entered.
enum Step<'a> {
    Key(&'a str),
    Index(usize),
}

/// The errors of the numbers of `value` read by value (SPEC-0003 R29; plan of SPEC-0001,
/// Numbers): [`EVENT_SCHEMA`] with the reason `type` at a number whose value is not an integer
/// and `range` at an integer beyond `SAFE_INTEGER` in magnitude, in document order, the first
/// ones kept and the others counted.
#[must_use]
pub fn integer_errors(value: &Value) -> KeptErrors {
    let mut errors = KeptErrors::default();
    refused_numbers(value, |pointer, reason, message| {
        let Ok(()) = errors.push_with(|| {
            Ok::<_, Infallible>(Error::new(EVENT_SCHEMA, message, pointer.clone(), reason))
        });
    });
    errors
}

/// Calls `refused` with the pointer, the reason and the message of each number of `value` that
/// the rule of numbers refuses (SPEC-0003 R29), in document order: `type` for a number whose
/// value is not an integer, `range` for an integer beyond `SAFE_INTEGER` in magnitude. The walk
/// keeps a stack of its own and one pointer that it extends and shortens as it enters and
/// leaves a value, so the work is linear in the size of `value` whatever its depth; the caller
/// copies the pointer only for an error it keeps.
pub(crate) fn refused_numbers(
    value: &Value,
    mut refused: impl FnMut(&Pointer, Reason, &'static str),
) {
    let mut pointer = Pointer::root();
    let mut stack = vec![Visit::Value(value, None)];
    while let Some(visit) = stack.pop() {
        let (value, step) = match visit {
            Visit::Leave => {
                pointer.pop();
                continue;
            }
            Visit::Value(value, step) => (value, step),
        };
        if let Some(step) = step {
            match step {
                Step::Key(key) => pointer.push(key),
                Step::Index(index) => pointer.push_index(index),
            }
            stack.push(Visit::Leave);
        }
        match value {
            Value::Number(_) => match integer(value) {
                None => refused(&pointer, Reason::Type, "The number is not an integer."),
                Some(n) if !is_safe(n) => refused(
                    &pointer,
                    Reason::Range,
                    "The integer is beyond 2^53 - 1 in magnitude, the range in which a double \
                     holds every integer exactly.",
                ),
                Some(_) => {}
            },
            Value::Array(items) => stack.extend(
                items
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(index, item)| Visit::Value(item, Some(Step::Index(index)))),
            ),
            // The members of a `Map` are in the byte order of their keys.
            Value::Object(members) => stack.extend(
                members
                    .iter()
                    .rev()
                    .map(|(key, member)| Visit::Value(member, Some(Step::Key(key)))),
            ),
            Value::Null | Value::Bool(_) | Value::String(_) => {}
        }
    }
}
