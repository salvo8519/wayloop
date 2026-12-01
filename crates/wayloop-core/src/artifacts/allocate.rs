//! The allocation of identifiers (SPEC-0001 R23, Identifiers): the identifier a new artifact of
//! a kind gets is the highest number of that kind found on the default branch (files) and in
//! the tracker (structured blocks and milestone descriptions), plus one. Removed and superseded
//! artifacts count, and a gap is never filled, so an identifier is never used again.
//!
//! Reading the files and the tracker is I/O, done by the adapters; they pass every identifier
//! they found, of every kind, to [`Allocator::new`], which reads the set once and keeps only the
//! highest number of each kind. Each [`Allocator::allocate`] then takes time linear in the
//! length of one identifier, and counts the identifier it gives, so that successive allocations
//! from one set never give one identifier twice.
//!
//! The numbers are compared and incremented as decimal text, as [`next_requirement`] does for
//! requirements (R20): the canonical form of a sequence, `[0-9]{4}|[1-9][0-9]{4,}`, bounds no
//! number, so no integer type bounds the allocator and no allocation overflows. An identifier
//! outside the form of its kind (`TASK-107`, `TASK-00107`) is not counted: the schema of its
//! type refuses it (R14), so a set that passed validation has none.
//!
//! Two branches may still allocate one identifier; the check `identifier_duplicate` of
//! `validate` refuses both carriers before merge (R14, R23), and the branch not yet merged takes
//! a new identifier.
//!
//! [`next_requirement`]: super::next_requirement

use core::cmp::Ordering;
use std::collections::BTreeMap;

use wayloop_schemas::artifact::ArtifactKind;
use wayloop_schemas::artifact_id_format;

use crate::schema::format;

/// The highest number of each kind of a set of identifiers, built once from the set, and the
/// allocator of the next identifier of each kind (SPEC-0001 R23).
#[derive(Debug, Clone, Default)]
pub struct Allocator {
    /// The highest number of each kind found or allocated, ASCII digits without a leading zero
    /// or `0`; a kind with no identifier yet is absent.
    highest: BTreeMap<ArtifactKind, String>,
}

impl Allocator {
    /// The allocator of the identifiers `found` on the default branch and in the tracker, of
    /// every kind, in any order: each is read once and only the highest number of each kind is
    /// kept. An identifier in the form of no kind the allocator numbers is ignored.
    #[must_use]
    pub fn new<I>(found: I) -> Self
    where
        I: IntoIterator,
        I::Item: AsRef<str>,
    {
        let mut allocator = Self::default();
        for id in found {
            let id = id.as_ref();
            let numbered = ArtifactKind::ALL.into_iter().find_map(|kind| {
                format::identifier_number(artifact_id_format(kind), id).map(|n| (kind, n))
            });
            if let Some((kind, number)) = numbered {
                allocator.count(kind, number);
            }
        }
        allocator
    }

    /// The next identifier of `kind`, in its canonical form: the highest number of the kind plus
    /// one, the sequence padded to four digits up to `9999` (`TASK-0010`, `TASK-10000`); the
    /// first of the kind when it has none yet, `0001` for a sequence and `M0` for a milestone
    /// (SPEC-0001, Identifiers). The identifier is counted, so the next call gives the one after
    /// it.
    ///
    /// `None` for a hand-over record, which has no allocator: its identifier
    /// `HANDOVER-<issue>-<k>` is numbered within its issue (SPEC-0001, Identifiers).
    pub fn allocate(&mut self, kind: ArtifactKind) -> Option<String> {
        let number = match self.highest.get(&kind) {
            Some(highest) => incremented(highest),
            None if kind == ArtifactKind::Milestone => "0".to_owned(),
            None => "1".to_owned(),
        };
        let id = format::numbered(artifact_id_format(kind), &number)?;
        self.highest.insert(kind, number);
        Some(id)
    }

    /// Counts `number`, digits without a leading zero or `0`, as a number of `kind`.
    fn count(&mut self, kind: ArtifactKind, number: &str) {
        match self.highest.get_mut(&kind) {
            Some(highest) => {
                if by_value(number, highest) == Ordering::Greater {
                    number.clone_into(highest);
                }
            }
            None => {
                self.highest.insert(kind, number.to_owned());
            }
        }
    }
}

/// The order of two decimal numbers written without a leading zero, or `0`: the longer is the
/// greater, and two of one length compare as text.
pub(super) fn by_value(a: &str, b: &str) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// The decimal number `digits`, ASCII digits without a leading zero or `0`, plus one.
pub(super) fn incremented(digits: &str) -> String {
    let mut bytes: Vec<u8> = digits.bytes().collect();
    let mut carry = true;
    for byte in bytes.iter_mut().rev() {
        if *byte == b'9' {
            *byte = b'0';
        } else {
            *byte += 1;
            carry = false;
            break;
        }
    }
    if carry {
        bytes.insert(0, b'1');
    }
    bytes.into_iter().map(char::from).collect()
}

#[cfg(test)]
mod tests;
