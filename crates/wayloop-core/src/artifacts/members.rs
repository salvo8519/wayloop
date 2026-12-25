//! The names of the members of the documents of the artifact model that the checks of the core
//! read or write, as the contract types of `wayloop-schemas` spell them: each is defined once
//! for the core (AGENTS.md, one source for every value). The members every artifact has,
//! `kind`, `schema_version`, `id`, `title`, `status` and `superseded_by`, are those of
//! `wayloop_schemas::contract::rules`; the ones the readers of this module use are re-exported
//! here, and no name is defined in both places. The readers of members, [`text`], [`texts`],
//! [`elements`] and [`texts_in`], serve every check that reads a document the schema accepted.

use serde_json::{Map, Value};
pub(super) use wayloop_schemas::contract::rules::{ID, STATUS, SUPERSEDED_BY};
use wayloop_schemas::validate::Status;

// Members of artifacts.
pub(super) const ACCEPTANCE_CRITERIA: &str = "acceptance_criteria";
pub(super) const AREA: &str = "area";
pub(super) const BRANCH_TYPE: &str = "branch_type";
pub(super) const BRIEF: &str = "brief";
pub(super) const CAPABILITY: &str = "capability";
pub(super) const COMMIT_SCOPE: &str = "commit_scope";
pub(super) const COUNCIL_REPORT: &str = "council_report";
pub(super) const DECISIONS: &str = "decisions";
pub(super) const DEPENDS_ON: &str = "depends_on";
pub(super) const DISSENT: &str = "dissent";
pub(super) const EPIC: &str = "epic";
pub(super) const EXPANDED_FROM: &str = "expanded_from";
pub(super) const EXTRA_SECTIONS: &str = "extra_sections";
pub(super) const INTERFACES: &str = "interfaces";
pub(super) const ISSUE: &str = "issue";
pub(super) const LANGUAGE: &str = "language";
pub(super) const MILESTONE: &str = "milestone";
pub(super) const OPEN_QUESTIONS: &str = "open_questions";
pub(super) const OPERATIONS: &str = "operations";
pub(super) const OWNER: &str = "owner";
pub(super) const PROBLEM: &str = "problem";
pub(super) const QUESTIONS: &str = "questions";
pub(super) const RELATED: &str = "related";
pub(super) const REQUIREMENTS: &str = "requirements";
pub(super) const SCOPE_IN: &str = "scope_in";
pub(super) const SCOPE_OUT: &str = "scope_out";
pub(super) const SPECIFICATION: &str = "specification";
pub(super) const STORIES: &str = "stories";
pub(super) const STORY: &str = "story";
pub(super) const SUBJECT: &str = "subject";
pub(super) const TASK: &str = "task";
pub(super) const TASKS: &str = "tasks";
pub(super) const USER_STORIES: &str = "user_stories";

// Members of the inputs `pull_request` and `commit`; their `title` is at the pointer of the
// title of an artifact, `crate::naming::titles::pointer`.
pub(super) const BODY: &str = "body";
pub(super) const BRANCH: &str = "branch";
pub(super) const HEADER: &str = "header";
pub(super) const LABELS: &str = "labels";

// Members of the parts of artifacts: requirements, acceptance criteria, open questions, extra
// sections, dissent and questions of a council report, operations of a change delta and
// references of a task.
pub(super) const ANSWER: &str = "answer";
pub(super) const DECISION: &str = "decision";
pub(super) const HEADING: &str = "heading";
pub(super) const NAME: &str = "name";
pub(super) const OP: &str = "op";
pub(super) const OPTIONS: &str = "options";
pub(super) const RECOMMENDATION: &str = "recommendation";
pub(super) const REQUIREMENT: &str = "requirement";
pub(super) const RESOLVED: &str = "resolved";
pub(super) const RUBRIC: &str = "rubric";
pub(super) const SPEC: &str = "spec";
pub(super) const TEXT: &str = "text";
pub(super) const VERIFICATION: &str = "verification";

/// The text at `key` of `document`.
pub(super) fn text<'d>(document: &'d Map<String, Value>, key: &str) -> Option<&'d str> {
    document.get(key)?.as_str()
}

/// The status of `document`, the text at `status` when it is a status of the artifact model
/// (SPEC-0001 R5); `None` otherwise. The one reader of a status, for the documents of the set
/// and for those of the default branch.
pub(super) fn status(document: &Map<String, Value>) -> Option<Status> {
    Status::from_id(text(document, STATUS)?)
}

/// The elements of the list at `key` of `document`, each with its index.
pub(super) fn elements<'d>(
    document: &'d Map<String, Value>,
    key: &str,
) -> impl Iterator<Item = (usize, &'d Value)> {
    document
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
}

/// The texts of the list at `key` of `document`, each with its index.
pub(super) fn texts<'d>(
    document: &'d Map<String, Value>,
    key: &str,
) -> impl Iterator<Item = (usize, &'d str)> {
    elements(document, key).filter_map(|(i, v)| Some((i, v.as_str()?)))
}

/// The texts of the list at `key` of `value`, when it is an object, each with its index: the
/// reader of a list inside a part of a document, such as the requirements of a reference.
pub(super) fn texts_in<'d>(value: &'d Value, key: &str) -> impl Iterator<Item = (usize, &'d str)> {
    value
        .as_object()
        .into_iter()
        .flat_map(move |members| texts(members, key))
}
