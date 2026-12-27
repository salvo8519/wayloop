//! The value forms that only the payloads of the events use (SPEC-0002, Events; SPEC-0003,
//! Payloads): counts with their unit, the reference to a stored file, the lists sorted by code
//! point without duplicates, and the enums that more than one kind shares. A form that other
//! contracts use too lives in [`value`](crate::value), [`hash`](crate::hash),
//! [`time`](crate::time), [`tokens`](crate::tokens) or [`state`](crate::state).

use std::borrow::Cow;
use std::num::NonZeroU64;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize};

use super::refuse;
use crate::hash::Sha256;
use crate::state::{QuestionCategory, RiskTier};
use crate::value::{
    CommonDirPath, CoverageUnit, ExternalId, IssueNumber, PathPattern, PathPrefix, PolicyName,
    ProjectPath, ToolName, TrackerHandle,
};
use crate::{IssueStep, Reason};

crate::positive_integer! {
    /// The number of an attempt of an issue, from 1, or a number of attempts (SPEC-0002,
    /// Limits and budgets).
    pub struct Attempts;
}

crate::positive_integer! {
    /// A number of turns of an issue, from 1: a turn is one executor step started for the
    /// issue (SPEC-0002, Limits and budgets).
    pub struct Turns;
}

crate::count_integer! {
    /// A number of retries of an executor step, from 0 (SPEC-0002, Limits and budgets).
    pub struct Retries;
}

crate::positive_integer! {
    /// The number of a retry of an executor step, from 1: the retries of the step, the one
    /// recorded included (SPEC-0002 I28).
    pub struct RetryNumber;
}

crate::positive_integer! {
    /// A duration in whole minutes, from 1.
    pub struct Minutes;
}

crate::count_integer! {
    /// A number of changes of the roadmap, from 0: the gates of kind `roadmap_change` waived in
    /// one sprint (SPEC-0002 R67, Limits and budgets).
    pub struct RoadmapChanges;
}

crate::count_integer! {
    /// The turns that a wrong choice would cost to redo, a count of executor steps from 0: the
    /// `redo_turns` of a question of the categories `decision` and `methodology_choice`, and the
    /// threshold `limits.question_min_redo_turns` it is compared with (SPEC-0002 R83, Limits
    /// and budgets). Never the turns of an issue, and never the `cost_if_wrong` of a ruling,
    /// which is a text.
    pub struct RedoTurns;
}

crate::count_integer! {
    /// A number of questions of the categories `decision` and `methodology_choice` of an issue,
    /// from 0 (SPEC-0002 R83, Limits and budgets).
    pub struct Questions;
}

crate::count_integer! {
    /// A number of items of the checklist of an issue, from 0: the items that agents declared for
    /// the issue, which `ISSUE_ITEMS_MAX` bounds (SPEC-0002 R92; #426, decided by the maintainer
    /// on 2026-12-21, Q71).
    pub struct ItemCount;
}

crate::count_integer! {
    /// The turns of the model inside one executor call, a count from 0; never the turns of an
    /// issue (SPEC-0003 R45).
    pub struct ModelTurns;
}

crate::count_integer! {
    /// A duration in whole milliseconds, from 0.
    pub struct DurationMs;
}

crate::count_integer! {
    /// An amount of money in integer micro-units of its currency, from 0: one millionth of a
    /// unit, so `420000` is 0.42 of the currency (SPEC-0003, Common fields).
    pub struct Micros;
}

crate::count_integer! {
    /// A size in bytes, from 0.
    pub struct ByteCount;
}

crate::positive_integer! {
    /// The occurrence of an act on a pull request, from 1: the first close, the second close.
    pub struct Occurrence;
}

crate::positive_integer! {
    /// The number of a part of an observation split by its adapter, or the number of its parts,
    /// from 1 (SPEC-0003 R59).
    pub struct PartNumber;
}

crate::positive_integer! {
    /// The version of the format of the lines of a ledger, from 1 (SPEC-0003 R23).
    pub struct FormatVersion;
}

crate::positive_integer! {
    /// A size limit in bytes, from 1.
    pub struct ByteLimit;
}

/// A file stored once under the git common directory and named by its content (SPEC-0003,
/// Common fields): content larger than an event is never inlined.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StoredFile {
    /// Path of the file relative to the git common directory, for example
    /// `wayloop/blobs/<sha256>`.
    pub file: CommonDirPath,
    /// SHA-256 of the bytes of the file, 64 lower-case hexadecimal digits.
    pub sha256: Sha256,
}

crate::contract_enum! {
    /// How a session or a run is attended, `mode`. It serialises as its identifier.
    pub enum ExecutionMode {
        /// Inside a session of a person, who answers at the terminal.
        InSession = "in_session",
        /// Without a person; questions wait on the tracker.
        Unattended = "unattended",
    }
}

crate::contract_enum! {
    /// The question a verifier answers about a coverage unit, `lens` (SPEC-0003, Coverage and
    /// verification). It serialises as its identifier.
    pub enum Lens {
        /// Is there code that implements the unit, cited by file and line.
        Presence = "presence",
        /// Does that code do what the criterion says, edge cases included.
        Behaviour = "behaviour",
        /// Does a test fail without that code and pass with it.
        Proof = "proof",
    }
}

/// The key that orders the elements of a [`SortedSet`]: a text compared by code point, which
/// is the byte order of UTF-8, for every element but two numbered identifiers, whose key is
/// their number: an identifier of a checklist item (`C9` before `C10`), the order in which the
/// engine assigns them, and an issue number (`#9` before `#10`). An element with several
/// members, such as a hold, is keyed by a tuple of these keys, compared member by member.
pub trait SortKey {
    /// The type of the key.
    type Key<'a>: Ord
    where
        Self: 'a;

    /// The key of the element.
    fn sort_key(&self) -> Self::Key<'_>;
}

/// [`SortKey`] for value forms whose key is their own text.
macro_rules! keyed_by_text {
    ($($name:ty),*) => {
        $(impl SortKey for $name {
            type Key<'a> = &'a str;

            fn sort_key(&self) -> &str {
                self.as_str()
            }
        })*
    };
}

keyed_by_text!(
    ToolName,
    TrackerHandle,
    ProjectPath,
    PathPrefix,
    CoverageUnit,
    ExternalId,
    PolicyName,
    PathPattern
);

/// [`SortKey`] for the enums of the contracts, whose key is their spelling.
macro_rules! keyed_by_id {
    ($($name:ty),*) => {
        $(impl SortKey for $name {
            type Key<'a> = &'a str;

            fn sort_key(&self) -> &str {
                self.id()
            }
        })*
    };
}

keyed_by_id!(RiskTier, QuestionCategory, IssueStep);

/// Issue numbers are ordered by their number, `#9` before `#10` (SPEC-0003, Payloads,
/// `closing_issues` of `pull_request_opened`).
impl SortKey for IssueNumber {
    type Key<'a> = NonZeroU64;

    fn sort_key(&self) -> NonZeroU64 {
        self.get()
    }
}

/// Why a list with a repeated key is not read as a [`SortedSet`].
const REPEATED: &str = "a list sorted by its key holds each key once";

/// Why a list out of order is not read as a [`SortedSet`].
const NOT_SORTED: &str = "a list must be sorted by its key";

/// An entry of a list given to [`SortedSet::sorted`] whose key an earlier entry holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Repeat {
    /// The index of the entry, in the list as given.
    pub index: usize,
    /// The index of the first entry of the same key, in the list as given.
    pub first: usize,
}

/// A list sorted by the key of its elements, without two elements of one key, as the
/// specifications require of approvers, check names, coverage units, paths, path prefixes,
/// tiers, question categories, the entries of the policy keyed by a name or a kind, the status
/// changes of a head and the identifiers of checklist items (SPEC-0002, Events; SPEC-0003,
/// Payloads), and the sets of the contract of the state; the key is compared by code point,
/// and by number for an identifier of an item or an issue number ([`SortKey`]). Its schema is that of the list: JSON Schema cannot
/// state the order, so reading refuses a list in order whose key repeats with the reason
/// `duplicate`, and any other list out of order with the reason `syntax`, which the loader
/// reports with the code `event_schema` (SPEC-0003 AC46; #356, decided by the maintainer on
/// 2026-11-28). It is written `[]` when empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortedSet<T>(Vec<T>);

/// The empty set, of any element type: the derive would require a default element, which an
/// empty list never holds.
impl<T> Default for SortedSet<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T: SortKey> SortedSet<T> {
    /// The list `items` when it is sorted by key without a repeated key; otherwise the reason
    /// of the refusal: `duplicate` for a list in order whose key repeats, `syntax` for a list
    /// out of order.
    ///
    /// # Errors
    ///
    /// The reason, `duplicate` or `syntax`, when `items` is not sorted by key without a repeated
    /// key.
    pub fn new(items: Vec<T>) -> Result<Self, Reason> {
        if items.is_sorted_by(|a, b| a.sort_key() < b.sort_key()) {
            Ok(Self(items))
        } else if items.is_sorted_by(|a, b| a.sort_key() <= b.sort_key()) {
            Err(Reason::Duplicate)
        } else {
            Err(Reason::Syntax)
        }
    }

    /// The set of the list `items` given in any order, sorted by key, the order of a set
    /// carrying no meaning (#537, decided by the maintainer on 2026-12-27), with the first entry
    /// of each key; and every later entry of a key, a [`Repeat`], in the order given, which the
    /// caller refuses. One stable sort, then one scan: the work is that of the sort.
    #[must_use]
    pub fn sorted(items: Vec<T>) -> (Self, Vec<Repeat>) {
        let mut indexed: Vec<(usize, T)> = items.into_iter().enumerate().collect();
        // Stable: the entries of one key keep the order given, so the first is the earliest.
        indexed.sort_by(|(_, a), (_, b)| a.sort_key().cmp(&b.sort_key()));
        let mut repeats = Vec::new();
        let mut kept: Vec<T> = Vec::with_capacity(indexed.len());
        let mut first = 0;
        for (index, item) in indexed {
            match kept.last() {
                Some(earlier) if earlier.sort_key() == item.sort_key() => {
                    repeats.push(Repeat { index, first });
                }
                _ => {
                    first = index;
                    kept.push(item);
                }
            }
        }
        repeats.sort_unstable_by_key(|r| r.index);
        (Self(kept), repeats)
    }

    /// The elements, in order, taken out of the set.
    #[must_use]
    pub fn into_items(self) -> Vec<T> {
        self.0
    }

    /// The elements, in order.
    #[must_use]
    pub fn items(&self) -> &[T] {
        &self.0
    }

    /// Whether no key is in both `self` and `other`: one merge of the two sorted lists, linear in
    /// their lengths.
    #[must_use]
    pub fn is_disjoint(&self, other: &Self) -> bool {
        let (mut a, mut b) = (self.0.iter().peekable(), other.0.iter().peekable());
        while let (Some(x), Some(y)) = (a.peek(), b.peek()) {
            match x.sort_key().cmp(&y.sort_key()) {
                core::cmp::Ordering::Less => {
                    let _next = a.next();
                }
                core::cmp::Ordering::Greater => {
                    let _next = b.next();
                }
                core::cmp::Ordering::Equal => return false,
            }
        }
        true
    }
}

impl<T: Serialize> Serialize for SortedSet<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de, T: SortKey + Deserialize<'de>> Deserialize<'de> for SortedSet<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let items = Vec::<T>::deserialize(deserializer)?;
        Self::new(items).map_err(|reason| {
            let why = if reason == Reason::Duplicate {
                REPEATED
            } else {
                NOT_SORTED
            };
            refuse(reason, why)
        })
    }
}

impl<T: JsonSchema> JsonSchema for SortedSet<T> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        format!("SortedSet_{}", T::schema_name()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        Vec::<T>::json_schema(generator)
    }
}
