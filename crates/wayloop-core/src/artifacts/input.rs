//! The canonical input of `validate`, version 1, after it passed the input schema of the
//! command (plan of SPEC-0001, Canonical input of `wayloop validate`).
//!
//! The schema cannot state every rule of the input. [`rules`] refuses, on the JSON value and
//! with the code `command_input`, a member of an entry that belongs to another format
//! (`conflict`), an `origin` with no member (`missing`) or more than one (`conflict`), `lines`
//! without a file origin (`requires`, or `conflict` with another origin), an `unreadable` entry
//! without a file origin (the same reasons: only a file can fail to parse), an identifier
//! given a second time in `base` (`duplicate`, #6), and a `line` of `roadmap_unreadable` beside
//! a fault other than `syntax` (`conflict`, SPEC-0001 R28). [`policy_rules`] refuses a `policy`
//! given beside the policy of the project (`conflict`), and a policy whose lists are not sets
//! or whose types are empty, with the codes of `wayloop init` (SPEC-0001 R21; #540). The keys
//! and the lines of `lines` are rules of the schema (#307).
//!
//! The schema and these rules are two stages: the rules run only on an input the schema
//! accepts, each stage finding all its errors in one pass, entry by entry. An input the schema
//! refuses therefore lists none of the errors of these rules; once it is fixed, the rules may
//! report more.
//!
//! An input that passed the schema and these rules is then read, without its members set to
//! null, which are not given (ADR 0009 C2), into its contract type, [`ValidateInput`]: a
//! failure there is a defect of the engine (ADR 0030 G1).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize as _;
use serde_json::{Map, Value};
use wayloop_schemas::contract::rules::ID;
use wayloop_schemas::validate::{
    ArtifactFolder, BaseStatus, DocumentEntry, EntryFormat, InputKind, Origin, Policy, ReadBound,
    RoadmapFault, RoadmapUnreadable, ValidateInput,
};
use wayloop_schemas::value::{IssueNumber, Line, MilestoneId, MilestoneNumber, ProjectPath};

use crate::artifacts::locations::MAX_NESTING;
use crate::command::COMMAND_INPUT;
use crate::envelope::without_nulls;
use crate::policy::POLICY;
use crate::state::config::{ProjectPolicy, given_policy_errors};
use crate::{Error, Pointer, Reason, Source};

/// The set of `validate`, as the checks read it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Input {
    pub(crate) documents: Vec<Entry>,
    /// The statuses of the artifacts on the default branch, when they are given (R13, R19);
    /// one per identifier, which [`rules`] checks.
    pub(crate) base: Option<Vec<BaseStatus>>,
    /// The folders of the locations that exist, when the documents were discovered.
    pub(crate) locations: Option<Vec<ArtifactFolder>>,
    /// The policy of the input, when it is given; never beside `project` ([`policy_rules`]).
    pub(crate) policy: Option<Policy>,
    /// The policy of the project, read from its effective configuration, when the project has
    /// one (SPEC-0001 R21; #540).
    pub(crate) project: Option<ProjectPolicy>,
    /// The numbers of the ADRs of the project, when they are given.
    pub(crate) adrs: Option<BTreeSet<u64>>,
    /// The identifiers of the milestones of the roadmap file, once each; empty when they are
    /// not given, since links to milestones then resolve against the set only (#229).
    pub(crate) milestones: BTreeSet<String>,
    /// Why the roadmap file was not read, when the caller reports it (#229).
    pub(crate) roadmap_unreadable: Option<RoadmapUnreadable>,
}

/// Where a document was read: the one member of its origin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
    File(ProjectPath),
    Issue(IssueNumber),
    Milestone(MilestoneNumber),
}

/// One entry of `documents`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    /// The origin as given, written back in the summary of the document.
    pub(crate) given: Option<Origin>,
    /// The one member of the origin.
    pub(crate) origin: Option<Place>,
    pub(crate) body: Body,
    /// The line of each value of the document, by its pointer as written.
    pub(crate) lines: BTreeMap<Pointer, Line>,
}

/// What an entry holds, by its `format`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Body {
    /// A document in its normalised form; `input_kind` for an input.
    Document {
        document: Map<String, Value>,
        input_kind: Option<InputKind>,
    },
    /// The text of a living specification, normalised by the core (R12).
    Markdown { text: String },
    /// A file that did not parse, with the line and the message of the parser, and the bound of
    /// size it was not loaded for, if any.
    Unreadable {
        line: Line,
        message: String,
        bound: Option<ReadBound>,
    },
}

impl Body {
    /// The document of a body in the normalised form; `None` for Markdown and an unreadable file.
    pub(crate) const fn document(&self) -> Option<&Map<String, Value>> {
        match self {
            Body::Document { document, .. } => Some(document),
            Body::Markdown { .. } | Body::Unreadable { .. } => None,
        }
    }
}

/// Every error of the rules of `input`, which passed the input schema of the command, that its
/// schema cannot state, with the code `command_input`; the input is refused when there is one.
pub(crate) fn rules(input: &Value) -> Vec<Error> {
    let entries = input
        .get("documents")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut errors = Vec::new();
    let at = Pointer::root().join("documents");
    for (i, entry) in entries.iter().enumerate() {
        if let Some(members) = entry.as_object() {
            entry_rules(members, &at.join_index(i), &mut errors);
        }
    }
    base_rules(input, &mut errors);
    roadmap_rules(input, &mut errors);
    errors
}

/// Every error of the rules of the member `policy` of `input`, which passed the input schema of
/// the command (SPEC-0001 R21; Project policy; SPEC-0004 R40, class 6). When the project has a
/// policy, `project_policy`, a policy of the input is refused whole with `command_input`, the
/// reason `conflict` at `/policy`, without `fix`, whether or not the two are equal (#540,
/// decided by the maintainer on 2026-12-27; the code and the reason of R28, Q10). Otherwise its
/// lists follow the rules of a set, with the codes and the helper of `wayloop init`:
/// `policy_entry_duplicate` and `policy_types_empty` (#540, decided by the maintainer on
/// 2026-12-28). A member set to null is not given (ADR 0009 C2).
///
/// # Errors
///
/// A failure of the engine when a policy the schema accepts does not read as its type (ADR
/// 0030 G1), never a policy read as empty.
pub(crate) fn policy_rules(input: &Value, project_policy: bool) -> Result<Vec<Error>, Box<Error>> {
    let Some(given) = input.get(POLICY).filter(|policy| !policy.is_null()) else {
        return Ok(Vec::new());
    };
    if project_policy {
        let message = "The project has a policy, in the section `policy` of its configuration, \
                       and the input gives one: remove the member `policy` of the input, or \
                       change a layer of the configuration, which `wayloop config show` lists.";
        let at = Pointer::root().join(POLICY);
        return Ok(vec![Error::new(
            COMMAND_INPUT,
            message,
            at,
            Reason::Conflict,
        )]);
    }
    let policy = Policy::deserialize(without_nulls(given)).map_err(|e| {
        defect(format!(
            "A policy the schema accepts does not read into its type: {e}."
        ))
    })?;
    Ok(given_policy_errors(&policy))
}

/// The rule of `roadmap_unreadable` the schema cannot state: only the fault `syntax` has a
/// line (SPEC-0001 R28; #229, decided by the maintainer on 2026-11-29). A `line` beside another
/// fault is refused with the reason `conflict` at the line, without `fix`, since no value
/// written there is accepted (ADR 0009 C3).
fn roadmap_rules(input: &Value, errors: &mut Vec<Error>) {
    let Some(unreadable) = input
        .get(RoadmapUnreadable::MEMBER)
        .and_then(Value::as_object)
    else {
        return;
    };
    let fault = unreadable
        .get(RoadmapUnreadable::FAULT)
        .and_then(Value::as_str);
    let given = unreadable
        .get(RoadmapUnreadable::LINE)
        .is_some_and(|line| !line.is_null());
    let Some(fault) = fault.filter(|f| given && *f != RoadmapFault::Syntax.id()) else {
        return;
    };
    let message = format!(
        "A line is given only with the fault `{}`, not with `{fault}`; remove the line.",
        RoadmapFault::Syntax.id()
    );
    let at = Pointer::root()
        .join(RoadmapUnreadable::MEMBER)
        .join(RoadmapUnreadable::LINE);
    errors.push(Error::new(COMMAND_INPUT, message, at, Reason::Conflict));
}

/// The rule of `base` the schema cannot state: one status per artifact. Each entry whose `id`
/// an earlier entry gives is refused with the reason `duplicate` at its `id`, with the `id` of
/// the first entry, then its own, in `pointers`; the engine does not choose between two
/// statuses (#6). The first entries are found through one map, built once.
fn base_rules(input: &Value, errors: &mut Vec<Error>) {
    let Some(base) = input.get("base").and_then(Value::as_array) else {
        return;
    };
    let at = Pointer::root().join("base");
    let mut first: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, status) in base.iter().enumerate() {
        let Some(id) = status.get(ID).and_then(Value::as_str) else {
            continue;
        };
        let earlier = *first.entry(id).or_insert(i);
        if earlier != i {
            let message = "The base gives a second status to an artifact; give one.".to_owned();
            let own = at.join_index(i).join(ID);
            errors.push(
                Error::new(COMMAND_INPUT, message, own.clone(), Reason::Duplicate)
                    .with_pointers([at.join_index(earlier).join(ID), own]),
            );
        }
    }
}

/// `input`, which passed its schema and [`rules`], read without its members set to null into
/// its contract type and then into the entries the checks read; an internal error when it does
/// not read, or holds what the schema and the rules refuse (ADR 0030 G1). Nothing is invented
/// for a member that should be there.
pub(crate) fn read(input: &Value) -> Result<Input, Box<Error>> {
    let typed = ValidateInput::deserialize(&without_nulls(input)).map_err(|e| {
        defect(format!(
            "An input the schema accepts does not read into its type: {e}."
        ))
    })?;
    let documents = typed
        .documents
        .into_iter()
        .map(entry)
        .collect::<Result<_, _>>()?;
    let adrs = typed
        .adrs
        .map(|numbers| numbers.into_iter().map(|n| n.get().get()).collect());
    let milestones = typed
        .milestones
        .unwrap_or_default()
        .into_iter()
        .map(MilestoneId::into_string)
        .collect();
    Ok(Input {
        documents,
        base: typed.base,
        locations: typed.locations,
        policy: typed.policy,
        project: None,
        adrs,
        milestones,
        roadmap_unreadable: typed.roadmap_unreadable,
    })
}

/// A failure of the engine, boxed: the input holds what its schema and its rules refuse.
fn defect(message: String) -> Box<Error> {
    Box::new(Error::internal(message))
}

/// The entry the checks read from an entry of the contract; an internal error when it lacks
/// the content of its format, which the schema requires, or its origin is not one place,
/// which the rules require.
fn entry(entry: DocumentEntry) -> Result<Entry, Box<Error>> {
    let given = entry.origin;
    let origin = given.clone().map(place).transpose()?;
    let lines = entry.lines.map(|lines| lines.0).unwrap_or_default();
    let format = entry.format;
    let missing = || {
        defect(format!(
            "An entry of the format {format} the schema accepts has no `{}`.",
            format.content()
        ))
    };
    let body = match format {
        EntryFormat::Document => Body::Document {
            document: entry.document.ok_or_else(missing)?.0,
            input_kind: entry.input_kind,
        },
        EntryFormat::Markdown => Body::Markdown {
            text: entry.text.ok_or_else(missing)?,
        },
        EntryFormat::Unreadable => {
            let error = entry.error.ok_or_else(missing)?;
            Body::Unreadable {
                line: error.line,
                message: error.message,
                bound: error.bound,
            }
        }
    };
    Ok(Entry {
        given,
        origin,
        body,
        lines,
    })
}

/// The one member of an origin; an internal error when it gives none or more than one, which
/// [`rules`] refuses.
fn place(origin: Origin) -> Result<Place, Box<Error>> {
    match (origin.file, origin.issue, origin.milestone) {
        (Some(file), None, None) => Ok(Place::File(file)),
        (None, Some(issue), None) => Ok(Place::Issue(issue)),
        (None, None, Some(milestone)) => Ok(Place::Milestone(milestone)),
        _ => Err(defect(
            "An origin the rules accept is not exactly one place.".to_owned(),
        )),
    }
}

/// The rules of one entry, which passed the input schema: its `format` is one of the enum.
fn entry_rules(members: &Map<String, Value>, at: &Pointer, errors: &mut Vec<Error>) {
    let given = |key: &str| members.get(key).filter(|v| !v.is_null());
    let spelling = given("format").and_then(Value::as_str).unwrap_or_default();
    let Some(format) = EntryFormat::from_id(spelling) else {
        return;
    };
    let allowed = format.members();
    for key in members
        .iter()
        .filter(|(k, v)| !v.is_null() && !allowed.contains(&k.as_str()))
        .map(|(k, _)| k)
    {
        let message = format!("The member `{key}` does not belong to the format `{spelling}`.");
        errors.push(
            Error::new(COMMAND_INPUT, message, at.join(key), Reason::Conflict)
                .with_pointers([at.join("format")]),
        );
    }
    let origin = given("origin").map(|o| origin_rules(o, &at.join("origin"), errors));
    // In an entry of another format, `lines` is refused above as a conflict, once. The schema
    // has accepted the input, so `lines` is a map of lines keyed by pointers (#307).
    if given("lines").is_some() && format == EntryFormat::Document {
        needs_file(origin, at, "lines", errors);
    }
    if format == EntryFormat::Unreadable {
        needs_file(origin, at, "format", errors);
    }
}

/// What the origin of an entry is, after its rule: a file, another place, or refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Given {
    File,
    Other,
    Refused,
}

/// Refuses the member `member` of the entry at `at` unless the entry has a file origin:
/// `requires` at the origin when it is absent, `conflict` when it is an issue or a milestone.
/// An origin refused already is not reported again.
fn needs_file(origin: Option<Given>, at: &Pointer, member: &str, errors: &mut Vec<Error>) {
    let (message, reason) = match origin {
        Some(Given::File | Given::Refused) => return,
        Some(Given::Other) => (
            format!("`{member}` needs a document read from a file."),
            Reason::Conflict,
        ),
        None => (
            format!("`{member}` needs the file the document was read from."),
            Reason::Requires,
        ),
    };
    errors.push(
        Error::new(COMMAND_INPUT, message, at.join("origin"), reason)
            .with_pointers([at.join(member)]),
    );
}

/// Refuses an origin with no member or more than one.
fn origin_rules(origin: &Value, at: &Pointer, errors: &mut Vec<Error>) -> Given {
    let members: Vec<&String> = origin
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, _)| k)
                .collect()
        })
        .unwrap_or_default();
    match members.as_slice() {
        [] => {
            let message = "The origin gives none of `file`, `issue` and `milestone`.".to_owned();
            errors.push(Error::new(
                COMMAND_INPUT,
                message,
                at.clone(),
                Reason::Missing,
            ));
            Given::Refused
        }
        [key] if key.as_str() == "file" => Given::File,
        [_] => Given::Other,
        several => {
            let message =
                "The origin gives more than one of `file`, `issue` and `milestone`.".to_owned();
            errors.push(
                Error::new(COMMAND_INPUT, message, at.clone(), Reason::Conflict)
                    .with_pointers(several.iter().map(|key| at.join(key))),
            );
            Given::Refused
        }
    }
}

impl Entry {
    /// Where the value at `pointer` of the document is stored (SPEC-0001 R12): for a file, the
    /// line given for the pointer or for the nearest value that contains it, and no line when
    /// none is given, never a guess; the issue or the milestone otherwise; `None` for a
    /// document sent directly.
    pub(crate) fn source(&self, pointer: &Pointer) -> Option<Source> {
        Some(match self.origin.as_ref()? {
            Place::File(file) => Source::File {
                file: file.clone(),
                line: self.line_of(pointer.as_str()),
            },
            Place::Issue(issue) => Source::Issue { issue: *issue },
            Place::Milestone(milestone) => Source::Milestone {
                milestone: *milestone,
            },
        })
    }

    /// `error`, of this document, with the place where the value at its pointer is stored, when
    /// the document was read from the repository or the tracker.
    pub(crate) fn locate(&self, error: Error) -> Error {
        match self.source(error.pointer()) {
            Some(source) => error.with_location(source),
            None => error,
        }
    }

    fn line_of(&self, pointer: &str) -> Option<Line> {
        wayloop_schemas::validate::line_of(&self.lines, pointer, MAX_NESTING)
    }
}
