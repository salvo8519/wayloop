//! A change a command would make, listed by a dry run in `data.changes` in the order it would be
//! applied (SPEC-0004 R26, section Interfaces): one shared type, used by every command that
//! changes files, the tracker or the ledger.
//!
//! It serialises as one object of three forms, told apart by `target` and `action`:
//! `{target: file, action, path}` with `action` `create`, `update` or `delete`;
//! `{target: tracker, action: create, artifact}` for an item that has no number yet, or
//! `{target: tracker, action, issue}` with `action` `update` or `close`; and
//! `{target: ledger, action: append, kind}`, one per event. It is read through the members of
//! every form, and an object that is not exactly one of them is refused. The subset of the core
//! has no `oneOf` and no negation (ADR 0030 G2), so the schema requires the member of each form
//! and the type refuses the rest (ADR 0030 G1).

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::contract::rules;
use crate::event::EventKind;
use crate::value::{ArtifactId, IssueNumber, ProjectPath};

crate::contract_enum! {
    /// What a planned change acts on (SPEC-0004 R26).
    pub enum ChangeTarget {
        /// A file of the project, by its path.
        File = "file",
        /// An item of the tracker: an issue, by its number, or an item to create, by the
        /// identifier of the artifact it will carry.
        Tracker = "tracker",
        /// The ledger, by the kind of the event to append.
        Ledger = "ledger",
    }
}

crate::contract_enum! {
    /// What a planned change does to its target (SPEC-0004 R26).
    pub enum ChangeAction {
        /// Creates a file or an item of the tracker.
        Create = "create",
        /// Changes a file or an issue.
        Update = "update",
        /// Deletes a file.
        Delete = "delete",
        /// Closes an issue.
        Close = "close",
        /// Appends an event to the ledger.
        Append = "append",
    }
}

/// A change a command would make, one of the forms of SPEC-0004 R26: each value is one pair of
/// a target and an action, with the one member that names what it acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedChange {
    /// Creates the file at a path relative to the root of the project.
    CreateFile(ProjectPath),
    /// Changes the file at a path relative to the root of the project.
    UpdateFile(ProjectPath),
    /// Deletes the file at a path relative to the root of the project.
    DeleteFile(ProjectPath),
    /// Creates an item of the tracker, which has no number yet, named by the identifier of the
    /// artifact it will carry.
    CreateItem(ArtifactId),
    /// Changes an issue of the tracker.
    UpdateIssue(IssueNumber),
    /// Closes an issue of the tracker.
    CloseIssue(IssueNumber),
    /// Appends an event of a kind to the ledger.
    AppendEvent(EventKind),
}

impl PlannedChange {
    /// What the change acts on.
    #[must_use]
    pub const fn target(&self) -> ChangeTarget {
        match self {
            Self::CreateFile(_) | Self::UpdateFile(_) | Self::DeleteFile(_) => ChangeTarget::File,
            Self::CreateItem(_) | Self::UpdateIssue(_) | Self::CloseIssue(_) => {
                ChangeTarget::Tracker
            }
            Self::AppendEvent(_) => ChangeTarget::Ledger,
        }
    }

    /// What the change does to its target.
    #[must_use]
    pub const fn action(&self) -> ChangeAction {
        match self {
            Self::CreateFile(_) | Self::CreateItem(_) => ChangeAction::Create,
            Self::UpdateFile(_) | Self::UpdateIssue(_) => ChangeAction::Update,
            Self::DeleteFile(_) => ChangeAction::Delete,
            Self::CloseIssue(_) => ChangeAction::Close,
            Self::AppendEvent(_) => ChangeAction::Append,
        }
    }

    /// The members of the change, as it is written.
    fn form(&self) -> PlannedChangeForm {
        let mut form = PlannedChangeForm {
            target: self.target(),
            action: self.action(),
            path: None,
            artifact: None,
            issue: None,
            kind: None,
        };
        match self {
            Self::CreateFile(path) | Self::UpdateFile(path) | Self::DeleteFile(path) => {
                form.path = Some(path.clone());
            }
            Self::CreateItem(artifact) => form.artifact = Some(artifact.clone()),
            Self::UpdateIssue(issue) | Self::CloseIssue(issue) => form.issue = Some(*issue),
            Self::AppendEvent(kind) => form.kind = Some(kind.clone()),
        }
        form
    }
}

/// A change a command would make, in the order it would be applied: `path` for a file,
/// `artifact` for an item of the tracker to create, `issue` for an issue to change or close,
/// `kind` for an event to append. Exactly one of them is given, the one of its `target` and its
/// `action`.
// The schema of `PlannedChange` and the form it is written and read in: the subset of the core
// has no `oneOf`, so the forms are one object whose members are each optional, with the member
// of each pair of `target` and `action` required.
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PlannedChange", transform = member_of_each_form)]
struct PlannedChangeForm {
    /// What the change acts on.
    target: ChangeTarget,
    /// What the change does: `create`, `update` or `delete` for a file; `create`, `update` or
    /// `close` for the tracker; `append` for the ledger.
    action: ChangeAction,
    /// The path of the file, relative to the root of the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<ProjectPath>,
    /// The identifier of the artifact the item of the tracker to create will carry; it has no
    /// number yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    artifact: Option<ArtifactId>,
    /// The number of the issue to change or close, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    issue: Option<IssueNumber>,
    /// The kind of the event to append to the ledger.
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<EventKind>,
}

/// The member of each pair of `target` and `action` is required.
fn member_of_each_form(schema: &mut Schema) {
    let (target, action) = ("target", "action");
    let tracker = ChangeTarget::Tracker.id();
    rules::require_if_equals(schema, target, ChangeTarget::File.id(), &["path"]);
    rules::require_if_equals(schema, target, ChangeTarget::Ledger.id(), &["kind"]);
    let create = [(target, tracker), (action, ChangeAction::Create.id())];
    rules::require_if_all(schema, &create, &["artifact"]);
    for on_issue in [ChangeAction::Update, ChangeAction::Close] {
        rules::require_if_all(
            schema,
            &[(target, tracker), (action, on_issue.id())],
            &["issue"],
        );
    }
}

/// Why the members of a planned change are not one form.
const NOT_ONE_FORM: &str = "a planned change is exactly one of {target: file, action: create, \
     update or delete, path}, {target: tracker, action: create, artifact}, {target: tracker, \
     action: update or close, issue} and {target: ledger, action: append, kind}";

impl PlannedChangeForm {
    /// The change these members give; an error when they are not exactly one form.
    fn read<E: serde::de::Error>(self) -> Result<PlannedChange, E> {
        use ChangeAction as A;
        use ChangeTarget as T;
        let Self {
            target,
            action,
            path,
            artifact,
            issue,
            kind,
        } = self;
        match (target, action, path, artifact, issue, kind) {
            (T::File, A::Create, Some(path), None, None, None) => {
                Ok(PlannedChange::CreateFile(path))
            }
            (T::File, A::Update, Some(path), None, None, None) => {
                Ok(PlannedChange::UpdateFile(path))
            }
            (T::File, A::Delete, Some(path), None, None, None) => {
                Ok(PlannedChange::DeleteFile(path))
            }
            (T::Tracker, A::Create, None, Some(artifact), None, None) => {
                Ok(PlannedChange::CreateItem(artifact))
            }
            (T::Tracker, A::Update, None, None, Some(issue), None) => {
                Ok(PlannedChange::UpdateIssue(issue))
            }
            (T::Tracker, A::Close, None, None, Some(issue), None) => {
                Ok(PlannedChange::CloseIssue(issue))
            }
            (T::Ledger, A::Append, None, None, None, Some(kind)) => {
                Ok(PlannedChange::AppendEvent(kind))
            }
            _ => Err(E::custom(NOT_ONE_FORM)),
        }
    }
}

impl Serialize for PlannedChange {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.form().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PlannedChange {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        PlannedChangeForm::deserialize(deserializer)?.read()
    }
}

impl JsonSchema for PlannedChange {
    fn schema_name() -> Cow<'static, str> {
        PlannedChangeForm::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        PlannedChangeForm::json_schema(generator)
    }
}

#[cfg(test)]
mod tests {
    use super::{ChangeAction, ChangeTarget, PlannedChange};
    use crate::contract::{Direction, schema_for};
    use crate::event::EventKind;
    use crate::value::{ArtifactId, IssueNumber, ProjectPath};
    use serde_json::{Value, json};

    /// One change of every value, with the object it is written as, from SPEC-0004 R26.
    fn every_form() -> Vec<(PlannedChange, Value)> {
        let path = || ProjectPath::new("docs/en/index.md");
        let issue = IssueNumber::new(core::num::NonZeroU64::new(7).unwrap());
        vec![
            (
                PlannedChange::CreateFile(path()),
                json!({"target": "file", "action": "create", "path": "docs/en/index.md"}),
            ),
            (
                PlannedChange::UpdateFile(path()),
                json!({"target": "file", "action": "update", "path": "docs/en/index.md"}),
            ),
            (
                PlannedChange::DeleteFile(path()),
                json!({"target": "file", "action": "delete", "path": "docs/en/index.md"}),
            ),
            (
                PlannedChange::CreateItem(ArtifactId::new("TASK-0001")),
                json!({"target": "tracker", "action": "create", "artifact": "TASK-0001"}),
            ),
            (
                PlannedChange::UpdateIssue(issue),
                json!({"target": "tracker", "action": "update", "issue": 7}),
            ),
            (
                PlannedChange::CloseIssue(issue),
                json!({"target": "tracker", "action": "close", "issue": 7}),
            ),
            (
                PlannedChange::AppendEvent(EventKind::new("issue_claimed")),
                json!({"target": "ledger", "action": "append", "kind": "issue_claimed"}),
            ),
        ]
    }

    #[test]
    fn a_planned_change_is_written_and_read_in_its_three_forms() {
        // SPEC-0004 R26: `{target: file, action, path}`, `{target: tracker, action: create,
        // artifact}` or `{target: tracker, action, issue}`, `{target: ledger, action: append,
        // kind}`.
        for (change, written) in every_form() {
            assert_eq!(
                serde_json::to_value(&change).unwrap(),
                written,
                "{change:?}"
            );
            let read: PlannedChange = serde_json::from_value(written).unwrap();
            assert_eq!(read, change);
        }
        let targets: Vec<ChangeTarget> = every_form().iter().map(|(c, _)| c.target()).collect();
        assert_eq!(
            targets.iter().filter(|t| **t == ChangeTarget::File).count(),
            3
        );
        let actions: Vec<ChangeAction> = every_form().iter().map(|(c, _)| c.action()).collect();
        assert_eq!(actions.last(), Some(&ChangeAction::Append));
    }

    #[test]
    fn any_other_object_is_refused() {
        // SPEC-0004 R26: only the pairs of the three forms, each with its one member.
        for refused in [
            json!({"target": "file", "action": "close", "path": "a.md"}),
            json!({"target": "file", "action": "append", "path": "a.md"}),
            json!({"target": "file", "action": "create"}),
            json!({"target": "file", "action": "create", "path": "a.md", "issue": 7}),
            json!({"target": "tracker", "action": "create", "issue": 7}),
            json!({"target": "tracker", "action": "delete", "issue": 7}),
            json!({"target": "tracker", "action": "update", "artifact": "TASK-0001"}),
            json!({"target": "ledger", "action": "create", "kind": "issue_claimed"}),
            json!({"target": "ledger", "action": "append"}),
            json!({"target": "repository", "action": "create", "path": "a.md"}),
            json!({"action": "create", "path": "a.md"}),
            json!({"target": "file", "path": "a.md"}),
        ] {
            let read = serde_json::from_value::<PlannedChange>(refused.clone());
            assert!(read.is_err(), "{refused}");
        }
    }

    #[test]
    fn the_schema_requires_the_member_of_each_form() {
        let schema = schema_for::<PlannedChange>(Direction::Output).unwrap();
        let text = schema.to_string();
        assert_eq!(schema["required"], json!(["target", "action"]), "{text}");
        let rules = schema["allOf"].as_array().unwrap();
        let then: Vec<&Value> = rules.iter().map(|r| &r["then"]["required"][0]).collect();
        assert_eq!(
            then,
            ["path", "kind", "artifact", "issue", "issue"],
            "{text}"
        );
        assert_eq!(
            rules[2]["if"],
            json!({
                "properties": {"target": {"const": "tracker"}, "action": {"const": "create"}},
                "required": ["target", "action"]
            })
        );
    }
}
