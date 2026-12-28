//! The error report of the engine: a refusal is a value, never a panic (ADR 0009 C3).
//!
//! The types are contract types: they live in this crate and `wayloop-core` re-exports them,
//! so that the engine is reached at `wayloop_core::Error`. An [`Error`] carries as data every
//! field of a refusal that an agent acts on (`code`, `message`, `pointer`, `pointers`,
//! `reason`, `expected`, `fix`, `found`) and `source`, where the faulty value is stored
//! (SPEC-0001 Errors, R12). `found` holds the values that the refused condition found, in a
//! shape fixed per code: only a [`FoundCode`] sets it, with the type of its shape. An
//! [`ErrorReport`] lists every error found in one pass in `errors`, the first one repeated at the
//! top level. An optional field that is not given is left out of the serialised form, and an
//! empty list is written `[]`: absent means not given, `[]` means none (C2). The codes themselves
//! are constants of the core (C8).

use core::fmt;
use core::marker::PhantomData;
use std::borrow::{Borrow, Cow};

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::Format;
use crate::contract::rules::{self, REPORT_ERRORS_MAX};
use crate::event::Seq;
use crate::event::values::{ItemCount, Questions, RedoTurns};
use crate::hash::{CommitSha, Revision};
use crate::time::Timestamp;
use crate::value::{
    ActorId, CommonDirPath, EngineVersion, ErrorCount, IssueNumber, Line, MilestoneNumber,
    ProjectPath,
};

crate::contract_enum! {
    /// Why the engine refused an input, or `internal` when it failed to compute the result: the
    /// documented enum of ADR 0009 C3 and its amendment of 2026-11-20. It serialises as its
    /// identifier; clients accept values they do not know (C5).
    pub enum Reason {
        /// The input is not well-formed.
        Syntax = "syntax",
        /// A required field, or a file or folder of the project, is absent.
        Missing = "missing",
        /// A field is not part of the schema.
        UnknownField = "unknown_field",
        /// A value that must be unique appears more than once.
        Duplicate = "duplicate",
        /// A value has the wrong type.
        Type = "type",
        /// A value is not one of the accepted values.
        Enum = "enum",
        /// Two values contradict each other.
        Conflict = "conflict",
        /// A field is given without another field it requires.
        Requires = "requires",
        /// A number is outside its accepted range.
        Range = "range",
        /// A string, a list, a file or an input is too short or too long, in characters, items,
        /// bytes or levels of nesting.
        Length = "length",
        /// The current state or the environment does not allow the command, for example an
        /// input that cannot be read.
        State = "state",
        /// The expected revision is older than the state (ADR 0009 C6).
        Stale = "stale",
        /// The engine could not compute the result: the input may be valid (ADR 0009 C3, amended
        /// on 2026-11-20). The command exits with code 5, not 1 (C7).
        Internal = "internal",
    }
}

crate::static_id! {
    /// A stable error code, a `snake_case` identifier. Codes are never renamed or reused (ADR 0009
    /// C8); every code of the engine is a constant of this type, so that one place lists them all.
    /// It serialises as its identifier.
    pub struct Code;
}

/// The description of [`Pointer`], its doc comment and the description of its schema.
macro_rules! pointer_doc {
    () => {
        "An RFC 6901 JSON pointer; its root is stated where it is used. Empty for the whole \
         value, or a sequence of `/`-prefixed reference tokens in which `~` is written `~0` and \
         `/` is written `~1`. It serialises as its string."
    };
}

#[doc = pointer_doc!()]
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize)]
#[serde(transparent)]
pub struct Pointer(String);

// A string in the named format `json-pointer`, which the core checks with `Pointer::parse`.
crate::__json_schema!(
    Pointer,
    rules::formatted(Format::JsonPointer, pointer_doc!())
);

/// A pointer is ordered as its text, so a map keyed by pointers is searched by text.
impl Borrow<str> for Pointer {
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// Reads the text of a pointer and refuses one out of the form of RFC 6901.
impl<'de> Deserialize<'de> for Pointer {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Pointer::parse(&text)
            .ok_or_else(|| D::Error::custom(format!("not an RFC 6901 pointer: {text:?}")))
    }
}

impl Pointer {
    /// The pointer to the whole input, `""`.
    #[must_use]
    pub const fn root() -> Self {
        Self(String::new())
    }

    /// The pointer written as `text`, or `None` when `text` is not in the form of RFC 6901.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if !(text.is_empty() || text.starts_with('/')) {
            return None;
        }
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '~' && !matches!(chars.next(), Some('0' | '1')) {
                return None;
            }
        }
        Some(Self(text.to_owned()))
    }

    /// The pointer to the member `token` of the value at this pointer: `token` is appended as
    /// one reference token, with `~` written `~0` and `/` written `~1` (RFC 6901).
    #[must_use]
    pub fn join(&self, token: &str) -> Self {
        let mut text =
            String::with_capacity(self.0.len().saturating_add(token.len()).saturating_add(1));
        text.push_str(&self.0);
        let mut joined = Self(text);
        joined.push(token);
        joined
    }

    /// The pointer to the element `index` of the array at this pointer.
    #[must_use]
    pub fn join_index(&self, index: usize) -> Self {
        let mut joined = self.clone();
        joined.push_index(index);
        joined
    }

    /// Appends `token` as one reference token, as [`Pointer::join`] does, in place: a pointer
    /// built token by token costs its own length, not the length of every pointer above it.
    pub fn push(&mut self, token: &str) {
        self.0.reserve(token.len().saturating_add(1));
        self.0.push('/');
        for c in token.chars() {
            match c {
                '~' => self.0.push_str("~0"),
                '/' => self.0.push_str("~1"),
                other => self.0.push(other),
            }
        }
    }

    /// Appends the element `index`, as [`Pointer::join_index`] does, in place.
    pub fn push_index(&mut self, index: usize) {
        use core::fmt::Write as _;
        // Writing to a `String` cannot fail.
        let _ = write!(self.0, "/{index}");
    }

    /// Removes the last reference token, the one appended last by [`Pointer::push`] or
    /// [`Pointer::push_index`], in place; at the root it changes nothing. It costs the length
    /// of that token: an escaped token holds no `/`, so the last `/` starts it (RFC 6901).
    pub fn pop(&mut self) {
        let start = self.0.rfind('/').unwrap_or(0);
        self.0.truncate(start);
    }

    /// This pointer, written from the root of a part of a document, written from the root of
    /// the document, under `prefix`, the pointer of the part: their tokens joined. Both are in
    /// the form of RFC 6901, so their concatenation is too, and no fallback is needed.
    #[must_use]
    pub fn under(&self, prefix: &Pointer) -> Self {
        Self(format!("{}{}", prefix.0, self.0))
    }

    /// The pointer as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Pointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Where the faulty value is stored (SPEC-0001 Errors, R12): the field `source` of an error.
///
/// It serialises as the object of its form, with no tag, because the field names tell the
/// forms apart. It is read through the members of all the forms, and an object that is not
/// exactly one form is refused: an untagged enum would accept an object with the members of
/// two forms as the first that matches. Other members are ignored, as in every output (C5).
///
/// Its schema is one object whose members are each optional, with `line` only beside `file` or
/// `ledger`: the subset of the core has no `oneOf` (ADR 0030 G2), so the schema cannot require
/// exactly one form; the type refuses an object that is not exactly one (ADR 0030 G1, as
/// amended on 2026-11-28).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Source {
    /// A repository file: its path relative to the root of the project, and the line of the
    /// value when it is known.
    File {
        /// Path of the file relative to the root of the project.
        file: ProjectPath,
        /// Line of the faulty value, counted from 1; `None` when it is not known, never
        /// guessed (SPEC-0004 R2).
        #[serde(skip_serializing_if = "Option::is_none")]
        line: Option<Line>,
    },
    /// A tracker issue, by its number.
    Issue {
        /// Number of the issue.
        issue: IssueNumber,
    },
    /// A tracker milestone, by its number.
    Milestone {
        /// Number of the milestone.
        milestone: MilestoneNumber,
    },
    /// A line of a segment of the ledger (SPEC-0003, Contracts of the ledger): the path of the
    /// segment relative to the git common directory, and its line.
    Ledger {
        /// Path of the segment relative to the git common directory.
        ledger: CommonDirPath,
        /// Line of the event in the segment, counted from 1.
        line: Line,
    },
}

/// Where the faulty value is stored: `file`, with `line` when the line is known, for a
/// repository file; `issue` for a tracker issue; `milestone` for a tracker milestone; `ledger`
/// with `line` for a line of a segment of the ledger. Absent for a document sent directly.
/// Exactly one form is given, never an empty object; the schema checks only that `line` comes
/// with `file` or `ledger`, and `ledger` with `line`.
// The schema of `Source` and the form it is read from: the subset of the core has no `oneOf`,
// so the forms are one object whose members are each optional, with `line` only beside `file`
// or `ledger`.
#[derive(Deserialize, JsonSchema)]
#[schemars(rename = "Source", transform = line_with_its_place)]
struct SourceForm {
    /// Path of the file relative to the root of the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<ProjectPath>,
    /// Path of the segment of the ledger relative to the git common directory, always with
    /// `line`; not a path of the project (SPEC-0003, Contracts of the ledger).
    #[serde(skip_serializing_if = "Option::is_none")]
    ledger: Option<CommonDirPath>,
    /// Line of the value in `file` or in `ledger`, counted from 1; beside `file`, absent when
    /// it is not known, never guessed; beside `ledger`, always given.
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<Line>,
    /// Number of the tracker issue, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    issue: Option<IssueNumber>,
    /// Number of the tracker milestone, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    milestone: Option<MilestoneNumber>,
}

/// `line` is given only with `file` or `ledger`, and `ledger` only with `line`.
fn line_with_its_place(schema: &mut Schema) {
    rules::require_if_present_without(schema, "line", "ledger", &["file"]);
    rules::require_if_present(schema, "ledger", &["line"]);
}

/// Why the members of a source are not one form.
const NOT_ONE_SOURCE: &str =
    "a source is exactly one of {file, line}, {file}, {issue}, {milestone} and {ledger, line}";

impl SourceForm {
    /// The source these members give, `None` when they give none; an error when they are not
    /// exactly one form. The one reading of the forms, for `source` and for `related`.
    fn read<E: serde::de::Error>(self) -> Result<Option<Source>, E> {
        match (
            self.file,
            self.ledger,
            self.line,
            self.issue,
            self.milestone,
        ) {
            (None, None, None, None, None) => Ok(None),
            (Some(file), None, line, None, None) => Ok(Some(Source::File { file, line })),
            (None, Some(ledger), Some(line), None, None) => {
                Ok(Some(Source::Ledger { ledger, line }))
            }
            (None, None, None, Some(issue), None) => Ok(Some(Source::Issue { issue })),
            (None, None, None, None, Some(milestone)) => Ok(Some(Source::Milestone { milestone })),
            _ => Err(E::custom(NOT_ONE_SOURCE)),
        }
    }
}

impl<'de> Deserialize<'de> for Source {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        SourceForm::deserialize(deserializer)?
            .read()?
            .ok_or_else(|| D::Error::custom(NOT_ONE_SOURCE))
    }
}

impl JsonSchema for Source {
    fn schema_name() -> Cow<'static, str> {
        SourceForm::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        SourceForm::json_schema(generator)
    }
}

/// Another place of the condition of an error, in another document of the input: the member
/// `related` of an error (ADR 0009, amendment of 2026-11-25; SPEC-0004 R2). An error names
/// each document involved besides its own, for example each other artifact that carries the
/// same identifier (SPEC-0001 R14).
///
/// The members of its [`Source`] are written in the entry itself, not in a member `source`:
/// an entry of `related` in the list `errors` of a report is already the fourth level of
/// objects of the envelope, the most ADR 0009 C4 allows. They follow the rules of `source`:
/// at most one form is given, none when the other document was sent directly, and the schema
/// checks only that `line` comes with `file` or `ledger`, and `ledger` with `line`; the type
/// refuses members of two forms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Related {
    /// The other document: see [`RELATED_DOCUMENT`].
    document: u64,
    /// RFC 6901 pointer to the value involved, relative to that document.
    pointer: Pointer,
    /// Where that value is stored; absent when the other document was sent directly.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    source: Option<Source>,
}

/// Another place of the condition of an error, in another document of the input: its index
/// in `documents`, the pointer of the value relative to that document, and where the value is
/// stored with the members of `source` (`file`, with `line` when known; `issue`; `milestone`;
/// `ledger` with `line`), none of them when the document was sent directly. At most one form is
/// given; the schema checks only that `line` comes with `file` or `ledger`, and `ledger` with
/// `line`.
// The schema of `Related` and the form it is read from: the members of a source in the entry,
// with the rule of `Source`, which the flattened `SourceForm` brings (ADR 0009 C4: no fifth
// level of objects).
#[derive(Deserialize, JsonSchema)]
#[schemars(rename = "Related")]
struct RelatedForm {
    /// The other document: see [`RELATED_DOCUMENT`].
    #[schemars(description = RELATED_DOCUMENT)]
    document: u64,
    /// RFC 6901 pointer to the value involved, relative to that document.
    pointer: Pointer,
    #[serde(flatten)]
    source: SourceForm,
}

impl<'de> Deserialize<'de> for Related {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let form = RelatedForm::deserialize(deserializer)?;
        Ok(Self {
            document: form.document,
            pointer: form.pointer,
            source: form.source.read()?,
        })
    }
}

impl JsonSchema for Related {
    fn schema_name() -> Cow<'static, str> {
        RelatedForm::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        RelatedForm::json_schema(generator)
    }
}

impl Related {
    /// The value at `pointer` of the document at the index `document` of the input, stored at
    /// `source` when the document was read from the repository or the tracker.
    #[must_use]
    pub const fn new(document: u64, pointer: Pointer, source: Option<Source>) -> Self {
        Self {
            document,
            pointer,
            source,
        }
    }

    /// Index of the other document.
    #[must_use]
    pub const fn document(&self) -> u64 {
        self.document
    }

    /// Pointer to the value involved, relative to the other document.
    #[must_use]
    pub const fn pointer(&self) -> &Pointer {
        &self.pointer
    }

    /// Where the value is stored; `None` for a document sent directly.
    #[must_use]
    pub const fn location(&self) -> Option<&Source> {
        self.source.as_ref()
    }
}

/// `related` as read: an empty list is no other place, read as absent, the one form the type
/// writes (C2).
fn non_empty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<Related>>, D::Error> {
    Ok(Option::<Vec<Related>>::deserialize(deserializer)?.filter(|r| !r.is_empty()))
}

/// A refusal of the engine, with the fields of ADR 0009 C3, its `source`, `document`, the
/// index of the document of the input it belongs to, and `related`, the other documents
/// involved (SPEC-0004 R2).
///
/// `pointers`, `expected`, `fix`, `found`, `source`, `document` and `related` are optional and
/// left out of the serialised form when not given, never written `null`; a list given empty is
/// written `[]` (C2), except `related`, which is never empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Error {
    /// Stable `snake_case` code of the error; codes are never renamed or reused (ADR 0009 C8).
    code: Code,
    /// What went wrong, for a person; its wording is not part of the contract.
    message: String,
    /// RFC 6901 pointer to the faulty value: into the document given by `document` for an error
    /// of a document, into the input sent otherwise; empty for the whole document or the whole
    /// input. With the code `command_input` and the reason `enum`, the pointer `""` designates
    /// the context of the command, its requested version, which has no place in the input. An
    /// error of the configuration points into its layers, such as `/project/document/...`,
    /// `/environment/<name>` or `/flags/<i>/value`, whether a layer is refused or a command
    /// refuses a value in force later, as `wayloop validate` refuses a list of the project
    /// policy (SPEC-0004 R36); `wayloop init` writes the errors of the configuration it records
    /// from the root of a document of the configuration, such as `/policy/types`, the key and
    /// not a member of its input (SPEC-0002 R52, R53; ADR 0009 C3, as amended).
    pointer: Pointer,
    /// Pointers to the other values involved, such as both sides of a conflict, relative to the
    /// same document as `pointer`: the one given by `document`, or the input sent; absent when
    /// none is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pointers: Option<Vec<Pointer>>,
    /// Why the input was refused (ADR 0009 C3).
    reason: Reason,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(description = EXPECTED)]
    expected: Option<Vec<Value>>,
    /// The closest member for a misspelt key, or a corrected value; for a warning whose stored
    /// place is misnamed, the identifier the place should be named after; absent when none can
    /// be derived.
    #[serde(skip_serializing_if = "Option::is_none")]
    fix: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(description = FOUND)]
    found: Option<Value>,
    /// Where the faulty value is stored; absent for a document sent directly.
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<Source>,
    /// The document the error belongs to: see [`DOCUMENT_INDEX`].
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(description = DOCUMENT_INDEX)]
    document: Option<u64>,
    /// The other places of the same condition, each in another document of the input, such
    /// as each other artifact that carries the same identifier; absent when there is none,
    /// never empty.
    #[serde(
        default,
        deserialize_with = "non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(length(min = 1))]
    related: Option<Vec<Related>>,
}

/// The meaning of the member `expected` of an error, one text for every type that carries it
/// (the error report, and the errors of a rejected result recorded in the ledger).
pub(crate) const EXPECTED: &str = "The values accepted at `pointer`, never a pattern; `[]` when no \
     value is accepted; absent when not given.";

/// The meaning of the member `found` of an error, one text for every type that carries it.
pub(crate) const FOUND: &str = "The values that the refused condition found, in the input or in \
     the state, such as the holder of a checkout or the measured size of a document. Its shape \
     is fixed per code and given in the row of that code in the Errors section of the \
     specification that defines it; a code whose row gives no shape never carries it. Absent \
     when not given, never `null` (ADR 0009 C3, as amended on 2026-11-25).";

/// The meaning of a member `document` that indexes the input array `documents`, followed by
/// `$which`, the words that say which document it is: one text for every such member (SPEC-0004
/// R2; ADR 0009, amended on 2026-11-20 and 2026-11-25).
macro_rules! document_index {
    ($which:literal) => {
        concat!(
            "Index, from 0, in the input array `documents` of the document ",
            $which
        )
    };
}
pub(crate) use document_index;

/// The meaning of the member `document` of an entry of `related`.
const RELATED_DOCUMENT: &str = document_index!("that holds the other place.");

/// The meaning of the member `document` of an error and of an entry of `meta.defaults_applied`,
/// one text for both.
pub(crate) const DOCUMENT_INDEX: &str = document_index!(
    "the error or default belongs to; its `pointer` is then relative to that document. Absent \
     for an error or a default of the input itself (SPEC-0004 R2)."
);

impl Error {
    /// A refusal with its stable `code` (never renamed or reused, ADR 0009 C8), a `message`
    /// for a person, the `pointer` to the refused part of the input, and its `reason`: the
    /// required fields of C3, in its order.
    #[must_use]
    pub fn new(code: Code, message: impl Into<String>, pointer: Pointer, reason: Reason) -> Self {
        Self {
            code,
            message: message.into(),
            pointer,
            pointers: None,
            reason,
            expected: None,
            fix: None,
            found: None,
            source: None,
            document: None,
            related: None,
        }
    }

    /// A failure of the engine, not a refusal of the input: the code
    /// [`INTERNAL_ERROR`](crate::INTERNAL_ERROR), the reason [`Reason::Internal`] and the
    /// pointer to the whole input; `message` says what failed (ADR 0009 C3, C7: exit code 5).
    #[must_use]
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(
            crate::envelope::INTERNAL_ERROR,
            message,
            Pointer::root(),
            Reason::Internal,
        )
    }

    /// The error with `message` in place of its message: the wording is not part of the
    /// contract, so a caller that knows the form the input was written in may say it better.
    #[must_use]
    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }

    /// The error with the pointers of the other parts of the input involved, such as both
    /// sides of a conflict.
    #[must_use]
    pub fn with_pointers(mut self, pointers: impl IntoIterator<Item = Pointer>) -> Self {
        self.pointers = Some(pointers.into_iter().collect());
        self
    }

    /// The error with the values the input accepts at `pointer`, never a pattern; an empty
    /// list says that no value is accepted.
    #[must_use]
    pub fn with_expected<I>(mut self, expected: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<Value>,
    {
        self.expected = Some(expected.into_iter().map(Into::into).collect());
        self
    }

    /// The error with a suggested fix: the closest field for a misspelt key, a corrected
    /// value, or, for a warning whose stored place is misnamed, the identifier the place should
    /// be named after.
    #[must_use]
    pub fn with_fix(mut self, fix: impl Into<Value>) -> Self {
        // A null fix is no fix: null means not given (ADR 0009 C2).
        self.fix = Some(fix.into()).filter(|fix| !fix.is_null());
        self
    }

    /// The error with the place where the faulty value is stored, serialised as `source`.
    #[must_use]
    pub fn with_location(mut self, source: Source) -> Self {
        self.source = Some(source);
        self
    }

    /// The error of the document at `index`, from 0, of the input array `documents`: its
    /// `pointer` is then relative to that document (SPEC-0004 R2).
    #[must_use]
    pub const fn with_document(mut self, index: u64) -> Self {
        self.document = Some(index);
        self
    }

    /// The error of a part of the input found by a check of that part alone: `pointer` and
    /// `pointers`, written from the root of the part, are written from the root of the input,
    /// under `prefix`, the pointer of the part (SPEC-0004 R36: the errors of a configuration
    /// file point into the layers, as `/project/document/limit`).
    #[must_use]
    pub fn under(mut self, prefix: &Pointer) -> Self {
        self.pointer = self.pointer.under(prefix);
        if let Some(pointers) = &mut self.pointers {
            for p in pointers.iter_mut() {
                *p = p.under(prefix);
            }
        }
        self
    }

    /// The error at `pointer` in place of its own, with no other pointer and no `found`: the
    /// place of a value the check could only find inside a text the input holds, such as the
    /// value of an environment variable read as JSON (SPEC-0004 R35), whose error points to the
    /// variable; what the check found is part of that text, which is never quoted (R21).
    #[must_use]
    pub fn moved_to(mut self, pointer: Pointer) -> Self {
        self.pointer = pointer;
        self.pointers = None;
        self.without_found()
    }

    /// The error without the values its condition found: for a value the input holds that is
    /// never quoted, such as the value of an environment variable or a flag (SPEC-0004 R35).
    #[must_use]
    pub fn without_found(mut self) -> Self {
        self.found = None;
        self
    }

    /// The error without its suggested fix.
    #[must_use]
    pub fn without_fix(mut self) -> Self {
        self.fix = None;
        self
    }

    /// The error with the other places of its condition, each in another document; none
    /// leaves `related` out, since it is never empty.
    #[must_use]
    pub fn with_related(mut self, related: impl IntoIterator<Item = Related>) -> Self {
        self.related = Some(related.into_iter().collect()).filter(|r: &Vec<Related>| !r.is_empty());
        self
    }

    /// The other places of the condition; `None` when there is none.
    #[must_use]
    pub fn related(&self) -> Option<&[Related]> {
        self.related.as_deref()
    }

    /// Index of the document the error belongs to; `None` for an error of the input itself.
    #[must_use]
    pub const fn document(&self) -> Option<u64> {
        self.document
    }

    /// Stable error code.
    #[must_use]
    pub const fn code(&self) -> &Code {
        &self.code
    }

    /// What went wrong, for a person.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Pointer to the refused part of the input; [`Pointer::root`] for the whole input.
    #[must_use]
    pub const fn pointer(&self) -> &Pointer {
        &self.pointer
    }

    /// Pointers to the other parts of the input involved; `None` when not given.
    #[must_use]
    pub fn pointers(&self) -> Option<&[Pointer]> {
        self.pointers.as_deref()
    }

    /// Why the input was refused.
    #[must_use]
    pub const fn reason(&self) -> Reason {
        self.reason
    }

    /// Values accepted at `pointer`; `None` when not given, empty when none is accepted.
    #[must_use]
    pub fn expected(&self) -> Option<&[Value]> {
        self.expected.as_deref()
    }

    /// Suggested fix, if one can be derived.
    #[must_use]
    pub const fn fix(&self) -> Option<&Value> {
        self.fix.as_ref()
    }

    /// The values the refused condition found, in the shape of its code; `None` when not given.
    #[must_use]
    pub const fn found(&self) -> Option<&Value> {
        self.found.as_ref()
    }

    /// Where the faulty value is stored, serialised as `source`; absent for a document sent
    /// directly. Named apart from [`std::error::Error::source`], which is the cause of an error.
    #[must_use]
    pub const fn location(&self) -> Option<&Source> {
        self.source.as_ref()
    }
}

/// A value that can be the member `found` of an error: the shape of the code of a
/// [`FoundCode`]. Every value form of [`value`](crate::value), [`hash`](crate::hash),
/// [`tokens`](crate::tokens) and [`Timestamp`](crate::time::Timestamp) implements it, writing
/// itself as it serialises; a shape of several members implements it with an object of those
/// members.
pub trait Found {
    /// The value, as the member `found` writes it; never `null`, which means not given (ADR 0009
    /// C2): [`FoundCode::error`] asserts it in a debug build and leaves it out in a release
    /// build.
    fn found(&self) -> Value;
}

/// The value given for a limit, which may lie below its minimum or be negative (SPEC-0002
/// R53, `limit_range`).
impl Found for i64 {
    fn found(&self) -> Value {
        (*self).into()
    }
}

/// The shape of `found` of `checkout_held` (SPEC-0003 R10, table of the shapes of `found`;
/// SPEC-0002 R19): the holder of the checkout and the end of the lease of its session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CheckoutHolder {
    /// The holder of the checkout, the identifier of the agent of its session.
    pub holder: ActorId,
    /// The end of the lease of the session that holds the checkout.
    pub lease_ends_at: Timestamp,
}

/// The holder and the end of its lease, as the shape serialises.
impl Found for CheckoutHolder {
    fn found(&self) -> Value {
        // Two value forms that serialise as strings: writing cannot fail, and null is the value
        // a shape never writes, which `FoundCode::error` asserts.
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// A stable error code whose errors carry `found` in the shape `F`, the one its row gives in
/// the Errors section of its specification (ADR 0009 C3, as amended on 2026-11-25). Only a
/// value of this type sets `found`, so a code without a shape never carries it, and a code
/// with one cannot carry another:
///
/// ```compile_fail,E0308
/// use wayloop_schemas::{FoundCode, Pointer, Reason};
/// use wayloop_schemas::value::IssueNumber;
/// const OCCUPIED_BY: FoundCode<IssueNumber> = FoundCode::new("example_occupied_by");
/// OCCUPIED_BY.error("Occupied.", Pointer::root(), Reason::Conflict, &5_i64);
/// ```
pub struct FoundCode<F> {
    code: Code,
    shape: PhantomData<fn(&F)>,
}

impl<F: Found> FoundCode<F> {
    /// The code `id`, whose `found` has the shape `F`.
    #[must_use]
    pub const fn new(id: &'static str) -> Self {
        Self {
            code: Code::new(id),
            shape: PhantomData,
        }
    }

    /// The code, as every error of it carries it.
    #[must_use]
    pub const fn code(&self) -> &Code {
        &self.code
    }

    /// An error of this code with `found`, the values its condition found, in the shape of the
    /// code; the other members as [`Error::new`] takes them.
    #[must_use]
    pub fn error(
        &self,
        message: impl Into<String>,
        pointer: Pointer,
        reason: Reason,
        found: &F,
    ) -> Error {
        let mut error = Error::new(self.code.clone(), message, pointer, reason);
        let found = found.found();
        // Null means not given (ADR 0009 C2): a shape never writes it (the contract of
        // `Found::found`), so a shape that did is a defect of the engine, found in a debug build.
        debug_assert!(!found.is_null(), "a shape of `found` wrote null");
        // In a release build the defect cannot reach the contract: null is left out.
        error.found = Some(found).filter(|found| !found.is_null());
        error
    }
}

/// The code of a result that names a head other than the one its step must check or produce
/// (SPEC-0002 R37, I10, I44, Errors): `verify` names a head for which `stale_head` holds, or the
/// recorded head while `head_pending` is true; `pull_request` names a head that is not
/// `verified_head` while `moved_after_verify` does not hold. Recorded by `result_rejected` with
/// the reason `state`; `found` is the head the result named, the full name of a commit, and no
/// other shape (decided by the maintainer on 2026-11-28, final check 5):
///
/// ```compile_fail,E0308
/// use wayloop_schemas::{Pointer, RESULT_HEAD_MISMATCH, Reason};
/// use wayloop_schemas::hash::Sha256;
/// RESULT_HEAD_MISMATCH.error("Head.", Pointer::root(), Reason::State, &Sha256::from_digest(&[0; 32]));
/// ```
pub const RESULT_HEAD_MISMATCH: FoundCode<CommitSha> = FoundCode::new("result_head_mismatch");

/// The code of a `pull_request_synchronized` that names the recorded head, for which `new_head`
/// does not hold: nothing changes, and the observation is recorded by `input_ignored` with the
/// reason `state` (SPEC-0002 R37, I21, I22, I39, I41, I43, Errors). It carries no `found`.
pub const HEAD_UNCHANGED: Code = Code::new("head_unchanged");

/// The code of a result that would move the issue out of a cycle phase while an item of that
/// phase is not checked (SPEC-0002 R69, I6, I8, I9, Errors; #376): recorded by
/// `result_rejected` with the reason `missing` and the items not checked in `expected`. It
/// carries no `found`.
pub const CHECKLIST_ITEMS_UNCHECKED: Code = Code::new("checklist_items_unchecked");

/// The code of a result of a dispatch of `review` that does not answer an item of the
/// `items_due` of its dispatch (SPEC-0002 R70, Errors; #376): recorded by `result_rejected` with
/// the reason `missing` and those items in `expected`. It carries no `found`.
pub const CHECKLIST_CONFIRMATION_MISSING: Code = Code::new("checklist_confirmation_missing");

/// The code of an entry of the checklist part of a result that the rules of the section
/// Checklists of SPEC-0002 do not admit, at the pointer of the entry (R68, R71, R92, R96, R97,
/// Errors; #376; #426): recorded by `result_rejected` with the reason `enum` (a phase the step
/// may not declare, evidence of another form than that of the kind of the item, or a
/// verification entry of another kind, the accepted values in `expected`), `missing` (an item of
/// `exploration` or `analysis_and_planning` declared without `evidence`), `conflict` (`evidence`
/// on a declared item whose phase the step does not check), `requires` (a target or a unit of
/// `covers` that the task or the policy does not admit), `state` (an item not defined, not open,
/// not due or not listed by the dispatch of `verify`, or a refutation that R71 does not accept)
/// or `length` (declared items beyond `ISSUE_ITEMS_MAX` for the issue). Only `length` carries
/// `found`: the count the items declared by agents for the issue would reach.
pub const CHECKLIST_ITEM_INVALID: FoundCode<ItemCount> = FoundCode::new("checklist_item_invalid");

/// The code of an issue whose entry checklist is incomplete (SPEC-0002 R73, R19, Errors; #376):
/// a readiness code with the reason `missing` and the members that are missing in `expected`,
/// `requirements`, `coverage_planned` or `depends_on`. It carries no `found`.
pub const ENTRY_CHECKLIST_INCOMPLETE: Code = Code::new("entry_checklist_incomplete");

/// The code of a policy without `verify_checks` (SPEC-0002 R78, R52, R53, Errors; #376): a
/// refusal with the reason `missing`. It carries no `found`.
pub const VERIFY_CHECKS_EMPTY: Code = Code::new("verify_checks_empty");

/// The code of a passing `verification_result` that does not report every check of `checks`
/// and every item of `items_due` of its dispatch (SPEC-0002 R78, R96, I10, Errors; #376; #426):
/// recorded by `result_rejected` with the reason `missing` and what it does not report in
/// `expected`. It carries no `found`.
pub const CHECKS_INCOMPLETE: Code = Code::new("checks_incomplete");

/// The code of a `verification_result`, passing or failing, that names a check that `checks` of
/// its dispatch does not list (SPEC-0002 R96, I10, I11, Errors; #426, decided by the maintainer
/// on 2026-12-21, Q74): recorded by `result_rejected` with the reason `enum` and the checks of the dispatch in
/// `expected`. One meaning: a check the dispatch did not ask for. It carries no `found`.
pub const CHECK_UNEXPECTED: Code = Code::new("check_unexpected");

/// The code of a question of the categories `decision` and `methodology_choice` whose
/// `redo_turns` is below `limits.question_min_redo_turns` (SPEC-0002 R83, I27, Errors; #376):
/// recorded by `result_rejected` with the reason `range`; `found` is the `redo_turns` given.
pub const QUESTION_BELOW_THRESHOLD: FoundCode<RedoTurns> =
    FoundCode::new("question_below_threshold");

/// The code of a question of the categories `decision` and `methodology_choice` raised while
/// `limits.questions_per_issue` of them are recorded for the issue (SPEC-0002 R83, I27, Errors;
/// #376): recorded by `result_rejected` with the reason `range`; `found` is the count of those
/// questions recorded for the issue.
pub const QUESTION_LIMIT: FoundCode<Questions> = FoundCode::new("question_limit");

/// The code of a result whose context is not its dispatch (SPEC-0002 R84, Errors; #376):
/// recorded by `result_rejected` with the reason `conflict`. One meaning: the context a result
/// names is not the dispatch it answers. It carries no `found`.
pub const CONTEXT_NOT_FRESH: Code = Code::new("context_not_fresh");

/// The `found` of every code whose effect is a broken chain (SPEC-0003 R4, Errors, section
/// Integrity): the value found at the pointer, a scalar, absent when the line does not parse or
/// the value at the pointer is not a scalar; the `seq` of the line as stored, absent when it
/// cannot be read; and the revision of the last valid event, absent when no event before the
/// line is valid.
/// A shape of `found`, which an output carries, so its object is open.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct BrokenLine {
    /// The value found at the pointer of the error, a string, a number or a boolean; absent when
    /// the line does not parse or the value there is not a scalar.
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<Value>,
    /// The `seq` of the line as stored; absent when it cannot be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    seq: Option<Seq>,
    /// The revision of the last valid event, 64 lower-case hexadecimal digits; absent when no
    /// event before the line is valid.
    #[serde(skip_serializing_if = "Option::is_none")]
    revision: Option<Revision>,
}

impl BrokenLine {
    /// The shape with `value` when it is a scalar (a string, a number or a boolean), `seq` and
    /// `revision`.
    #[must_use]
    pub fn new(value: Option<&Value>, seq: Option<Seq>, revision: Option<Revision>) -> Self {
        let value = value
            .filter(|value| matches!(value, Value::String(_) | Value::Number(_) | Value::Bool(_)))
            .cloned();
        Self {
            value,
            seq,
            revision,
        }
    }
}

impl Found for BrokenLine {
    fn found(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| Value::Object(serde_json::Map::new()))
    }
}

/// The code of an event that breaks its contract (SPEC-0003 R1, R5, R9, R29, R45, R56, R64,
/// Errors): the schema of its kind, a rule of its type (`conflict`, `duplicate`), or a number
/// read by value, `type` for a number whose value is not an integer and `range` for an integer
/// beyond `SAFE_INTEGER` in magnitude, at the pointer of the value. On a stored line it breaks
/// the chain, as a damaged event, and a missing or ill-typed `kind` or `schema_version` is
/// reported with it (R8, R22; #441, decided by the maintainer on 2026-12-06, review of #442).
/// It carries no `found`, on an append as on a stored line.
pub const EVENT_SCHEMA: Code = Code::new("event_schema");

/// The code of an event whose line would exceed the line limit of the ledger, with the reason
/// `length` (SPEC-0003 R59, Errors): `decide` records a result whose event would exceed it as
/// `result_rejected` and refuses a command. It carries no `found`.
pub const EVENT_TOO_LARGE: Code = Code::new("event_too_large");

/// The code of a stored line over the line limit (reason `length`, not parsed), not UTF-8, not
/// JSON or not canonical, or ending without a line feed where one is required (reason `syntax`),
/// or holding a number whose value is not an integer (reason `type`) or an integer beyond
/// `SAFE_INTEGER` in magnitude (reason `range`) (SPEC-0003 R59, R29, Integrity; the range: #441,
/// decided by the maintainer on 2026-12-06, review of #442). The chain is broken; `found` is a
/// [`BrokenLine`].
pub const LEDGER_LINE_MALFORMED: FoundCode<BrokenLine> = FoundCode::new("ledger_line_malformed");

/// The code of a line whose stored `hash` is not the hash of its event, with the reason
/// `conflict` and the computed hash in `expected` (SPEC-0003 R58). The chain is broken; `found`
/// is a [`BrokenLine`].
pub const LEDGER_HASH_MISMATCH: FoundCode<BrokenLine> = FoundCode::new("ledger_hash_mismatch");

/// The code of a line whose `seq` is not one more than that of the line before it, with the
/// reason `range` and the expected `seq` in `expected` (SPEC-0003 R60). The chain is broken;
/// `found` is a [`BrokenLine`].
pub const LEDGER_SEQUENCE_GAP: FoundCode<BrokenLine> = FoundCode::new("ledger_sequence_gap");

/// The code of a line whose `prev_hash` is not the `hash` of the line before it, with the
/// reason `conflict` and that hash in `expected` (SPEC-0003 R2, R4). The chain is broken;
/// `found` is a [`BrokenLine`].
pub const LEDGER_CHAIN_BROKEN: FoundCode<BrokenLine> = FoundCode::new("ledger_chain_broken");

/// The code of a ledger whose first event is not the genesis event (reason `missing`, the kind
/// of the genesis event in `expected`) or that holds a second one (reason `conflict`)
/// (SPEC-0003 R57). The chain is broken; `found` is a [`BrokenLine`].
pub const LEDGER_GENESIS: FoundCode<BrokenLine> = FoundCode::new("ledger_genesis");

/// The code of a line whose `recorded_at` is earlier than that of the line before it, with the
/// reason `range` (SPEC-0003 R27, Integrity). The chain is broken; `found` is a [`BrokenLine`].
pub const LEDGER_TIME_ORDER: FoundCode<BrokenLine> = FoundCode::new("ledger_time_order");

/// The codes whose effect is "Broken chain" in the table Integrity of SPEC-0003 and whose
/// `found` is a [`BrokenLine`]: every append is refused until a person recovers the ledger (R4,
/// R34). `event_schema` on a stored line breaks the chain too, without a `found` (R8). One list,
/// which the verification of the core reads, next to [`UNSUPPORTED`].
pub const BROKEN_CHAIN: [&FoundCode<BrokenLine>; 6] = [
    &LEDGER_LINE_MALFORMED,
    &LEDGER_HASH_MISMATCH,
    &LEDGER_SEQUENCE_GAP,
    &LEDGER_CHAIN_BROKEN,
    &LEDGER_GENESIS,
    &LEDGER_TIME_ORDER,
];

/// The code of a genesis event whose format version, hash algorithm or canonical form is
/// well-formed and not known to the engine, with the reason `enum` and the known values in
/// `expected` (SPEC-0003 R23). Loading stops, and the ledger is `unsupported`; a value of the
/// wrong type, or a line limit below the least limit, is `event_schema` (#441, decided by the
/// maintainer on 2026-12-06, review of #442). It carries no `found`.
pub const LEDGER_FORMAT_UNKNOWN: Code = Code::new("ledger_format_unknown");

/// The `found` of `event_kind_unknown` and `event_version_unknown` (SPEC-0003 R22, Errors; #441,
/// decided by the maintainer on 2026-12-06, review of #442): the minimum engine version that
/// the ledger records, which an engine at least that recent reads. A shape of `found`, which an
/// output carries, so its object is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MinimumEngineVersion {
    /// The minimum engine version the ledger records before the line: that of the last
    /// `min_engine_version_raised`, or of the genesis event when there is none, and for the
    /// genesis event its own when it is a Semantic Version, in Semantic Versioning.
    min_engine_version: EngineVersion,
}

impl MinimumEngineVersion {
    /// The shape with `min_engine_version`.
    #[must_use]
    pub const fn new(min_engine_version: EngineVersion) -> Self {
        Self { min_engine_version }
    }
}

impl Found for MinimumEngineVersion {
    fn found(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| Value::Object(serde_json::Map::new()))
    }
}

/// The code of an event of a kind the engine does not register, with the reason `enum` and the
/// registered kinds in `expected` (SPEC-0003 R22). Loading stops, and the ledger is
/// `unsupported`; `found` is a [`MinimumEngineVersion`], absent before the genesis event.
pub const EVENT_KIND_UNKNOWN: FoundCode<MinimumEngineVersion> =
    FoundCode::new("event_kind_unknown");

/// The code of an event of a version of its kind the engine does not know, with the reason
/// `enum` and the known versions in `expected` (SPEC-0003 R22). Loading stops, and the ledger
/// is `unsupported`; `found` is a [`MinimumEngineVersion`], absent before the genesis event.
pub const EVENT_VERSION_UNKNOWN: FoundCode<MinimumEngineVersion> =
    FoundCode::new("event_version_unknown");

/// The codes whose effect is "Unsupported ledger" in the table Integrity of SPEC-0003: a
/// well-formed kind, schema version or format of the ledger that this engine does not know
/// (R22, R23). Loading stops and every append is refused; a newer engine reads the ledger, so
/// it is never recovered (#441, decided by the maintainer on 2026-12-06, review of #442). One
/// list, which the verification of the core reads, next to [`BROKEN_CHAIN`].
pub const UNSUPPORTED: [&Code; 3] = [
    &LEDGER_FORMAT_UNKNOWN,
    &EVENT_KIND_UNKNOWN.code,
    &EVENT_VERSION_UNKNOWN.code,
];

impl<F> fmt::Debug for FoundCode<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("FoundCode").field(&self.code).finish()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.pointer.as_str().is_empty() {
            write!(f, "{}: {} at the root of the input", self.code, self.reason)?;
        } else {
            write!(f, "{}: {} at {}", self.code, self.reason, self.pointer)?;
        }
        write!(f, ": {}", self.message)
    }
}

impl std::error::Error for Error {}

/// Every error found in one pass (ADR 0009 C3), listed up to [`REPORT_ERRORS_MAX`]. It
/// serialises as the first error, with the errors listed in `errors`, so that `errors[0]` equals
/// the top level by construction, and the number of the others in `errors_omitted`, always
/// written, 0 when every error is listed (#416, decided by the maintainer on 2026-11-30).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorReport {
    first: Error,
    rest: Vec<Error>,
    /// The errors found beyond [`REPORT_ERRORS_MAX`], counted and not listed.
    omitted: ErrorCount,
}

impl ErrorReport {
    /// The report of `errors`, in the order they were found; `None` when there is none. The
    /// first [`REPORT_ERRORS_MAX`] are listed and the others counted, so the report stays
    /// bounded whatever the input (#416).
    #[must_use]
    pub fn from_errors(errors: impl IntoIterator<Item = Error>) -> Option<Self> {
        errors.into_iter().collect::<KeptErrors>().into_report()
    }

    /// The report of one error.
    #[must_use]
    pub fn single(error: Error) -> Self {
        Self {
            first: error,
            rest: Vec::new(),
            omitted: ErrorCount::default(),
        }
    }

    /// The number of errors found beyond [`REPORT_ERRORS_MAX`], not listed; 0 when every error
    /// is listed.
    #[must_use]
    pub const fn omitted(&self) -> ErrorCount {
        self.omitted
    }

    /// The first error, repeated at the top level.
    #[must_use]
    pub const fn first(&self) -> &Error {
        &self.first
    }

    /// Every error, the first included, in the order found.
    pub fn errors(&self) -> impl Iterator<Item = &Error> {
        core::iter::once(&self.first).chain(&self.rest)
    }
}

/// The errors of a report while they are found: the first [`REPORT_ERRORS_MAX`] are kept and
/// the others only counted, so that the memory of a reader stays bounded whatever the input
/// (#416). It is the one place of the rule, and it builds only reports that read back: errors
/// are counted as omitted only once the list is full.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeptErrors {
    kept: Vec<Error>,
    /// The errors found after the list was full, counted and not kept.
    unkept: u64,
}

impl KeptErrors {
    /// Whether [`REPORT_ERRORS_MAX`] errors are kept, so that a further error is only counted.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.kept.len() >= REPORT_ERRORS_MAX
    }

    /// Keeps `error` while the list is not full; counts it once it is.
    pub fn push(&mut self, error: Error) {
        if self.is_full() {
            self.unkept = self.unkept.saturating_add(1);
        } else {
            self.kept.push(error);
        }
    }

    /// Counts an error once the list is full, without building it; otherwise keeps the error
    /// `build` gives, so that a reader writes the pointer of an error only when it is kept.
    ///
    /// # Errors
    ///
    /// The failure of `build`; the error is then neither kept nor counted.
    pub fn push_with<E>(&mut self, build: impl FnOnce() -> Result<Error, E>) -> Result<(), E> {
        if self.is_full() {
            self.unkept = self.unkept.saturating_add(1);
        } else {
            self.kept.push(build()?);
        }
        Ok(())
    }

    /// Counts `count` errors found after the list was full and never built, as
    /// [`Self::push_with`] counts one: the errors that another reader of the same input, such as
    /// a schema checker, only counted. The count is added only to a full list, so that the
    /// report still reads back; `false` when the list is not full and `count` is above 0, and
    /// nothing is counted.
    #[must_use]
    pub fn omit(&mut self, count: u64) -> bool {
        if count == 0 {
            return true;
        }
        if !self.is_full() {
            return false;
        }
        self.unkept = self.unkept.saturating_add(count);
        true
    }

    /// The errors kept, in the order they were found.
    #[must_use]
    pub fn kept(&self) -> &[Error] {
        &self.kept
    }

    /// The number of errors found after the list was full, counted and not kept.
    #[must_use]
    pub const fn counted(&self) -> u64 {
        self.unkept
    }

    /// Whether no error was found, kept or counted: errors are counted only once the list is
    /// full.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }

    /// The errors kept, in the order they were found, and the number of the errors counted
    /// after them.
    #[must_use]
    pub fn into_parts(self) -> (Vec<Error>, u64) {
        (self.kept, self.unkept)
    }

    /// The report of the errors, in the order they were found, with the errors counted beyond
    /// the list in `errors_omitted`; `None` when there is none.
    #[must_use]
    pub fn into_report(self) -> Option<ErrorReport> {
        let mut kept = self.kept.into_iter();
        let first = kept.next()?;
        Some(ErrorReport {
            first,
            rest: kept.collect(),
            omitted: ErrorCount::new(self.unkept),
        })
    }
}

impl Extend<Error> for KeptErrors {
    /// Keeps or counts each of `errors` in turn, as [`KeptErrors::push`].
    fn extend<I: IntoIterator<Item = Error>>(&mut self, errors: I) {
        for error in errors {
            self.push(error);
        }
    }
}

impl FromIterator<Error> for KeptErrors {
    /// The first [`REPORT_ERRORS_MAX`] of `errors` kept, the others counted.
    fn from_iter<I: IntoIterator<Item = Error>>(errors: I) -> Self {
        let mut kept = Self::default();
        kept.extend(errors);
        kept
    }
}

/// Every error found in one pass (ADR 0009 C3): the members of the first error, and every
/// error, the first included, in `errors`.
// The schema of `ErrorReport`, in the shape its serialiser writes, and the form it is read
// from.
#[derive(Deserialize, JsonSchema)]
#[schemars(rename = "ErrorReport")]
struct ErrorReportForm {
    #[serde(flatten)]
    first: Error,
    /// The errors, in the order found, at most 100; the first equals the members of the report.
    #[schemars(length(min = 1, max = REPORT_ERRORS_MAX))]
    errors: Vec<Error>,
    /// The number of further errors found and not listed, from 0; above 0 only when `errors`
    /// lists 100; 0 when every error is listed (#416, decided by the maintainer on 2026-11-30).
    errors_omitted: ErrorCount,
}

impl JsonSchema for ErrorReport {
    fn schema_name() -> Cow<'static, str> {
        ErrorReportForm::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        ErrorReportForm::json_schema(generator)
    }
}

/// Reads a report and refuses one whose `errors` is empty or does not start with the members
/// of the report.
impl<'de> Deserialize<'de> for ErrorReport {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let form = ErrorReportForm::deserialize(deserializer)?;
        let omitted = form.errors_omitted;
        if form.errors.len() > REPORT_ERRORS_MAX {
            return Err(D::Error::invalid_length(
                form.errors.len(),
                &"at most the errors a report lists",
            ));
        }
        if omitted.get() > 0 && form.errors.len() != REPORT_ERRORS_MAX {
            return Err(D::Error::custom(
                "`errors_omitted` is above 0 only when `errors` lists the most errors a report \
                 lists",
            ));
        }
        let mut errors = form.errors.into_iter();
        match errors.next() {
            Some(first) if first == form.first => Ok(Self {
                first,
                rest: errors.collect(),
                omitted,
            }),
            Some(_) => Err(D::Error::custom(
                "the first error of `errors` differs from the members of the report",
            )),
            None => Err(D::Error::invalid_length(0, &"at least one error")),
        }
    }
}

impl Serialize for ErrorReport {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Wire<'a> {
            #[serde(flatten)]
            top: &'a Error,
            errors: Errors<'a>,
            errors_omitted: ErrorCount,
        }

        struct Errors<'a>(&'a ErrorReport);

        impl Serialize for Errors<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_seq(self.0.errors())
            }
        }

        Wire {
            top: &self.first,
            errors: Errors(self),
            errors_omitted: self.omitted,
        }
        .serialize(serializer)
    }
}

/// Every error on its own line, in the order found.
impl fmt::Display for ErrorReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.first)?;
        for error in &self.rest {
            write!(f, "\n{error}")?;
        }
        if self.omitted.get() > 0 {
            write!(f, "\n{} more errors are not listed.", self.omitted)?;
        }
        Ok(())
    }
}

impl std::error::Error for ErrorReport {}

#[cfg(test)]
mod tests {
    use super::{
        Code, Error, ErrorReport, Found, FoundCode, KeptErrors, Pointer, Reason, Related, Source,
    };
    use crate::fixtures::{INVALID_INPUT, at, number, unknown_then_missing};
    use crate::hash::{DispatchRef, Sha256};
    use crate::tokens::SizeTokens;
    use crate::value::{CommonDirPath, IssueNumber, Line, MilestoneNumber, ProjectPath};
    use serde_json::json;

    // Codes of the tests only, spelt so that no code of a specification has their name: a code
    // of the engine is declared once, with the rule that produces it (AGENTS.md, Hard rules).
    const FIXTURE_STALE: Code = Code::new("fixture_stale");
    const FIXTURE_CONFLICT: Code = Code::new("fixture_conflict");
    const FIXTURE_REFUSED: Code = Code::new("fixture_refused");

    #[test]
    fn every_ledger_code_of_a_broken_chain_is_listed_once() {
        use super::{
            BROKEN_CHAIN, BrokenLine, EVENT_KIND_UNKNOWN, EVENT_SCHEMA, EVENT_TOO_LARGE,
            EVENT_VERSION_UNKNOWN, LEDGER_CHAIN_BROKEN, LEDGER_FORMAT_UNKNOWN, LEDGER_GENESIS,
            LEDGER_HASH_MISMATCH, LEDGER_LINE_MALFORMED, LEDGER_SEQUENCE_GAP, LEDGER_TIME_ORDER,
            MinimumEngineVersion, UNSUPPORTED,
        };
        use crate::value::EngineVersion;
        // Every code of the table Errors of SPEC-0003 that this crate defines for the ledger.
        let all = [
            EVENT_SCHEMA,
            EVENT_TOO_LARGE,
            LEDGER_LINE_MALFORMED.code().clone(),
            LEDGER_HASH_MISMATCH.code().clone(),
            LEDGER_SEQUENCE_GAP.code().clone(),
            LEDGER_CHAIN_BROKEN.code().clone(),
            LEDGER_GENESIS.code().clone(),
            LEDGER_TIME_ORDER.code().clone(),
            LEDGER_FORMAT_UNKNOWN,
            EVENT_KIND_UNKNOWN.code().clone(),
            EVENT_VERSION_UNKNOWN.code().clone(),
        ];
        let broken: Vec<&str> = BROKEN_CHAIN.iter().map(|code| code.code().id()).collect();
        let expected: Vec<&str> = all
            .iter()
            .map(Code::id)
            .filter(|id| id.starts_with("ledger_") && *id != LEDGER_FORMAT_UNKNOWN.id())
            .collect();
        assert_eq!(broken, expected);
        // The codes of an unsupported ledger: a well-formed value this engine does not know
        // (#441, decided by the maintainer on 2026-12-06, review of #442).
        let unsupported: Vec<&str> = UNSUPPORTED.iter().map(|code| code.id()).collect();
        assert_eq!(
            unsupported,
            [
                LEDGER_FORMAT_UNKNOWN.id(),
                EVENT_KIND_UNKNOWN.code().id(),
                EVENT_VERSION_UNKNOWN.code().id()
            ]
        );
        // The three groups of the integrity of a stopped ledger (section Integrity): a broken
        // chain, the codes of `BROKEN_CHAIN` and `event_schema`, which breaks the chain without
        // a `found`; an unsupported ledger, the codes of `UNSUPPORTED`; and neither, a code that
        // never stops loading (`event_too_large` refuses an append). Every ledger code falls in
        // exactly one of them (#441, review of #442).
        let (schema, too_large) = (EVENT_SCHEMA, EVENT_TOO_LARGE);
        let broken_group: Vec<&str> = broken.iter().copied().chain([schema.id()]).collect();
        let neither = [too_large.id()];
        for code in &all {
            let groups = [
                broken_group.contains(&code.id()),
                unsupported.contains(&code.id()),
                neither.contains(&code.id()),
            ];
            assert_eq!(
                groups.iter().filter(|member| **member).count(),
                1,
                "{}",
                code.id()
            );
        }
        assert_eq!(
            broken_group.len() + unsupported.len() + neither.len(),
            all.len()
        );
        let minimum = MinimumEngineVersion::new(EngineVersion::new("0.3.0"));
        assert_eq!(minimum.found(), json!({"min_engine_version": "0.3.0"}));
        // The shape of `found` leaves out what is absent and keeps only a scalar.
        let revision = crate::hash::Revision::new(Sha256::from_digest(&[2; 32]));
        let seq = Some(crate::event::Seq::new(4));
        let found = BrokenLine::new(Some(&json!("abc")), seq, Some(revision.clone()));
        assert_eq!(
            found.found(),
            json!({"value": "abc", "seq": 4, "revision": revision.as_str()})
        );
        assert_eq!(
            BrokenLine::new(Some(&json!({"a": 1})), None, None).found(),
            json!({})
        );
        assert_eq!(
            serde_json::from_value::<BrokenLine>(json!({"seq": 4})).unwrap(),
            BrokenLine::new(None, seq, None)
        );
    }

    // Exhaustive: a new variant does not compile until it gets a position here, and then
    // the test fails until ALL lists it in that position.
    const fn position(reason: Reason) -> usize {
        match reason {
            Reason::Syntax => 0,
            Reason::Missing => 1,
            Reason::UnknownField => 2,
            Reason::Duplicate => 3,
            Reason::Type => 4,
            Reason::Enum => 5,
            Reason::Conflict => 6,
            Reason::Requires => 7,
            Reason::Range => 8,
            Reason::Length => 9,
            Reason::State => 10,
            Reason::Stale => 11,
            Reason::Internal => 12,
        }
    }

    #[test]
    fn all_lists_every_reason_once_in_order() {
        const COUNT: usize = 13;
        assert_eq!(Reason::ALL.len(), COUNT);
        for (i, reason) in Reason::ALL.into_iter().enumerate() {
            assert_eq!(position(reason), i);
        }
    }

    #[test]
    fn reasons_are_the_documented_enum_of_adr_0009() {
        let ids: Vec<&str> = Reason::ALL.iter().map(|r| r.id()).collect();
        assert_eq!(
            ids,
            [
                "syntax",
                "missing",
                "unknown_field",
                "duplicate",
                "type",
                "enum",
                "conflict",
                "requires",
                "range",
                "length",
                "state",
                "stale",
                "internal",
            ]
        );
    }

    #[test]
    fn a_pointer_is_empty_or_starts_with_a_slash() {
        assert_eq!(Pointer::root().as_str(), "");
        assert_eq!(Pointer::parse("").unwrap(), Pointer::root());
        for valid in ["/", "/issue/title", "/a~0b/c~1d", "/0", "//"] {
            assert_eq!(at(valid).as_str(), valid);
            assert_eq!(at(valid).to_string(), valid);
        }
    }

    #[test]
    fn a_pointer_grows_by_one_escaped_token_at_a_time() {
        let root = Pointer::root();
        assert_eq!(root.join("issue").as_str(), "/issue");
        assert_eq!(root.join("issue").join("title").as_str(), "/issue/title");
        assert_eq!(root.join("a/b~c").as_str(), "/a~1b~0c");
        assert_eq!(root.join("~1").as_str(), "/~01");
        assert_eq!(root.join("").as_str(), "/");
        assert_eq!(root.join("goals").join_index(0).as_str(), "/goals/0");
        assert_eq!(root.join_index(12).as_str(), "/12");
        // Every pointer built this way is one that parse accepts as written.
        let built = root.join("x~/y").join_index(3).join("");
        assert_eq!(Pointer::parse(built.as_str()), Some(built.clone()));
        // Pushing in place writes what joining writes.
        let mut pushed = Pointer::root();
        pushed.push("x~/y");
        pushed.push_index(3);
        pushed.push("");
        assert_eq!(pushed, built);
    }

    #[test]
    fn a_pointer_out_of_the_form_of_rfc_6901_is_refused() {
        for invalid in ["issue", "issue/title", " /a", "/a~", "/a~2", "/~x", "~0"] {
            assert_eq!(Pointer::parse(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn an_error_carries_its_code_message_pointer_and_reason_as_data() {
        let error = Error::new(
            INVALID_INPUT,
            "The issue has no title.",
            at("/issue/title"),
            Reason::Missing,
        );
        assert_eq!(error.code().id(), "invalid_input");
        assert_eq!(error.message(), "The issue has no title.");
        assert_eq!(error.pointer().as_str(), "/issue/title");
        assert_eq!(error.reason(), Reason::Missing);
        assert_eq!(error.pointers(), None);
        assert_eq!(error.expected(), None);
        assert_eq!(error.fix(), None);
        assert_eq!(error.location(), None);
    }

    #[test]
    fn display_names_the_code_the_reason_the_place_and_the_message() {
        let error = Error::new(
            INVALID_INPUT,
            "Unknown field.",
            at("/stpe"),
            Reason::UnknownField,
        );
        assert_eq!(
            error.to_string(),
            "invalid_input: unknown_field at /stpe: Unknown field."
        );
        let root = Error::new(INVALID_INPUT, "Not JSON.", Pointer::root(), Reason::Syntax);
        assert_eq!(
            root.to_string(),
            "invalid_input: syntax at the root of the input: Not JSON."
        );
    }

    #[test]
    fn it_is_a_standard_error_without_a_source() {
        let error: Box<dyn std::error::Error> = Box::new(Error::new(
            FIXTURE_STALE,
            "The revision is stale.",
            at("/revision"),
            Reason::Stale,
        ));
        assert!(error.source().is_none());
        assert_eq!(
            error.to_string(),
            "fixture_stale: stale at /revision: The revision is stale."
        );
    }

    #[test]
    fn every_reason_serialises_as_its_identifier() {
        for reason in Reason::ALL {
            assert_eq!(serde_json::to_value(reason).unwrap(), json!(reason.id()));
        }
    }

    #[test]
    fn a_code_and_a_pointer_serialise_as_strings() {
        assert_eq!(
            serde_json::to_value(INVALID_INPUT).unwrap(),
            json!("invalid_input")
        );
        assert_eq!(serde_json::to_value(at("/a~1b")).unwrap(), json!("/a~1b"));
    }

    #[test]
    fn absent_fields_are_left_out_of_the_serialised_error() {
        let error = Error::new(
            INVALID_INPUT,
            "No problem.",
            at("/problem"),
            Reason::Missing,
        );
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            json!({
                "code": "invalid_input",
                "message": "No problem.",
                "pointer": "/problem",
                "reason": "missing",
            })
        );
    }

    #[test]
    fn empty_lists_are_given_as_none_not_left_out() {
        // ADR 0009 C2: absent means not given, [] means none (SPEC-0001 R13: no status is
        // allowed out of a terminal one).
        let error = Error::new(
            FIXTURE_REFUSED,
            "A done task does not change status.",
            at("/status"),
            Reason::State,
        )
        .with_pointers(Vec::<Pointer>::new())
        .with_expected(Vec::<serde_json::Value>::new());
        assert_eq!(error.pointers(), Some(&[][..]));
        assert_eq!(error.expected(), Some(&[][..]));
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            json!({
                "code": "fixture_refused",
                "message": "A done task does not change status.",
                "pointer": "/status",
                "pointers": [],
                "reason": "state",
                "expected": [],
            })
        );
    }

    fn conflict() -> Error {
        Error::new(
            FIXTURE_CONFLICT,
            "Two operations change R2.",
            at("/operations/1"),
            Reason::Conflict,
        )
        .with_pointers([at("/operations/0"), at("/operations/1")])
        .with_expected([json!(1), json!("two")])
        .with_fix("removed")
        .with_location(Source::File {
            file: ProjectPath::new("specs/0001-artifact-model/spec.md"),
            line: Some(Line::new(number(42))),
        })
    }

    #[test]
    fn an_error_serialises_every_field_of_c3_with_its_source() {
        let error = conflict();
        assert_eq!(
            error.pointers(),
            Some(&[at("/operations/0"), at("/operations/1")][..])
        );
        assert_eq!(error.expected(), Some(&[json!(1), json!("two")][..]));
        assert_eq!(error.fix(), Some(&json!("removed")));
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            json!({
                "code": "fixture_conflict",
                "message": "Two operations change R2.",
                "pointer": "/operations/1",
                "pointers": ["/operations/0", "/operations/1"],
                "reason": "conflict",
                "expected": [1, "two"],
                "fix": "removed",
                "source": {"file": "specs/0001-artifact-model/spec.md", "line": 42},
            })
        );
    }

    #[test]
    fn an_error_of_a_part_is_written_from_the_root_of_the_input() {
        // SPEC-0004 R36: the errors of a layer point into the layers.
        let at = |text: &str| Pointer::parse(text).unwrap();
        let error = Error::new(Code::new("x"), "m", at("/limit"), Reason::UnknownField)
            .with_pointers([at("/a")])
            .with_fix("limits")
            .under(&at("/project/document"));
        assert_eq!(error.pointer().as_str(), "/project/document/limit");
        assert_eq!(error.pointers().unwrap(), [at("/project/document/a")]);
        assert_eq!(at("").under(&at("/x")), at("/x"));
        assert_eq!(at("/a~1b").under(&at("")), at("/a~1b"));
        let moved = error.moved_to(at("/environment/WAYLOOP_X"));
        assert_eq!(moved.pointer().as_str(), "/environment/WAYLOOP_X");
        assert_eq!(moved.pointers(), None);
        assert_eq!(moved.fix(), Some(&serde_json::json!("limits")));
        assert_eq!(moved.without_fix().fix(), None);
    }

    #[test]
    fn an_error_of_a_document_names_its_index() {
        // SPEC-0004 R2: the pointer of an error of a document is relative to that document.
        let error = Error::new(INVALID_INPUT, "No title.", at("/title"), Reason::Missing);
        assert_eq!(error.document(), None);
        for index in [0, 3] {
            let error = error.clone().with_document(index);
            assert_eq!(error.document(), Some(index));
            assert_eq!(
                serde_json::to_value(&error).unwrap()["document"],
                json!(index)
            );
        }
    }

    #[test]
    fn an_error_names_the_other_documents_of_its_condition_in_related() {
        // ADR 0009, amendment of 2026-11-25: each other place has its document, a pointer
        // relative to it, and the members of its source when it was stored, in the entry
        // itself (C4); none leaves `related` out.
        let error = Error::new(INVALID_INPUT, "Same id.", at("/id"), Reason::Duplicate)
            .with_document(0)
            .with_related(Vec::<Related>::new());
        assert_eq!(error.related(), None);
        assert!(
            serde_json::to_value(&error)
                .unwrap()
                .get("related")
                .is_none()
        );
        let stored = Source::File {
            file: ProjectPath::new("plan/items/TASK-0107.yaml"),
            line: Some(Line::new(number(3))),
        };
        let error = error.with_related([
            Related::new(1, at("/id"), Some(stored.clone())),
            Related::new(2, at("/id"), None),
        ]);
        let related = error.related().unwrap();
        assert_eq!(
            (
                related[0].document(),
                related[0].pointer(),
                related[0].location()
            ),
            (1, &at("/id"), Some(&stored))
        );
        assert_eq!(related[1].location(), None);
        let value = serde_json::to_value(&error).unwrap();
        assert_eq!(
            value["related"],
            json!([
                {"document": 1, "pointer": "/id", "file": "plan/items/TASK-0107.yaml", "line": 3},
                {"document": 2, "pointer": "/id"},
            ])
        );
        assert_eq!(
            serde_json::from_value::<Error>(value.clone()).unwrap(),
            error
        );
        // An empty list read is no other place: absent, as the type writes it.
        let mut empty = value;
        empty["related"] = json!([]);
        let read = serde_json::from_value::<Error>(empty).unwrap();
        assert_eq!(read.related(), None);
        for (other, form) in [
            (json!({"issue": 4}), Some(json!({"issue": 4}))),
            (json!({"milestone": 2}), Some(json!({"milestone": 2}))),
            (
                json!({"file": "plan/briefs/BRIEF-0001.yaml"}),
                Some(json!({"file": "plan/briefs/BRIEF-0001.yaml"})),
            ),
            // The rules of `source`: one form, `line` only with `file`.
            (json!({"line": 3}), None),
            (json!({"issue": 4, "milestone": 2}), None),
            (
                json!({"file": "plan/briefs/BRIEF-0001.yaml", "issue": 4}),
                None,
            ),
        ] {
            let mut entry = json!({"document": 1, "pointer": "/id"});
            entry
                .as_object_mut()
                .unwrap()
                .extend(other.as_object().unwrap().clone());
            let read = serde_json::from_value::<Related>(entry);
            match form {
                Some(form) => {
                    let related = read.unwrap();
                    let source = serde_json::to_value(related.location().unwrap()).unwrap();
                    assert_eq!(source, form);
                }
                None => assert!(read.is_err(), "{other}"),
            }
        }
    }

    #[test]
    fn each_form_of_source_serialises_with_its_own_fields() {
        let cases = [
            (
                Source::File {
                    file: ProjectPath::new("plan/items/TASK-0001.yaml"),
                    line: Some(Line::new(number(7))),
                },
                json!({"file": "plan/items/TASK-0001.yaml", "line": 7}),
            ),
            (
                Source::Issue {
                    issue: IssueNumber::new(number(252)),
                },
                json!({"issue": 252}),
            ),
            (
                Source::Milestone {
                    milestone: MilestoneNumber::new(number(3)),
                },
                json!({"milestone": 3}),
            ),
        ];
        for (source, expected) in cases {
            let error = Error::new(INVALID_INPUT, "No title.", at("/title"), Reason::Missing)
                .with_location(source.clone());
            assert_eq!(error.location(), Some(&source));
            assert_eq!(serde_json::to_value(&error).unwrap()["source"], expected);
        }
    }

    // Codes of the tests only, one per shape of `found` that SPEC-0002 and SPEC-0003 give (an
    // issue number, a dispatch, a size in size tokens, an integer). They are spelt so that no
    // code of a specification has their name: the codes of the engine are declared once, in
    // `wayloop_core::state::codes`.
    const ISSUE_SHAPE: FoundCode<IssueNumber> = FoundCode::new("fixture_issue");
    const DISPATCH_SHAPE: FoundCode<DispatchRef> = FoundCode::new("fixture_dispatch");
    const SIZE_SHAPE: FoundCode<SizeTokens> = FoundCode::new("fixture_size");
    const INTEGER_SHAPE: FoundCode<i64> = FoundCode::new("fixture_integer");

    #[test]
    fn found_is_left_out_when_absent_and_never_null() {
        let error = Error::new(INVALID_INPUT, "No title.", at("/title"), Reason::Missing);
        assert_eq!(error.found(), None);
        let written = serde_json::to_value(&error).unwrap();
        assert!(written.get("found").is_none(), "{written}");
        // A `found` read as null is not given (ADR 0009 C2): read as absent, written as absent.
        let mut null = written;
        null["found"] = json!(null);
        let read = serde_json::from_value::<Error>(null).unwrap();
        assert_eq!(read.found(), None);
        assert!(serde_json::to_value(&read).unwrap().get("found").is_none());
    }

    #[test]
    fn found_is_set_by_its_code_in_the_shape_of_the_code() {
        // An issue number, the shape of `lane_busy` (SPEC-0002 R19).
        let busy = ISSUE_SHAPE.error(
            "Issue 7 occupies the lane.",
            at("/issue"),
            Reason::Conflict,
            &IssueNumber::new(number(7)),
        );
        assert_eq!(busy.code(), ISSUE_SHAPE.code());
        assert_eq!(busy.code().id(), "fixture_issue");
        assert_eq!(busy.found(), Some(&json!(7)));
        let written = serde_json::to_value(&busy).unwrap();
        assert_eq!(written["found"], json!(7));
        assert_eq!(serde_json::from_value::<Error>(written).unwrap(), busy);
        // A dispatch, a digest: the shape of `dispatch_open` (SPEC-0002 I3).
        let hash = Sha256::from_digest(&[3; 32]);
        let open = DISPATCH_SHAPE.error(
            "A dispatch is open.",
            at("/issue"),
            Reason::State,
            &DispatchRef::new(hash.clone()),
        );
        assert_eq!(open.found(), Some(&json!(hash.as_str())));
        // A size in size tokens: the shape of `handover_budget` (SPEC-0003 R12).
        let budget = SIZE_SHAPE.error(
            "Too large.",
            Pointer::root(),
            Reason::Length,
            &SizeTokens::new(1_300),
        );
        assert_eq!(budget.found(), Some(&json!(1_300)));
        // An integer, which may be negative: the shape of `limit_range` (SPEC-0002 R53).
        let limit = INTEGER_SHAPE.error("Too small.", at("/limits/attempts"), Reason::Range, &-1);
        assert_eq!(limit.found(), Some(&json!(-1)));
        assert_eq!((-1_i64).found(), json!(-1));
        assert_eq!(
            format!("{ISSUE_SHAPE:?}"),
            r#"FoundCode(Code("fixture_issue"))"#
        );
    }

    /// A shape that breaks the contract of [`Found`]: it writes null.
    struct NullShape;

    impl Found for NullShape {
        fn found(&self) -> serde_json::Value {
            serde_json::Value::Null
        }
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "a shape of `found` wrote null")]
    fn a_shape_that_writes_null_is_a_defect() {
        const NULL_SHAPED: FoundCode<NullShape> = FoundCode::new("null_shaped");
        let _ = NULL_SHAPED.error("Null.", Pointer::root(), Reason::State, &NullShape);
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn a_shape_that_writes_null_leaves_found_out_in_a_release_build() {
        const NULL_SHAPED: FoundCode<NullShape> = FoundCode::new("null_shaped");
        let error = NULL_SHAPED.error("Null.", Pointer::root(), Reason::State, &NullShape);
        assert_eq!(error.found(), None);
    }

    #[test]
    fn a_line_of_the_ledger_is_a_source_of_its_own() {
        // SPEC-0003, Contracts of the ledger (Q10): `{ledger, line}`, the segment relative to
        // the git common directory and its line from 1.
        let ledger = Source::Ledger {
            ledger: CommonDirPath::new("wayloop/ledger.jsonl"),
            line: Line::new(number(12)),
        };
        let error = Error::new(INVALID_INPUT, "Broken.", at("/hash"), Reason::Conflict)
            .with_location(ledger.clone());
        let written = serde_json::to_value(&error).unwrap();
        assert_eq!(
            written["source"],
            json!({"ledger": "wayloop/ledger.jsonl", "line": 12})
        );
        assert_eq!(
            serde_json::from_value::<Source>(written["source"].clone()).unwrap(),
            ledger
        );
        for wrong in [
            json!({"ledger": "wayloop/ledger.jsonl"}),
            json!({"ledger": "wayloop/ledger.jsonl", "line": 2, "file": "a.md"}),
            json!({"ledger": "wayloop/ledger.jsonl", "line": 2, "issue": 1}),
        ] {
            assert!(
                serde_json::from_value::<Source>(wrong.clone()).is_err(),
                "{wrong}"
            );
        }
        let related = serde_json::from_value::<Related>(
            json!({"document": 0, "pointer": "", "ledger": "wayloop/ledger.jsonl", "line": 3}),
        )
        .unwrap();
        assert_eq!(
            related.location(),
            Some(&Source::Ledger {
                ledger: CommonDirPath::new("wayloop/ledger.jsonl"),
                line: Line::new(number(3)),
            })
        );
    }

    #[test]
    fn a_report_needs_at_least_one_error() {
        assert!(ErrorReport::from_errors([]).is_none());
    }

    #[test]
    fn a_report_keeps_its_first_error_at_the_top_level() {
        let (first, second) = unknown_then_missing();
        let report = ErrorReport::from_errors([first.clone(), second.clone()]).unwrap();
        assert_eq!(report.first(), &first);
        assert_eq!(
            report.errors().collect::<Vec<_>>(),
            [&first, &second],
            "every error, in the order found"
        );
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(
            value,
            json!({
                "code": "invalid_input",
                "message": "Unknown field.",
                "pointer": "/problema",
                "reason": "unknown_field",
                "fix": "problem",
                "errors": [
                    {
                        "code": "invalid_input",
                        "message": "Unknown field.",
                        "pointer": "/problema",
                        "reason": "unknown_field",
                        "fix": "problem",
                    },
                    {
                        "code": "invalid_input",
                        "message": "No problem.",
                        "pointer": "/problem",
                        "reason": "missing",
                    },
                ],
                "errors_omitted": 0,
            })
        );
        let mut top = value.as_object().unwrap().clone();
        top.remove("errors");
        top.remove("errors_omitted");
        assert_eq!(serde_json::Value::Object(top), value["errors"][0]);
    }

    #[test]
    fn a_report_of_one_error_lists_it_once_in_errors() {
        let only = Error::new(FIXTURE_STALE, "Stale.", at("/revision"), Reason::Stale);
        let report = ErrorReport::from_errors([only.clone()]).unwrap();
        assert_eq!(report.errors().collect::<Vec<_>>(), [&only]);
        assert_eq!(
            serde_json::to_value(&report).unwrap()["errors"],
            json!([serde_json::to_value(&only).unwrap()])
        );
    }

    #[test]
    fn a_full_report_serialises_its_fields_in_the_order_of_c3() {
        let report = ErrorReport::from_errors([conflict()]).unwrap();
        let error = concat!(
            r#""code":"fixture_conflict","message":"Two operations change R2.","#,
            r#""pointer":"/operations/1","pointers":["/operations/0","/operations/1"],"#,
            r#""reason":"conflict","expected":[1,"two"],"fix":"removed","#,
            r#""source":{"file":"specs/0001-artifact-model/spec.md","line":42}"#,
        );
        assert_eq!(
            serde_json::to_string(&report).unwrap(),
            format!("{{{error},\"errors\":[{{{error}}}],\"errors_omitted\":0}}")
        );
    }

    #[test]
    fn a_report_is_a_standard_error_listing_every_error_on_its_own_line() {
        let (first, second) = unknown_then_missing();
        let report: Box<dyn std::error::Error> =
            Box::new(ErrorReport::from_errors([first, second]).unwrap());
        assert!(report.source().is_none());
        assert_eq!(
            report.to_string(),
            "invalid_input: unknown_field at /problema: Unknown field.\n\
             invalid_input: missing at /problem: No problem."
        );
    }

    #[test]
    fn a_null_fix_is_no_fix() {
        // ADR 0009 C2: null means not given.
        let error = Error::new(INVALID_INPUT, "No.", at("/a"), Reason::Type)
            .with_fix(serde_json::Value::Null);
        assert_eq!(error.fix(), None);
        assert!(serde_json::to_value(&error).unwrap().get("fix").is_none());
        let error = error.with_fix(0);
        assert_eq!(error.fix(), Some(&json!(0)));
    }

    #[test]
    fn a_pointer_is_read_only_in_the_form_of_rfc_6901() {
        let read: Pointer = serde_json::from_value(json!("/a~1b")).unwrap();
        assert_eq!(read, at("/a~1b"));
        assert!(serde_json::from_value::<Pointer>(json!("a")).is_err());
        assert!(serde_json::from_value::<Pointer>(json!("/a~2")).is_err());
    }

    #[test]
    fn a_source_is_read_as_exactly_one_form() {
        let read = |value| serde_json::from_value::<Source>(value);
        assert_eq!(
            read(json!({"file": "a.md", "line": 2, "later": true})).unwrap(),
            Source::File {
                file: ProjectPath::new("a.md"),
                line: Some(Line::new(number(2)))
            }
        );
        assert_eq!(
            read(json!({"issue": 252})).unwrap(),
            Source::Issue {
                issue: IssueNumber::new(number(252))
            }
        );
        assert_eq!(
            read(json!({"milestone": 3})).unwrap(),
            Source::Milestone {
                milestone: MilestoneNumber::new(number(3))
            }
        );
        // The line is written only when it is known (SPEC-0004 R2).
        assert_eq!(
            read(json!({"file": "a.md"})).unwrap(),
            Source::File {
                file: ProjectPath::new("a.md"),
                line: None
            }
        );
        for wrong in [
            json!({}),
            json!({"line": 2}),
            json!({"issue": 1, "milestone": 2}),
            json!({"file": "a.md", "line": 2, "issue": 1}),
            json!({"issue": 0}),
        ] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
    }

    /// `count` errors, each at its own pointer.
    fn numbered_errors(count: usize) -> Vec<Error> {
        (0..count)
            .map(|i| {
                Error::new(
                    Code::new("invalid_input"),
                    "Missing.",
                    Pointer::root().join_index(i),
                    Reason::Missing,
                )
            })
            .collect()
    }

    #[test]
    fn a_report_lists_at_most_its_cap_and_counts_the_others() {
        // #416: at most `REPORT_ERRORS_MAX` errors, the first ones in the order found; the
        // others are counted in `errors_omitted`, always written, 0 when none is left out
        // (decided by the maintainer on 2026-11-30).
        use crate::contract::rules::REPORT_ERRORS_MAX;
        let full = ErrorReport::from_errors(numbered_errors(REPORT_ERRORS_MAX)).unwrap();
        assert_eq!(full.errors().count(), REPORT_ERRORS_MAX);
        assert_eq!(full.omitted().get(), 0);
        let written = serde_json::to_value(&full).unwrap();
        assert_eq!(written["errors_omitted"], json!(0), "{written}");
        assert_eq!(
            serde_json::from_value::<ErrorReport>(written.clone()).unwrap(),
            full
        );
        // The member is required: a report without it is refused.
        let mut without = written;
        without.as_object_mut().unwrap().remove("errors_omitted");
        assert!(serde_json::from_value::<ErrorReport>(without).is_err());
        let over = ErrorReport::from_errors(numbered_errors(REPORT_ERRORS_MAX + 7)).unwrap();
        assert_eq!(over.errors().count(), REPORT_ERRORS_MAX);
        assert_eq!(over.omitted().get(), 7);
        assert_eq!(
            over.errors().last().unwrap().pointer().to_string(),
            format!("/{}", REPORT_ERRORS_MAX - 1)
        );
        let written = serde_json::to_value(&over).unwrap();
        assert_eq!(written["errors_omitted"], json!(7));
        assert_eq!(
            serde_json::from_value::<ErrorReport>(written.clone()).unwrap(),
            over
        );
        assert!(over.to_string().ends_with("7 more errors are not listed."));
        // A reader that keeps the first errors and only counts the others gives the same
        // report, without building the errors it does not keep.
        let mut kept = KeptErrors::default();
        for error in numbered_errors(REPORT_ERRORS_MAX) {
            kept.push(error);
        }
        assert!(kept.is_full());
        for _ in 0..7 {
            // Were the error built, its failure would be given back and `unwrap` would fail.
            kept.push_with(|| Err::<Error, _>("built when full"))
                .unwrap();
        }
        assert_eq!(kept.into_report().unwrap(), over);
        // Errors are omitted only from a full list, and a list is never longer than its bound.
        let mut short = written.clone();
        short["errors"].as_array_mut().unwrap().pop();
        assert!(serde_json::from_value::<ErrorReport>(short).is_err());
        let mut long = written;
        let extra = long["errors"][1].clone();
        long["errors"].as_array_mut().unwrap().push(extra);
        let refused = serde_json::from_value::<ErrorReport>(long)
            .unwrap_err()
            .to_string();
        assert!(refused.contains("at most"), "{refused}");
        // The descriptions state the bound of the constant.
        let schema = crate::contract::schema_for::<ErrorReport>(crate::contract::Direction::Output)
            .unwrap()
            .to_string();
        assert!(schema.contains(&format!("at most {REPORT_ERRORS_MAX};")));
        assert!(schema.contains(&format!("`errors` lists {REPORT_ERRORS_MAX};")));
    }

    #[test]
    fn pop_removes_the_token_pushed_last() {
        let mut at = Pointer::root();
        at.pop();
        assert_eq!(at.as_str(), "");
        at.push("a/b~");
        at.push_index(12);
        at.push("");
        assert_eq!(at.as_str(), "/a~1b~0/12/");
        at.pop();
        assert_eq!(at.as_str(), "/a~1b~0/12");
        at.pop();
        assert_eq!(at.as_str(), "/a~1b~0");
        at.pop();
        assert_eq!(at, Pointer::root());
    }

    #[test]
    fn no_sequence_of_pushes_gives_a_report_its_reader_refuses() {
        // #420, review: a collector of errors builds only reports that read back as they were
        // written, whatever the number of errors pushed, and whether each was pushed or
        // built on demand.
        use crate::contract::rules::REPORT_ERRORS_MAX;
        assert!(KeptErrors::default().into_report().is_none());
        for count in 1..=2 * REPORT_ERRORS_MAX + 1 {
            let mut kept = KeptErrors::default();
            for (i, error) in numbered_errors(count).into_iter().enumerate() {
                if i % 2 == 0 {
                    kept.push(error);
                } else {
                    kept.push_with(|| Ok::<_, ()>(error)).unwrap();
                }
            }
            assert_eq!(kept.is_full(), count >= REPORT_ERRORS_MAX, "{count}");
            assert_eq!(kept.kept().len(), count.min(REPORT_ERRORS_MAX), "{count}");
            assert_eq!(kept.is_empty(), count == 0, "{count}");
            // #423: errors counted by another reader are added only to a full list, so that
            // the report still reads back; 0 more errors are accepted on any list.
            let mut counted = kept.clone();
            assert!(counted.omit(0), "{count}");
            assert_eq!(counted.omit(3), count >= REPORT_ERRORS_MAX, "{count}");
            let added = if count >= REPORT_ERRORS_MAX { 3 } else { 0 };
            assert_eq!(counted.counted(), kept.counted() + added, "{count}");
            let counted = counted.into_report().unwrap();
            assert_eq!(
                serde_json::from_value::<ErrorReport>(serde_json::to_value(&counted).unwrap())
                    .unwrap(),
                counted,
                "{count}"
            );
            let (listed, omitted) = kept.clone().into_parts();
            assert_eq!(listed, kept.kept(), "{count}");
            assert_eq!(omitted, kept.counted(), "{count}");
            let report = kept.into_report().unwrap();
            assert_eq!(
                report.errors().count(),
                count.min(REPORT_ERRORS_MAX),
                "{count}"
            );
            assert_eq!(
                report.omitted().get(),
                u64::try_from(count.saturating_sub(REPORT_ERRORS_MAX)).unwrap(),
                "{count}"
            );
            let written = serde_json::to_value(&report).unwrap();
            assert_eq!(
                serde_json::from_value::<ErrorReport>(written).unwrap(),
                report,
                "{count}"
            );
            assert_eq!(
                ErrorReport::from_errors(numbered_errors(count)).unwrap(),
                report
            );
        }
        // An error that cannot be built is not counted, and its failure is given back.
        let mut kept = KeptErrors::default();
        assert_eq!(
            kept.push_with(|| Err::<Error, _>("no room")),
            Err("no room")
        );
        assert!(kept.into_report().is_none());
    }

    #[test]
    fn a_report_is_read_only_when_errors_starts_with_its_members() {
        let (first, second) = unknown_then_missing();
        let report = ErrorReport::from_errors([first, second.clone()]).unwrap();
        let written = serde_json::to_value(&report).unwrap();
        assert_eq!(
            serde_json::from_value::<ErrorReport>(written.clone()).unwrap(),
            report
        );
        let mut empty = written.clone();
        empty["errors"] = json!([]);
        assert!(serde_json::from_value::<ErrorReport>(empty).is_err());
        let mut other = written;
        other["errors"] = json!([serde_json::to_value(&second).unwrap()]);
        let refused = serde_json::from_value::<ErrorReport>(other).unwrap_err();
        assert!(refused.to_string().contains("differs"), "{refused}");
    }
}
