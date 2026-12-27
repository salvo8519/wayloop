//! The value forms of the contracts (ADR 0030 G1): one type per form, used wherever the form
//! appears.
//!
//! - A text in a named format ([`BriefId`], [`ProjectPath`], [`PathPrefix`], [`LanguageTag`],
//!   [`TrackerHandle`], [`PolicyName`]) is written with
//!   [`formatted_text!`](crate::formatted_text!): a string whose schema carries the format of
//!   [`Format`], checked by the core.
//! - An integer from 1 ([`IssueNumber`], [`MilestoneNumber`], [`Line`], [`AdrNumber`],
//!   [`SchemaVersion`]) is written with [`positive_integer!`](crate::positive_integer!): it is
//!   read by value, so `3.0` is `3` (see [`crate::number`]), as the interpreter reads it.
//! - [`Text`] is a prose text of at least one character; a name rather than prose has its own
//!   type ([`RoleName`], [`ToolName`], and [`PolicyName`] in its format), with no language.
//!
//! Their schemas are inlined where they are used, with the description of the member that uses
//! them; the description of the type is kept for the elements of a list. A value read into
//! these types has passed its schema first (ADR 0030 G1): reading checks the type of the value,
//! not its format, which the interpreter has checked with every error in one pass.

use core::num::NonZeroU64;

use schemars::Schema;
use serde_json::{Map, Value};

use crate::Format;
use crate::number::{integer, is_counter, is_safe, is_sequence};

#[doc(hidden)]
pub mod __private {
    pub use schemars;
    pub use serde;
    pub use serde_json;
}

/// The schema of an integer from 1, up to `max` when given, with its `description`.
#[doc(hidden)]
#[must_use]
pub fn positive_schema(description: &str, max: Option<u64>) -> Schema {
    let mut schema = Map::new();
    schema.insert("description".to_owned(), description.into());
    schema.insert("minimum".to_owned(), 1.into());
    if let Some(max) = max {
        schema.insert("maximum".to_owned(), max.into());
    }
    schema.insert("type".to_owned(), "integer".into());
    Schema::from(schema)
}

/// The text of a JSON string; `None` for any other value.
#[doc(hidden)]
#[must_use]
pub fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

/// An integer from 1 to [`SAFE_INTEGER`](crate::number::SAFE_INTEGER), and to `max` when given,
/// read by value: `3.0` is `3`; `None` for any other value, as the interpreter refuses an
/// integer beyond that range.
#[doc(hidden)]
#[must_use]
pub fn positive(value: &Value, max: Option<u64>) -> Option<NonZeroU64> {
    integer(value)
        .filter(|n| is_safe(*n))
        .and_then(|n| u64::try_from(n).ok())
        .filter(|n| max.is_none_or(|max| *n <= max))
        .and_then(NonZeroU64::new)
}

/// A text in a named format of the contracts, from its doc comment and its [`Format`].
///
/// ```
/// wayloop_schemas::formatted_text! {
///     /// A path of the project.
///     pub struct Where = wayloop_schemas::Format::ProjectPath;
/// }
/// let read: Where = serde_json::from_str(r#""plan/a.yaml""#).unwrap();
/// assert_eq!(read.as_str(), "plan/a.yaml");
/// assert_eq!(serde_json::to_string(&Where::new("b")).unwrap(), r#""b""#);
/// ```
///
/// The type derives `Debug`, `Clone`, `PartialEq`, `Eq`, `PartialOrd`, `Ord` and `Hash`, and gets
/// `new()`, `as_str()`, `into_string()`, `Display`, `Serialize` and `Deserialize` as its
/// string, and an inlined `JsonSchema`: a string in the format, whose description is the doc
/// comment.
#[macro_export]
macro_rules! formatted_text {
    (
        $(#[doc = $doc:literal])*
        $vis:vis struct $name:ident = $format:expr;
    ) => {
        $(#[doc = $doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        $vis struct $name(::std::string::String);

        impl $name {
            /// The value `text`, as written; its format is checked by the schema.
            #[must_use]
            pub fn new(text: impl ::core::convert::Into<::std::string::String>) -> Self {
                Self(text.into())
            }

            /// The text as written.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// The text as written, moved out of the value.
            #[must_use]
            pub fn into_string(self) -> ::std::string::String {
                self.0
            }
        }

        $crate::__value_traits!($name, $crate::value::text, "expected a string");

        $crate::__inline_schema!(
            $name,
            $crate::contract::rules::formatted($format, concat!($($doc, "\n"),*))
        );
    };
}

/// An integer from 1 of the contracts, from its doc comment, with an optional inclusive upper
/// bound written `<= <max>`, a plain decimal literal such as `10`: the message of a refusal
/// copies it as written.
///
/// ```
/// wayloop_schemas::positive_integer! {
///     /// A count of apples, from 1.
///     pub struct Apples;
/// }
/// let read: Apples = serde_json::from_str("3.0").unwrap();
/// assert_eq!(read.get().get(), 3);
/// assert_eq!(Apples::MAX, None);
/// let refused = serde_json::from_str::<Apples>("0").unwrap_err().to_string();
/// assert!(refused.starts_with("expected an integer from 1"), "{refused}");
/// assert!(serde_json::from_str::<Apples>("1.5").is_err());
///
/// wayloop_schemas::positive_integer! {
///     /// A score, from 1 to 5.
///     pub struct Score <= 5;
/// }
/// assert!(serde_json::from_str::<Score>("5").is_ok());
/// let refused = serde_json::from_str::<Score>("6").unwrap_err().to_string();
/// assert!(refused.starts_with("expected an integer from 1 to 5"), "{refused}");
/// ```
///
/// A bound below 1 is refused when the type is compiled:
///
/// ```compile_fail
/// wayloop_schemas::positive_integer! {
///     /// Nothing fits.
///     pub struct Never <= 0;
/// }
/// ```
///
/// The type derives `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`, `PartialOrd`, `Ord` and
/// `Hash`, and gets `MAX`, its upper bound when it has one; `new()`, `get()`, `Display`,
/// `Serialize` as its number, `Deserialize` that reads an integer by value within its bounds,
/// and an inlined `JsonSchema`: an integer from 1, with its `maximum` when bounded, whose
/// description is the doc comment.
#[macro_export]
macro_rules! positive_integer {
    (@define [$($doc:literal),*] $vis:vis $name:ident, $max:expr, $expected:expr) => {
        $(#[doc = $doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        $vis struct $name(::core::num::NonZeroU64);

        impl $name {
            /// The number `n`.
            #[must_use]
            pub const fn new(n: ::core::num::NonZeroU64) -> Self {
                Self(n)
            }

            /// The number.
            #[must_use]
            pub const fn get(self) -> ::core::num::NonZeroU64 {
                self.0
            }

            /// The inclusive upper bound; `None` when the number has none.
            pub const MAX: ::core::option::Option<u64> = $max;

            /// The number `value` holds, read by value, within the bounds of the type.
            fn read(
                value: &$crate::value::__private::serde_json::Value,
            ) -> ::core::option::Option<::core::num::NonZeroU64> {
                $crate::value::positive(value, Self::MAX)
            }
        }

        $crate::__value_traits!($name, $name::read, $expected);

        $crate::__inline_schema!(
            $name,
            $crate::value::positive_schema(concat!($($doc, "\n"),*), $name::MAX)
        );
    };
    (
        $(#[doc = $doc:literal])*
        $vis:vis struct $name:ident;
    ) => {
        $crate::positive_integer!(
            @define [$($doc),*] $vis $name,
            ::core::option::Option::None,
            "expected an integer from 1"
        );
    };
    (
        $(#[doc = $doc:literal])*
        $vis:vis struct $name:ident <= $max:literal;
    ) => {
        const _: () = ::core::assert!($max >= 1, "the bound of a positive integer is at least 1");

        $crate::positive_integer!(
            @define [$($doc),*] $vis $name,
            ::core::option::Option::Some($max),
            ::core::concat!("expected an integer from 1 to ", ::core::stringify!($max))
        );
    };
}

/// The schema of an integer from 0, with its `description`.
#[doc(hidden)]
#[must_use]
pub fn count_schema(description: &str) -> Schema {
    let mut schema = Map::new();
    schema.insert("description".to_owned(), description.into());
    schema.insert("minimum".to_owned(), 0.into());
    schema.insert("type".to_owned(), "integer".into());
    Schema::from(schema)
}

/// An integer from 0 to [`SAFE_INTEGER`](crate::number::SAFE_INTEGER), read by value: `3.0` is
/// `3`; `None` for any other value, as the interpreter refuses an integer beyond that range.
#[doc(hidden)]
#[must_use]
pub fn count(value: &Value) -> Option<u64> {
    integer(value)
        .filter(|n| is_safe(*n))
        .and_then(|n| u64::try_from(n).ok())
}

/// A count of the contracts, an integer from 0, from its doc comment, which states its unit.
///
/// ```
/// wayloop_schemas::count_integer! {
///     /// A count of pears, from 0.
///     pub struct Pears;
/// }
/// let read: Pears = serde_json::from_str("0.0").unwrap();
/// assert_eq!(read.get(), 0);
/// assert_eq!(Pears::new(3).to_string(), "3");
/// assert_eq!(serde_json::to_string(&Pears::new(3)).unwrap(), "3");
/// let refused = serde_json::from_str::<Pears>("-1").unwrap_err().to_string();
/// assert!(refused.starts_with("expected an integer from 0"), "{refused}");
/// assert!(serde_json::from_str::<Pears>("1.5").is_err());
/// ```
///
/// Two counts never convert into each other:
///
/// ```compile_fail,E0308
/// wayloop_schemas::count_integer! {
///     /// A count of pears, from 0.
///     pub struct Pears;
/// }
/// wayloop_schemas::count_integer! {
///     /// A count of plums, from 0.
///     pub struct Plums;
/// }
/// let plums: Plums = Pears::new(3);
/// ```
///
/// The type derives `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`, `Hash`
/// and `Default` (zero), and gets `new()`, `get()`, `Display`, `Serialize` as its number,
/// `Deserialize` that reads an integer by value from 0 to the safe range, and an inlined
/// `JsonSchema`: an integer from 0 whose description is the doc comment.
#[macro_export]
macro_rules! count_integer {
    (
        $(#[doc = $doc:literal])*
        $vis:vis struct $name:ident;
    ) => {
        $(#[doc = $doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
        $vis struct $name(u64);

        impl $name {
            /// The count `n`.
            #[must_use]
            pub const fn new(n: u64) -> Self {
                Self(n)
            }

            /// The count.
            #[must_use]
            pub const fn get(self) -> u64 {
                self.0
            }
        }

        $crate::__value_traits!($name, $crate::value::count, "expected an integer from 0");

        $crate::__inline_schema!($name, $crate::value::count_schema(concat!($($doc, "\n"),*)));
    };
}

/// `Display` and `Serialize` of a value form, those of the value it wraps; `Deserialize`,
/// which reads a JSON value and keeps it when `read` gives the wrapped value, refusing it with
/// `expected` otherwise; and [`Found`](crate::Found), the value as it serialises, so that every
/// value form can be the shape of the member `found` of an error.
#[doc(hidden)]
#[macro_export]
macro_rules! __value_traits {
    ($name:ident, $read:path, $expected:expr) => {
        impl ::core::fmt::Display for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                ::core::fmt::Display::fmt(&self.0, f)
            }
        }

        impl $crate::value::__private::serde::Serialize for $name {
            fn serialize<S: $crate::value::__private::serde::Serializer>(
                &self,
                serializer: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                $crate::value::__private::serde::Serialize::serialize(&self.0, serializer)
            }
        }

        impl<'de> $crate::value::__private::serde::Deserialize<'de> for $name {
            fn deserialize<D: $crate::value::__private::serde::Deserializer<'de>>(
                deserializer: D,
            ) -> ::core::result::Result<Self, D::Error> {
                let value: $crate::value::__private::serde_json::Value =
                    $crate::value::__private::serde::Deserialize::deserialize(deserializer)?;
                $read(&value).map(Self).ok_or_else(|| {
                    <D::Error as $crate::value::__private::serde::de::Error>::custom($expected)
                })
            }
        }

        impl $crate::Found for $name {
            fn found(&self) -> $crate::value::__private::serde_json::Value {
                $crate::value::Plain::plain(&self.0)
            }
        }
    };
}

/// A text form whose reading checks its form, for a newtype of a `String` that defines
/// `accepts(&str) -> bool`, the check of its named format: `parse()`, the value of a text in the
/// form; `as_str()`, the text as written; `read()`, the value a JSON string in the form holds;
/// and the traits of [`__value_traits!`](crate::__value_traits!), refusing any other value with
/// `expected`. Unlike the other value forms, no value out of its form enters the core, whatever
/// the path it comes by.
#[doc(hidden)]
#[macro_export]
macro_rules! __checked_text {
    ($name:ident, $expected:expr) => {
        impl $name {
            /// The value written `text`; `None` when it is not in the form of the type.
            #[must_use]
            pub fn parse(text: &str) -> ::core::option::Option<Self> {
                Self::accepts(text).then(|| Self(text.to_owned()))
            }

            /// The text as written.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// The value `value` holds, when it is a string in the form of the type.
            fn read(
                value: &$crate::value::__private::serde_json::Value,
            ) -> ::core::option::Option<Self> {
                value.as_str().and_then(Self::parse)
            }

            /// The text of the value `value` holds; the reader of the type itself.
            fn read_text(
                value: &$crate::value::__private::serde_json::Value,
            ) -> ::core::option::Option<::std::string::String> {
                Self::read(value).map(|read| read.0)
            }
        }

        $crate::__value_traits!($name, $name::read_text, $expected);
    };
}

/// The JSON value of what a value form wraps, as it serialises: the value of the form as the
/// member `found` of an error carries it (ADR 0009 C3, as amended on 2026-11-25).
#[doc(hidden)]
pub trait Plain {
    /// The value, as written.
    fn plain(&self) -> Value;
}

impl Plain for String {
    fn plain(&self) -> Value {
        Value::String(self.clone())
    }
}

impl Plain for NonZeroU64 {
    fn plain(&self) -> Value {
        self.get().into()
    }
}

impl Plain for u64 {
    fn plain(&self) -> Value {
        (*self).into()
    }
}

/// `JsonSchema` of a value form: inlined where it is used, with the `schema` given.
#[doc(hidden)]
#[macro_export]
macro_rules! __inline_schema {
    ($name:ident, $schema:expr) => {
        impl $crate::value::__private::schemars::JsonSchema for $name {
            fn inline_schema() -> bool {
                true
            }

            fn schema_name() -> ::std::borrow::Cow<'static, str> {
                ::std::borrow::Cow::Borrowed(stringify!($name))
            }

            fn json_schema(
                _: &mut $crate::value::__private::schemars::SchemaGenerator,
            ) -> $crate::value::__private::schemars::Schema {
                $schema
            }
        }
    };
}

crate::formatted_text! {
    /// Identifier of a brief: `BRIEF-` and four digits, or five or more without a leading zero,
    /// for example `BRIEF-0001` (SPEC-0001, Identifiers).
    pub struct BriefId = Format::BriefId;
}

crate::formatted_text! {
    /// Identifier of a council report: `COUNCIL-` and four digits, or five or more without a
    /// leading zero, for example `COUNCIL-0001`.
    pub struct CouncilId = Format::CouncilId;
}

crate::formatted_text! {
    /// Identifier of a brief or of a council report, the subject of a gate issue:
    /// `BRIEF-<seq>` or `COUNCIL-<seq>`, for example `BRIEF-0001` or `COUNCIL-0001`.
    pub struct BriefOrCouncilId = Format::BriefOrCouncilId;
}

crate::formatted_text! {
    /// Identifier of a gate issue: `GATE-` and four digits, or five or more without a leading
    /// zero, for example `GATE-0001`.
    pub struct GateId = Format::GateId;
}

crate::formatted_text! {
    /// Identifier of a milestone: `M` and a number from 0 without a leading zero, for example
    /// `M0` or `M12`; it records the order of creation, not of delivery.
    pub struct MilestoneId = Format::MilestoneId;
}

crate::formatted_text! {
    /// Identifier of an epic: `EPIC-` and four digits, or five or more without a leading zero,
    /// for example `EPIC-0003`.
    pub struct EpicId = Format::EpicId;
}

crate::formatted_text! {
    /// Identifier of a user story: `STORY-` and four digits, or five or more without a leading
    /// zero, for example `STORY-0042`.
    pub struct StoryId = Format::StoryId;
}

crate::formatted_text! {
    /// Identifier of a living specification: `SPEC-` and four digits, or five or more without a
    /// leading zero, for example `SPEC-0003`.
    pub struct SpecId = Format::SpecId;
}

crate::formatted_text! {
    /// Identifier of a change delta: `CHANGE-` and four digits, or five or more without a
    /// leading zero, for example `CHANGE-0012`.
    pub struct ChangeId = Format::ChangeId;
}

crate::formatted_text! {
    /// Identifier of a task: `TASK-` and four digits, or five or more without a leading zero,
    /// for example `TASK-0107`.
    pub struct TaskId = Format::TaskId;
}

crate::formatted_text! {
    /// Identifier of a hand-over record: `HANDOVER-`, the number of the issue worked, `-` and
    /// the number of the hand-over within that issue, both from 1 without a leading zero, for
    /// example `HANDOVER-12-3`.
    pub struct HandoverId = Format::HandoverId;
}

crate::formatted_text! {
    /// Identifier of a requirement of a living specification: `R` and a number from 1 without
    /// a leading zero, for example `R2`.
    pub struct RequirementId = Format::RequirementId;
}

crate::formatted_text! {
    /// Identifier of an acceptance criterion within its artifact: `AC` and a number from 1
    /// without a leading zero, for example `AC1`.
    pub struct CriterionId = Format::CriterionId;
}

crate::formatted_text! {
    /// Identifier of a decision of a council report: `D` and a number from 1 without a leading
    /// zero, for example `D3`, cited as `COUNCIL-<seq> D3`.
    pub struct DecisionId = Format::DecisionId;
}

crate::formatted_text! {
    /// Identifier of a question within its artifact: `Q` and a number from 1 without a leading
    /// zero, for example `Q1`.
    pub struct QuestionId = Format::QuestionId;
}

crate::formatted_text! {
    /// The capability of a living specification, the slug of its folder: lower-case words of
    /// `a` to `z` and `0` to `9` joined by single hyphens, for example `time-entries`.
    pub struct Capability = Format::Capability;
}

crate::formatted_text! {
    /// A name of the project policy, an identifier rather than prose: a type of commits, a scope
    /// or an area, one lower-case word of ASCII letters, digits and hyphens that starts with a
    /// letter, of at most 32 characters, for example `feat` or `area-2` (SPEC-0001, Project
    /// policy).
    pub struct PolicyName = Format::PolicyName;
}

crate::formatted_text! {
    /// A calendar date, `YYYY-MM-DD` (RFC 3339 `full-date`), for example `2027-03-31`.
    pub struct Date = Format::Date;
}

crate::formatted_text! {
    /// A date and a time in UTC, RFC 3339 with the suffix `Z`, for example
    /// `2027-01-15T17:42:00Z`.
    pub struct UtcDateTime = Format::UtcDateTime;
}

crate::formatted_text! {
    /// Path of a repository file relative to the root of the project, in one spelling: segments
    /// joined by `/`, none empty, `.` or `..`; no leading `/`, no `\` and no drive letter, so
    /// that it never leaves the project.
    pub struct ProjectPath = Format::ProjectPath;
}

impl ProjectPath {
    /// Whether `text` is a path of the project in its one spelling: segments joined by `/`,
    /// none empty, `.` or `..`; no `\` and no drive letter (`C:`) at the start: the check of the
    /// formats `project-path`, `common-dir-path` and `path-prefix` in the core, kept beside the
    /// type so that the rule has one source (ADR 0030).
    #[must_use]
    pub fn accepts(text: &str) -> bool {
        let drive = matches!(text.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic());
        !drive
            && !text.contains('\\')
            && text
                .split('/')
                .all(|segment| !matches!(segment, "" | "." | ".."))
    }
}

crate::formatted_text! {
    /// Path of a file relative to the git common directory, where the ledger, its segments and
    /// its quarantine are stored, in one spelling: segments joined by `/`, none empty, `.` or
    /// `..`; no leading `/`, no `\` and no drive letter, so that it never leaves that directory
    /// (SPEC-0003, Storage). It is not a path of the project.
    pub struct CommonDirPath = Format::CommonDirPath;
}

crate::formatted_text! {
    /// A prefix of paths of the project that the policy marks as security-sensitive (SPEC-0002
    /// R66; SPEC-0021, path patterns, prefixes in M1): a path of the project, or a folder
    /// written as one and a trailing `/`, for example `.github/` or `wayloop.toml`; no leading
    /// `/`, no `\`, no empty, `.` or `..` segment and no drive letter, so that it never leaves
    /// the project. A changed path matches it when the path begins with it (#415, decided by
    /// the maintainer on 2026-11-30).
    pub struct PathPrefix = Format::PathPrefix;
}

crate::formatted_text! {
    /// Identifier of a session, `session-<ledger>-<YYYY-MM-DD>-<NN>`: the first eight digits of
    /// the `ledger_id`, the UTC date of its `session_started` event and its number on that
    /// date, from 1 with at least two digits, for example `session-5b0c7a1e-2027-01-15-01`
    /// (SPEC-0003 R47).
    pub struct SessionId = Format::SessionId;
}

crate::formatted_text! {
    /// A BCP 47 language tag: a language of 2 or 3 letters, then optionally a script of 4
    /// letters, a region of 2 letters or 3 digits, and variants, joined by hyphens, for example
    /// `it`, `en-GB` or `zh-Hant-TW`.
    pub struct LanguageTag = Format::LanguageTag;
}

crate::formatted_text! {
    /// A tracker handle, the one spelling of a person: `@` followed by the user name of the
    /// tracker in lower case, 1 to 39 lower-case letters, digits or single hyphens, not starting
    /// or ending with a hyphen, for example `@example-owner`.
    pub struct TrackerHandle = Format::TrackerHandle;
}

/// The most characters of the user name of a [`TrackerHandle`], after its `@`.
pub const TRACKER_USER_MAX_CHARS: usize = 39;

impl TrackerHandle {
    /// Whether `text` is a tracker handle: `@`, then 1 to [`TRACKER_USER_MAX_CHARS`] lower-case
    /// ASCII letters, digits or single hyphens, none at either end. A person has one spelling,
    /// so a handle in upper case is refused (#356, decided by the maintainer on 2026-11-28). The
    /// format checker of the core and the reading of an actor of kind `person` call it.
    #[must_use]
    pub fn accepts(text: &str) -> bool {
        text.strip_prefix('@').is_some_and(|name| {
            (1..=TRACKER_USER_MAX_CHARS).contains(&name.len())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                && !name.starts_with('-')
                && !name.ends_with('-')
                && !name.contains("--")
        })
    }
}

crate::formatted_text! {
    /// A coverage unit, one acceptance criterion of an active requirement:
    /// `<spec>/<requirement>/<criterion>`, the sequence of the specification (four digits, or
    /// five or more without a leading zero), `R` and a number from 1, `AC` and a number from 1,
    /// for example `0009/R6/AC3` (SPEC-0003, Coverage and verification).
    pub struct CoverageUnit = Format::CoverageUnit;
}

impl CoverageUnit {
    /// Whether `text` is a coverage unit, `<spec>/R<k>/AC<k>`: a requirement of a specification
    /// ([`RequirementRef`]), then `/AC` and a number from 1. The check of the format
    /// `coverage-unit` in the core, kept beside the type so that the rule has one source
    /// (ADR 0030).
    #[must_use]
    pub fn accepts(text: &str) -> bool {
        split_unit(text).is_some_and(|(requirement, criterion)| {
            is_requirement(requirement) && criterion.strip_prefix("AC").is_some_and(is_counter)
        })
    }

    /// The requirement `<spec>/R<k>` of the unit, the text before its criterion, as `0009/R6`
    /// for `0009/R6/AC3`: split where [`CoverageUnit::accepts`] splits it, so that the coverage
    /// of a task groups its units by requirement under the same rule. A text without `/`, which
    /// the schema of its event refuses before it reaches the state, is its own requirement.
    #[must_use]
    pub fn requirement(&self) -> &str {
        let text = self.as_str();
        split_unit(text).map_or(text, |(requirement, _)| requirement)
    }
}

/// A coverage unit split into its requirement and its criterion, at its last `/`.
fn split_unit(text: &str) -> Option<(&str, &str)> {
    text.rsplit_once('/')
}

/// Whether `text` is a requirement of a specification, `<spec>/R<k>`: the sequence of the
/// specification (four digits, or five or more without a leading zero), `/R` and a number from
/// 1 (SPEC-0003, Coverage and verification).
fn is_requirement(text: &str) -> bool {
    text.split_once('/').is_some_and(|(spec, requirement)| {
        is_sequence(spec) && requirement.strip_prefix('R').is_some_and(is_counter)
    })
}

crate::formatted_text! {
    /// A requirement that an item of a checklist meets: a whole requirement of a specification,
    /// `<spec>/R<k>`, or one of its acceptance criteria, `<spec>/R<k>/AC<k>`, a coverage unit;
    /// the sequence of the specification (four digits, or five or more without a leading zero)
    /// and numbers from 1, for example `0002/R70` or `0002/R70/AC3` (SPEC-0002, table Evidence
    /// kinds; #393, decided by the maintainer on 2026-11-30).
    pub struct RequirementRef = Format::RequirementRef;
}

impl RequirementRef {
    /// Whether `text` is a requirement `<spec>/R<k>` or a coverage unit `<spec>/R<k>/AC<k>`: the
    /// check of the format `requirement-ref` in the core, which reuses the check of
    /// `coverage-unit` ([`CoverageUnit::accepts`]).
    #[must_use]
    pub fn accepts(text: &str) -> bool {
        is_requirement(text) || CoverageUnit::accepts(text)
    }
}

crate::formatted_text! {
    /// An ISO 4217 code of a currency, three upper-case letters, for example `USD` or `EUR`.
    pub struct Currency = Format::Currency;
}

crate::formatted_text! {
    /// The identity of a ledger, a UUID chosen when the ledger is created, in its canonical
    /// text of lower-case hexadecimal digits, for example `5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54`;
    /// its first eight digits name the sessions of the ledger (SPEC-0003 R47).
    pub struct LedgerId = Format::Uuid;
}

crate::formatted_text! {
    /// A version of the engine, in Semantic Versioning 2.0.0, for example `0.1.0`.
    pub struct EngineVersion = Format::SemanticVersion;
}

crate::formatted_text! {
    /// The name of the project, the slug that names its worktrees `<project>-<issue>`:
    /// lower-case words of `a` to `z` and `0` to `9` joined by single hyphens, for example
    /// `wayloop`; `wayloop init` refuses more than five words (SPEC-0002, Names of a checkout).
    pub struct ProjectName = Format::ProjectName;
}

crate::formatted_text! {
    /// The identifier of an artifact, in the form of its type (SPEC-0001, Identifiers): `BRIEF-`,
    /// `COUNCIL-`, `GATE-`, `EPIC-`, `STORY-`, `SPEC-`, `CHANGE-` or `TASK-` and a sequence, `M`
    /// and a number, or `HANDOVER-<issue>-<k>`, for example `TASK-0001`, `SPEC-0003` or `M1`.
    pub struct ArtifactId = Format::ArtifactId;
}

/// The subject of a gate of kind `configuration`: the configuration of a run, which has no
/// identifier of an artifact.
pub const CONFIGURATION_SUBJECT: &str = crate::state::GateKind::Configuration.id();

crate::formatted_text! {
    /// The subject of a gate or of a reconciliation that is not an issue: the identifier of an
    /// artifact in the form of its type, or `configuration` for the configuration of a run. An
    /// issue is named by the member `issue` of the header of the event.
    pub struct SubjectId = Format::SubjectId;
}

impl SubjectId {
    /// Whether the subject is the configuration of a run rather than an artifact.
    #[must_use]
    pub fn is_configuration(&self) -> bool {
        self.as_str() == CONFIGURATION_SUBJECT
    }
}

crate::positive_integer! {
    /// Number of a tracker issue, from 1.
    pub struct IssueNumber;
}

crate::positive_integer! {
    /// Number of a pull request on the tracker, from 1.
    pub struct PullRequestNumber;
}

crate::positive_integer! {
    /// Number of a tracker milestone, from 1; a sequence apart from issues.
    pub struct MilestoneNumber;
}

crate::positive_integer! {
    /// Line of a file, counted from 1.
    pub struct Line;
}

crate::positive_integer! {
    /// Number of an ADR of the project, from 1.
    pub struct AdrNumber;
}

crate::positive_integer! {
    /// Version of a schema, from 1.
    pub struct SchemaVersion;
}

crate::count_integer! {
    /// A number of errors, from 0: the errors found and not listed by an error report or by a
    /// rejected result.
    pub struct ErrorCount;
}

/// The schema of a string of at least one character, with its `description`.
#[doc(hidden)]
#[must_use]
pub fn non_empty_schema(description: &str) -> Schema {
    let mut schema = crate::ident::string_schema(description);
    schema.insert("minLength".to_owned(), 1.into());
    schema
}

/// The schema of a string of at least one character and at most `max`, with its `description`.
#[doc(hidden)]
#[must_use]
pub fn bounded_text_schema(description: &str, max: usize) -> Schema {
    let mut schema = non_empty_schema(description);
    schema.insert("maxLength".to_owned(), max.into());
    schema
}

/// A string of at least one character, with no format, from its doc comment, and at most
/// `max` characters when written `<= max`: the type gets `new()`, `as_str()`, `Display`,
/// `Serialize` and `Deserialize` as its string, and an inlined `JsonSchema` whose description is
/// the doc comment, with `maxLength` when bounded.
macro_rules! non_empty_text {
    (@define [$($doc:literal),*] $name:ident, $schema:expr) => {
        $(#[doc = $doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            /// The value `text`, as written; its length is checked by the schema.
            #[must_use]
            pub fn new(text: impl Into<String>) -> Self {
                Self(text.into())
            }

            /// The text as written.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        crate::__value_traits!($name, text, "expected a string");

        crate::__inline_schema!($name, $schema);
    };
    (
        $(#[doc = $doc:literal])*
        pub struct $name:ident;
    ) => {
        non_empty_text!(@define [$($doc),*] $name, non_empty_schema(concat!($($doc, "\n"),*)));
    };
    (
        $(#[doc = $doc:literal])*
        pub struct $name:ident <= $max:expr;
    ) => {
        non_empty_text!(
            @define [$($doc),*] $name,
            bounded_text_schema(concat!($($doc, "\n"),*), $max)
        );
    };
}

// SPEC-0001 R6: an optional text is left out until it has a value, never written empty.
non_empty_text! {
    /// A prose text of at least one character, in the language of the document.
    pub struct Text;
}

non_empty_text! {
    /// The name of a role, as the project configures it: a role of the council, for example
    /// `critic`, or the role an executor plays in a step, for example `implementer` or
    /// `reviewer`; an identifier rather than prose, of at least one character.
    pub struct RoleName;
}

non_empty_text! {
    /// A name or identifier given by a tool such as the tracker or git, for example a label or a
    /// branch, spelt as the tool spells it; not prose and in no language, of at least one
    /// character.
    pub struct ToolName;
}

non_empty_text! {
    /// The identifier of who caused an event, of at least one character, spelt as its kind
    /// gives it: the holder of an agent session, the tracker handle of a person, or the name of
    /// the engine or of the tracker (SPEC-0003, Common fields).
    pub struct ActorId;
}

/// The most characters of an [`ExternalId`] (SPEC-0003, Common fields).
pub const EXTERNAL_ID_MAX_CHARS: usize = 200;

non_empty_text! {
    /// The identity of an observed fact, 1 to 200 characters, built by the adapter that
    /// observes it so that a repeated delivery of one fact gives the same value and two facts
    /// never share one, for example `pull_request:12:opened` (SPEC-0003, Common fields).
    pub struct ExternalId <= EXTERNAL_ID_MAX_CHARS;
}

non_empty_text! {
    /// The name of an executor, as the project configures it, for example `claude_code`; an
    /// identifier rather than prose, of at least one character.
    pub struct ExecutorName;
}

non_empty_text! {
    /// A pattern of paths of the project, as the policy writes it (SPEC-0021), for example
    /// `crates/wayloop-core/**`; of at least one character.
    pub struct PathPattern;
}

non_empty_text! {
    /// The identifier of a sprint, as the plan names it, for example `S03`; of at least one
    /// character.
    pub struct SprintId;
}

non_empty_text! {
    /// The identifier of the scope of a budget, as the plan writes it: the brief for `council`
    /// and `planning`, the sprint for `sprint`, the milestone for `milestone`, the task for
    /// `issue`, for example `BRIEF-0001`, `S03`, `M1` or `TASK-0012`; of at least one character.
    pub struct ScopeId;
}

/// The schema of an object whose members the contract does not describe, with its
/// `description`: a document of another schema. It stays open in an input too, since it declares
/// no member (ADR 0030 G2, as amended for #256); the core checks its content. A map is not one:
/// it keeps the schema of its values (#307).
#[doc(hidden)]
#[must_use]
pub fn free_object_schema(description: &str) -> Schema {
    let mut schema = Map::new();
    schema.insert("description".to_owned(), description.into());
    schema.insert("type".to_owned(), "object".into());
    Schema::from(schema)
}

#[cfg(test)]
mod tests {
    use super::{
        BriefId, CoverageUnit, EXTERNAL_ID_MAX_CHARS, ExternalId, IssueNumber, Line, PolicyName,
        ProjectPath, RequirementRef, Text, ToolName,
    };
    use core::num::NonZeroU64;
    use schemars::JsonSchema;
    use serde_json::json;

    #[test]
    fn a_coverage_unit_names_the_requirement_it_belongs_to() {
        let unit = CoverageUnit::new("0009/R6/AC3");
        assert!(CoverageUnit::accepts(unit.as_str()));
        assert_eq!(unit.requirement(), "0009/R6");
        assert!(RequirementRef::accepts(unit.requirement()));
        assert_eq!(CoverageUnit::new("0009").requirement(), "0009");
    }

    #[test]
    fn a_positive_integer_is_read_by_value_and_written_as_a_number() {
        let read: IssueNumber = serde_json::from_value(json!(12.0)).unwrap();
        assert_eq!(read.get().get(), 12);
        assert_eq!(read.to_string(), "12");
        assert_eq!(serde_json::to_value(read).unwrap(), json!(12));
        let beyond = json!(crate::number::SAFE_INTEGER + 1);
        let largest: Line = serde_json::from_value(json!(crate::number::SAFE_INTEGER)).unwrap();
        assert_eq!(largest.get().get(), 9_007_199_254_740_991);
        for refused in [
            json!(0),
            json!(-1),
            json!(1.5),
            json!("1"),
            json!(null),
            beyond,
        ] {
            assert!(
                serde_json::from_value::<Line>(refused.clone()).is_err(),
                "{refused}"
            );
        }
        let two = Line::new(NonZeroU64::new(2).unwrap());
        assert_eq!(two.get().get(), 2);
    }

    #[test]
    fn a_formatted_text_reads_and_writes_its_string() {
        let read: BriefId = serde_json::from_value(json!("BRIEF-0001")).unwrap();
        assert_eq!(read.as_str(), "BRIEF-0001");
        assert_eq!(read.to_string(), "BRIEF-0001");
        assert_eq!(serde_json::to_value(&read).unwrap(), json!("BRIEF-0001"));
        assert_eq!(ProjectPath::new("a/b").as_str(), "a/b");
        assert_eq!(read.into_string(), "BRIEF-0001");
        assert!(serde_json::from_value::<BriefId>(json!(1)).is_err());
    }

    #[test]
    fn value_forms_are_inlined_with_their_schema() {
        assert!(BriefId::inline_schema() && IssueNumber::inline_schema() && Text::inline_schema());
        let mut generator = schemars::SchemaGenerator::default();
        let schema = ProjectPath::json_schema(&mut generator).to_value();
        assert_eq!(schema["format"], "project-path");
        assert_eq!(schema["type"], "string");
        assert_eq!(Line::schema_name(), "Line");
        let schema = Line::json_schema(&mut generator).to_value();
        assert_eq!(
            (schema["type"].clone(), schema["minimum"].clone()),
            (json!("integer"), json!(1))
        );
        let text = Text::json_schema(&mut generator).to_value();
        assert_eq!(text["minLength"], 1);
        let name = PolicyName::json_schema(&mut generator).to_value();
        assert_eq!(
            (name["format"].clone(), name["type"].clone()),
            (json!("policy-name"), json!("string"))
        );
        assert_eq!(name["maxLength"], json!(crate::POLICY_NAME_MAX_CHARS));
        // The description repeats the bound in words; it must state the constant.
        let bound = format!("at most {} characters", crate::POLICY_NAME_MAX_CHARS);
        assert!(name["description"].as_str().unwrap().contains(&bound));
        assert!(name["description"].as_str().unwrap().contains("identifier"));
        assert_eq!(PolicyName::new("feat").as_str(), "feat");
        // A name given by a tool is not prose: its description says so, and names no language.
        let tool = ToolName::json_schema(&mut generator).to_value();
        assert_eq!(
            (tool["minLength"].clone(), tool["type"].clone()),
            (json!(1), json!("string"))
        );
        let described = tool["description"].as_str().unwrap();
        assert!(described.contains("not prose") && !described.contains("language of"));
        assert_eq!(ToolName::new("feat/12-x").as_str(), "feat/12-x");
        // The identity of an observed fact is bounded; its description states the constant.
        let external = ExternalId::json_schema(&mut generator).to_value();
        assert_eq!(
            (external["minLength"].clone(), external["maxLength"].clone()),
            (json!(1), json!(EXTERNAL_ID_MAX_CHARS))
        );
        let bound = format!("1 to {EXTERNAL_ID_MAX_CHARS} characters");
        assert!(external["description"].as_str().unwrap().contains(&bound));
        assert_eq!(ExternalId::new("comment:1").as_str(), "comment:1");
        let read: Text = serde_json::from_value(json!("x")).unwrap();
        assert_eq!(read, Text::new("x"));
        assert_eq!(read.as_str(), "x");
        assert_eq!(serde_json::to_value(&read).unwrap(), json!("x"));
    }
}
