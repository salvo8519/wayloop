//! The command `validate`, version 1 (SPEC-0001; plan of SPEC-0001, Canonical input of
//! `wayloop validate`): its input, closed, and the data of its result, open (ADR 0009 C5).
//!
//! The input schema cannot state every rule of the input: the core also refuses, with the code
//! `command_input`, a member of an entry that belongs to another format, an `origin` with no
//! member or more than one, `lines` or the format `unreadable` without a file origin, a key of
//! `lines` that is not an RFC 6901 pointer and a line that is not an integer from 1. It checks
//! them on the JSON value before it reads the input into these types.

use std::borrow::Cow;
use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::artifact::ArtifactKind;
use crate::contract::rules;
use crate::error::document_index;
use crate::value::{
    AdrNumber, IssueNumber, LanguageTag, Line, MilestoneId, MilestoneNumber, PolicyName,
    ProjectPath, ToolName, free_object_schema,
};
use crate::{Check, Pointer};

crate::contract_enum! {
    /// What an entry of `documents` holds; it chooses which other members are given.
    pub enum EntryFormat {
        /// A JSON value in the normalised form of its type, in `document`, with `lines` for a
        /// file.
        Document = "document",
        /// The text of a living specification (`spec.md`), in `text`.
        Markdown = "markdown",
        /// A file that did not parse, with what the parser reported in `error`.
        Unreadable = "unreadable",
    }
}

impl EntryFormat {
    /// The member that holds the content of an entry of this format, which it requires.
    #[must_use]
    pub const fn content(self) -> &'static str {
        match self {
            EntryFormat::Document => "document",
            EntryFormat::Markdown => "text",
            EntryFormat::Unreadable => "error",
        }
    }

    /// Every member an entry of this format may give, in byte order: `format`, `origin`, the
    /// content and, for a document, `input_kind` and `lines`. The core refuses any other.
    #[must_use]
    pub const fn members(self) -> &'static [&'static str] {
        match self {
            EntryFormat::Document => &["document", "format", "input_kind", "lines", "origin"],
            EntryFormat::Markdown => &["format", "origin", "text"],
            EntryFormat::Unreadable => &["error", "format", "origin"],
        }
    }
}

crate::contract_enum! {
    /// A folder of the project that holds stored artifacts (SPEC-0001, Where artifacts live).
    pub enum ArtifactFolder {
        /// The folder `plan/briefs`: briefs, `BRIEF-<seq>.yaml`.
        PlanBriefs = "plan_briefs",
        /// The folder `plan/council`: council reports, `COUNCIL-<seq>.yaml`.
        PlanCouncil = "plan_council",
        /// The folder `plan/items`: plan items before their tracker item exists.
        PlanItems = "plan_items",
        /// The folder `specs`: living specifications, `<NNNN>-<capability>/spec.md`.
        Specs = "specs",
    }
}

impl ArtifactFolder {
    /// The path of the folder, relative to the root of the project, with `/` separators.
    #[must_use]
    pub const fn path(self) -> &'static str {
        match self {
            Self::PlanBriefs => "plan/briefs",
            Self::PlanCouncil => "plan/council",
            Self::PlanItems => "plan/items",
            Self::Specs => "specs",
        }
    }
}

crate::contract_enum! {
    /// Type of an input (SPEC-0001, Inputs), which has no `kind` member.
    pub enum InputKind {
        /// A pull request: title, body, branch and labels.
        PullRequest = "pull_request",
        /// A commit message: header and body.
        Commit = "commit",
        /// A hand-over submitted by an agent, before the engine fills its own fields.
        HandoverInput = "handover_input",
    }
}

crate::contract_enum! {
    /// Status of an artifact (SPEC-0001 R5), as any type allows it.
    pub enum Status {
        /// Written, not approved.
        Draft = "draft",
        /// Approved by a person.
        Approved = "approved",
        /// A specification written by the survey of an existing project, not approved.
        Surveyed = "surveyed",
        /// Work on it has started.
        Implementing = "implementing",
        /// Delivered; terminal.
        Done = "done",
        /// Replaced by other artifacts; terminal.
        Superseded = "superseded",
    }
}

impl Status {
    /// The terminal statuses of every type: an artifact in one is not changed again (SPEC-0001,
    /// Statuses and transitions).
    pub const TERMINAL: [Status; 2] = [Status::Done, Status::Superseded];

    /// Whether the status is terminal, one of [`Status::TERMINAL`].
    #[must_use]
    pub fn is_terminal(self) -> bool {
        Self::TERMINAL.contains(&self)
    }
}

/// Where a document was read: exactly one of `file`, `issue`, `milestone`, which the core
/// checks. The member present tells the form, with no tag, as for `source` of an error: a choice
/// without a kind, against the letter of ADR 0009 C4, so that the input and the error report
/// write a place the same way (plan of SPEC-0001).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Origin {
    /// Path of the file relative to the root of the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<ProjectPath>,
    /// A tracker issue, by its number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<IssueNumber>,
    /// A tracker milestone, by its number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestone: Option<MilestoneNumber>,
}

/// What the parser of a file reported when it could not read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ParseError {
    /// Line of the fault, counted from 1.
    pub line: Line,
    /// Message of the parser, for a person.
    pub message: String,
    /// The bound of size the file was not loaded for; absent when the fault is of its text
    /// (#416).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bound: Option<ReadBound>,
}

crate::contract_enum! {
    /// The bound of size of the runtime that a file of the set was not loaded for (#416).
    pub enum ReadBound {
        /// The file is larger than the bound of one file.
        File = "file",
        /// Its document would take more than the counted bytes of one document.
        Document = "document",
        /// The files read before it took the counted bytes of the set, or a file before it was
        /// refused for them, so it was not loaded.
        Set = "set",
    }
}

crate::contract_enum! {
    /// Why the roadmap file of the project was not read (#229, decided by the maintainer on
    /// 2026-11-29).
    pub enum RoadmapFault {
        /// The file is not one YAML document whose root is a mapping: not UTF-8, not valid
        /// YAML, empty, several documents or another root. `line` gives where.
        Syntax = "syntax",
        /// The file is larger than the bound of one file, or its document would take more than
        /// the counted bytes of one document, so it was not loaded (#416, decided by the
        /// maintainer on 2026-11-30, replacing `syntax` for these bounds). No `line` applies.
        Length = "length",
        /// The file, or a folder above it, is a symbolic link, which is not followed.
        Link = "link",
        /// Something else is in its place: a folder or a special file for the file, a file for
        /// a folder above it.
        NotAFile = "not_a_file",
        /// The platform did not let the file, or a folder above it, be read, for example for
        /// lack of permission.
        Read = "read",
    }
}

/// The roadmap file of the project exists but was not read, and why (#229, decided by the
/// maintainer on 2026-11-29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RoadmapUnreadable {
    /// Why the file was not read. Named `fault`, not `reason`, so that `reason` keeps the one
    /// vocabulary of the reasons of an error (ADR 0009 C3).
    pub fault: RoadmapFault,
    /// Line of the fault, counted from 1, with the fault `syntax` only: beside another fault it
    /// is refused with the reason `conflict` (SPEC-0001 R28). Absent when no line applies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<Line>,
    /// What the parser or the platform reported, for a person. Absent when there is nothing
    /// more to say than the fault. The warning quotes at most its first 80 characters, then
    /// `...`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl RoadmapUnreadable {
    /// The name of the member of the input of `validate` that holds it, which is also the
    /// pointer of its warning.
    pub const MEMBER: &str = "roadmap_unreadable";
    /// The name of its member `fault`.
    pub const FAULT: &str = "fault";
    /// The name of its member `line`.
    pub const LINE: &str = "line";
}

/// A document in the normalised form of its type, a JSON object checked by the schema of its
/// `kind`, not by the schema of the command.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FreeDocument(pub Map<String, Value>);

impl FreeDocument {
    /// The name of its schema, a free object of the input (ADR 0030 G2, as amended for #256).
    pub const NAME: &'static str = "FreeDocument";
}

impl JsonSchema for FreeDocument {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        Self::NAME.into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        free_object_schema(
            "A document in the normalised form of its type, checked by the schema of its kind.",
        )
    }
}

/// The line, from 1, of each value of a document read from a file, keyed by its RFC 6901
/// pointer into the document. The schema states both rules: the names of its members are in
/// the format `json-pointer` and their values are lines (#307).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Lines(pub BTreeMap<Pointer, Line>);

impl JsonSchema for Lines {
    fn schema_name() -> Cow<'static, str> {
        "Lines".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        rules::map::<Pointer, Line>(
            generator,
            "The line, from 1, of each value of the document, keyed by its RFC 6901 pointer \
             into the document.",
        )
    }
}

/// The line of the value at `pointer` in `lines`, or of the closest value above it that has
/// one. A document nests at most `levels` levels, so `pointer` is first cut to its first
/// `levels` tokens, beyond which no value has a line of its own, then walked up one token at a
/// time: the result is exact, and the work over a pointer from the input stays linear in its
/// length. The one search of a line, for the documents of `validate` and the files of the
/// configuration (review of #56, B1 and N-1).
#[must_use]
pub fn line_of(lines: &BTreeMap<Pointer, Line>, pointer: &str, levels: usize) -> Option<Line> {
    // The `/` that starts the token after the first `levels`, if any, ends the cut.
    let end = pointer
        .match_indices('/')
        .nth(levels)
        .map_or(pointer.len(), |(at, _)| at);
    let mut current = pointer.get(..end)?;
    loop {
        if let Some(line) = lines.get(current) {
            return Some(*line);
        }
        current = current.get(..current.rfind('/')?)?;
    }
}

/// One stored artifact or input. `format` chooses which other members are given: `document`
/// (with `lines` for a file), `markdown` (with `text`), `unreadable` (with `error`, and a
/// `file` origin: only a file can fail to parse).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = entry_rules)]
pub struct DocumentEntry {
    /// Where the document was read; it becomes `source` in every error. Absent for a document
    /// sent directly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// What the entry holds.
    pub format: EntryFormat,
    /// With the format `document`: the document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document: Option<FreeDocument>,
    /// With the format `document` and a file origin: where each value is in the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<Lines>,
    /// With the format `markdown`: the content of the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// With the format `unreadable`: what the parser reported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ParseError>,
    /// With the format `document`, for an input; absent for an artifact.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_kind: Option<InputKind>,
}

/// The member each format requires: its content.
fn entry_rules(schema: &mut Schema) {
    for format in EntryFormat::ALL {
        rules::require_if_equals(schema, "format", format.id(), &[format.content()]);
    }
}

/// The status of one artifact of the set on the default branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BaseStatus {
    /// Identifier of the artifact.
    #[schemars(length(min = 1))]
    pub id: String,
    /// Its status on the default branch.
    pub status: Status,
}

/// The subset of the project policy the artifact model reads (SPEC-0021 R1): the types and
/// scopes of commits and the areas of epics and tasks. Each list is bounded, so that an error
/// that lists the types or the scopes in `expected` never grows with the input
/// (SPEC-0001, Project policy).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Policy {
    /// Types of commits, branches and pull request titles; a bounded list.
    #[schemars(length(max = Policy::TYPES_MAX))]
    pub types: Vec<PolicyName>,
    /// Scopes of commits and pull request titles; a bounded list.
    #[schemars(length(max = Policy::SCOPES_MAX))]
    pub scopes: Vec<PolicyName>,
    /// Areas of epics and tasks, without the `area:` prefix; a bounded list.
    #[schemars(length(max = Policy::AREAS_MAX))]
    pub areas: Vec<PolicyName>,
}

impl Policy {
    /// The most types of a policy.
    pub const TYPES_MAX: usize = 32;
    /// The most scopes of a policy.
    pub const SCOPES_MAX: usize = 256;
    /// The most areas of a policy.
    pub const AREAS_MAX: usize = 256;
}

/// The canonical input of `wayloop validate`: a set of stored artifacts and inputs, validated
/// together in one pass. A member set to null is not given (ADR 0009 C2). Checks whose part of
/// the engine is not built yet are listed in `diagnostics.not_done` of the result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ValidateInput {
    /// One entry per stored artifact or input, in the order the caller sorted them; `[]` means
    /// none. Errors of documents are reported in this order.
    pub documents: Vec<DocumentEntry>,
    /// Statuses on the default branch of the artifacts of this set, for the checks of
    /// transitions and initial statuses (SPEC-0001 R13, R19). Absent: those checks are not
    /// done.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<Vec<BaseStatus>>,
    /// The policy to check against, for a caller whose project has no policy in its
    /// configuration, such as an SDK. Absent: the policy of the project applies, when a layer of
    /// the configuration gives a key of the section `policy`, or else the default policy.
    /// Present while the project has a policy: refused with `command_input`, the reason
    /// `conflict` at `/policy` (SPEC-0001 R21; #540, decided by the maintainer on 2026-12-27).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy: Option<Policy>,
    /// Numbers of the ADRs of the project, for the check `adr_citations`: the warning on a
    /// citation `ADR <NNNN>` with no ADR of that number. Absent: citations are not checked, and
    /// the check is listed in `diagnostics.not_done` with the reason `input_absent`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adrs: Option<Vec<AdrNumber>>,
    /// Identifiers of the milestones listed in the roadmap file of the project, for the check
    /// `links`: a link to one of them resolves, as a link to a milestone of the set does; a
    /// milestone of the set is found first (SPEC-0001, Where artifacts live; #229). Their order
    /// and a repeated identifier have no meaning. Absent: links to milestones resolve against
    /// the milestones of the set only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestones: Option<Vec<MilestoneId>>,
    /// The roadmap file of the project exists but was not read, and why, for the warning
    /// `roadmap_unreadable` (SPEC-0001 R28; #229, decided by the maintainer on 2026-11-29); the
    /// command line then gives no `milestones`. Milestones given beside it still resolve.
    /// Absent: nothing to report, the file was read or does not exist.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roadmap_unreadable: Option<RoadmapUnreadable>,
    /// Language of the project: the language of the prose of a document without its own
    /// `language`. When it is absent and a check needs it, the default is listed in
    /// `meta.defaults_applied`; no check of this version reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<LanguageTag>,
    /// The folders of stored artifacts that exist in the project, when the documents were
    /// discovered there (SPEC-0001 R26). Empty: none exists, for example because the command
    /// did not run at the root of the project, which is reported as a warning. Absent: the
    /// documents were named or sent directly, and the check is not done. Their order and a
    /// repeated folder have no meaning, and the folders are not compared with the `file`
    /// origins of the documents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locations: Option<Vec<ArtifactFolder>>,
}

/// What the engine read of one document. A member is absent when the document does not give
/// it, or gives it with another type.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct DocumentSummary {
    /// Artifact type, from the member `kind` of the document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<ArtifactKind>,
    /// Input type, from `input_kind` of the entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_kind: Option<InputKind>,
    /// Identifier of the artifact: as read after its schema for a type whose schema is built,
    /// as received for a type without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Status of the artifact: after migration to the current version of its schema for a type
    /// whose schema is built, as received for a type without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Where the document was read, as given in the input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
}

crate::contract_enum! {
    /// Where the waiver of a check comes from (SPEC-0021 R2; ADR 0026). A later source, such as
    /// a commit trailer, is a new value, added without breaking a client (ADR 0009 C5).
    pub enum WaiverSource {
        /// A label of the pull request, named in `name`.
        Label = "label",
    }
}

/// The meaning of the member `document` of a waiver.
const WAIVER_DOCUMENT: &str = document_index!("on which the check is waived.");

/// A check not run on one document because the document waives it (SPEC-0021 R2), for the
/// ledger writer, which records its use (SPEC-0021 R7; #160, decided by the maintainer on
/// 2026-11-28).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Waiver {
    /// The document on which the check is waived; its meaning is the text of `WAIVER_DOCUMENT`.
    #[schemars(description = WAIVER_DOCUMENT)]
    pub document: u64,
    /// Identifier of the check waived, as listed in `diagnostics.checks`.
    pub check: Check,
    /// Where the waiver comes from.
    pub by: WaiverSource,
    /// Name of what waives the check: for `label`, the label, spelt as the tracker spells it.
    pub name: ToolName,
}

/// The data of a result of `validate` that accepted the set.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct ValidateData {
    /// One summary per entry of the input `documents`, in the same order; `[]` when the input
    /// has none.
    pub documents: Vec<DocumentSummary>,
    /// Each check waived by a label on one document, in the order of the documents, then of
    /// the checks; `[]` when none is waived.
    pub waivers: Vec<Waiver>,
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_line_of_a_value_is_the_line_of_its_closest_value_within_the_levels() {
        // Review of #56, B1 and N-1: the pointer is cut to its first `levels` tokens, the deepest
        // a document nests, then walked up: the result is exact and the work linear in the
        // length of the pointer.
        use core::num::NonZeroU64;
        use std::collections::BTreeMap;
        let line = |n: u64| super::Line::new(NonZeroU64::new(n).unwrap());
        let lines: BTreeMap<crate::Pointer, super::Line> = [
            (crate::Pointer::parse("/a").unwrap(), line(1)),
            (crate::Pointer::parse("/a/b").unwrap(), line(2)),
        ]
        .into_iter()
        .collect();
        assert_eq!(super::line_of(&lines, "/a/b/c/d", 64), Some(line(2)));
        assert_eq!(super::line_of(&lines, "/a/x", 64), Some(line(1)));
        assert_eq!(super::line_of(&lines, "/z", 64), None);
        assert_eq!(super::line_of(&lines, "/a/b/c/d", 2), Some(line(2)));
        assert_eq!(super::line_of(&lines, "/a/b/c/d", 1), Some(line(1)));
        assert_eq!(super::line_of(&lines, "/a/b", 0), None);
        // A million tokens: cut to 64, then at most 64 lookups of a pointer of 64 tokens.
        let deep = "/a".repeat(1_000_000);
        assert_eq!(super::line_of(&lines, &deep, 64), Some(line(1)));
        let near = format!("/a/b{}", "/c".repeat(1_000_000));
        assert_eq!(super::line_of(&lines, &near, 64), Some(line(2)));
    }

    use super::{
        ArtifactFolder, DocumentEntry, EntryFormat, RoadmapUnreadable, ValidateData, ValidateInput,
    };
    use crate::contract::rules::QUOTED_CHARS;
    use crate::contract::{Direction, schema_for};
    use serde_json::json;

    #[test]
    fn the_meaning_of_each_folder_names_its_path() {
        // Review of #320: the doc comment of each value repeats its path, which `path` holds.
        let schema = schema_for::<ValidateInput>(Direction::Input).unwrap();
        let description = schema["$defs"]["ArtifactFolder"]["description"]
            .as_str()
            .unwrap();
        for folder in ArtifactFolder::ALL {
            let line = format!("- `{}`: The folder `{}`:", folder.id(), folder.path());
            assert!(description.contains(&line), "{line} in {description}");
        }
    }

    #[test]
    fn the_message_of_an_unreadable_roadmap_states_the_bound_of_a_quote() {
        // The warning quotes the message within the one bound of a quote; the description
        // states it, and this test keeps the two equal.
        let schema = schema_for::<ValidateInput>(Direction::Input).unwrap();
        assert!(
            schema["properties"]
                .get(RoadmapUnreadable::MEMBER)
                .is_some()
        );
        let unreadable = &schema["$defs"]["RoadmapUnreadable"];
        assert_eq!(unreadable["required"], json!([RoadmapUnreadable::FAULT]));
        assert!(
            unreadable["properties"]
                .get(RoadmapUnreadable::LINE)
                .is_some()
        );
        let described = unreadable["properties"]["message"]["description"]
            .as_str()
            .unwrap();
        let bound = format!("at most its first {QUOTED_CHARS} characters");
        assert!(described.contains(&bound), "{described}");
    }

    #[test]
    fn the_input_is_closed_its_documents_free_and_its_lines_typed() {
        let schema = schema_for::<ValidateInput>(Direction::Input).unwrap();
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(schema["required"], json!(["documents"]));
        let entry = &schema["$defs"]["DocumentEntry"];
        assert_eq!(entry["additionalProperties"], false);
        let free = &schema["$defs"]["FreeDocument"];
        assert_eq!(free["type"], "object");
        assert!(free.get("additionalProperties").is_none(), "{free}");
        let lines = &schema["$defs"]["Lines"];
        assert_eq!(lines["propertyNames"], json!({"$ref": "#/$defs/Pointer"}));
        assert_eq!(lines["additionalProperties"]["minimum"], 1);
        assert_eq!(
            entry["allOf"][2],
            json!({
                "if": {"properties": {"format": {"const": "unreadable"}}, "required": ["format"]},
                "then": {"required": ["error"]}
            })
        );
        let origin = &schema["$defs"]["Origin"];
        assert_eq!(origin["properties"]["file"]["format"], "project-path");
        assert_eq!(origin["properties"]["issue"]["minimum"], 1);
    }

    #[test]
    fn every_format_gives_its_content_format_and_origin_and_only_members_of_an_entry() {
        let schema = schema_for::<ValidateInput>(Direction::Input).unwrap();
        let entry = &schema["$defs"]["DocumentEntry"]["properties"];
        for format in EntryFormat::ALL {
            let members = format.members();
            assert!(members.is_sorted(), "{format}");
            for given in [format.content(), "format", "origin"] {
                assert!(members.contains(&given), "{format}: {given}");
            }
            for member in members {
                assert!(entry.get(member).is_some(), "{format}: {member}");
            }
        }
        assert_eq!(EntryFormat::Document.members().len(), 5);
    }

    #[test]
    fn the_members_of_the_formats_are_the_members_of_an_entry() {
        // Both ways: every member of an entry belongs to a format, and every member of a format
        // is a member of the entry, in both directions of the schema.
        let union: std::collections::BTreeSet<&str> = EntryFormat::ALL
            .iter()
            .flat_map(|f| f.members().iter().copied())
            .collect();
        for direction in [Direction::Input, Direction::Output] {
            let schema = schema_for::<DocumentEntry>(direction).unwrap();
            let members: std::collections::BTreeSet<&str> = schema["properties"]
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            assert_eq!(union, members, "{direction:?}");
        }
    }

    #[test]
    fn the_data_is_open() {
        let schema = schema_for::<ValidateData>(Direction::Output).unwrap();
        assert!(schema.get("additionalProperties").is_none());
    }

    #[test]
    fn the_waivers_are_always_given_each_with_its_document_check_and_source() {
        // #160, decided by the maintainer on 2026-11-28: `data.waivers`, a list always present,
        // empty when none, of `{document, check, by, name}`, `by` a documented enum.
        let schema = schema_for::<ValidateData>(Direction::Output).unwrap();
        assert_eq!(schema["required"], json!(["documents", "waivers"]));
        assert_eq!(schema["properties"]["waivers"]["type"], "array");
        let waiver = &schema["$defs"]["Waiver"];
        assert_eq!(
            waiver["required"],
            json!(["document", "check", "by", "name"])
        );
        assert_eq!(waiver["properties"]["document"]["minimum"], 0);
        assert_eq!(
            waiver["properties"]["document"]["description"],
            json!(super::WAIVER_DOCUMENT)
        );
        assert_eq!(waiver["properties"]["name"]["minLength"], 1);
        let by = &schema["$defs"]["WaiverSource"];
        assert_eq!(by["enum"], json!(["label"]));
        let description = by["description"].as_str().unwrap();
        assert!(description.contains("- `label`:"), "{description}");
        let written = serde_json::to_value(ValidateData::default()).unwrap();
        assert_eq!(written, json!({"documents": [], "waivers": []}));
    }

    #[test]
    fn an_entry_reads_its_members_by_value() {
        let entry: DocumentEntry = serde_json::from_value(json!({
            "format": "document",
            "document": {"kind": "brief"},
            "origin": {"file": "plan/briefs/BRIEF-0001.yaml"},
            "lines": {"": 1.0, "/kind": 2}
        }))
        .unwrap();
        assert_eq!(entry.format, EntryFormat::Document);
        assert_eq!(entry.lines.unwrap().0["/kind"].get().get(), 2);
        assert_eq!(entry.document.unwrap().0["kind"], "brief");
    }
}
