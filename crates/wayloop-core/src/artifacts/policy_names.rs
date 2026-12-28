//! The stages of the names of the policy across the set (SPEC-0001 R21; Project policy): the
//! `area` of each epic and task is an area of the policy, the `branch_type` of each task,
//! `feat` when it gives none, is a type of the policy (SPEC-0002, Names of a checkout; #529,
//! decided by the maintainer on 2026-12-26), and the `commit_scope` of each living
//! specification is a scope of the policy (#540, decided by the maintainer on 2026-12-28): the
//! policy of the project, of the input, or the default policy. The schema checks the form of
//! the name; these stages check that the policy holds it. They read only a document that passed
//! its schema, as the parts stage does, so a value is a name of the policy, at most 32
//! characters, and the cost of a lookup does not grow with the documents.
//!
//! Only the schemas of epics and tasks have an `area`, only the schema of a task has a
//! `branch_type`, and only the schema of a living specification has a `commit_scope`; every
//! schema of an artifact is closed, so each stage reads its member in
//! every document that passed its schema without a list of kinds of its own.
//!
//! A name outside the policy is refused with the code of its member, `area_outside_policy`
//! (#160, decided by the maintainer on 2026-11-28), `branch_type_outside_policy` (#529,
//! decided by the maintainer on 2026-12-25) or `commit_scope_outside_policy` (#540, decided by
//! the maintainer on 2026-12-28): one code, one meaning. The reason is `enum` at the
//! member, with the names of the policy in `expected` and no `fix`. The list is bounded by the
//! schema of the policy, so no error copies a list that grows with the input. Every status is
//! checked, as for titles (R21). Against a policy whose list is empty, every name is refused,
//! with an empty `expected` and a message that names where the list is given, by the
//! [`PolicySource`] of the policy: the key of the configuration for a project that declares no
//! area (#540, decided by the maintainer on 2026-12-27), the member of the input for a policy
//! of the input (review of #551, B1).

use super::codes;
use super::identifiers::Indexed;
use super::members::{self, AREA, BRANCH_TYPE, COMMIT_SCOPE};
use crate::naming::Names;
use crate::policy::DEFAULT_BRANCH_TYPE;
use crate::state::config::{AREAS, POLICY, SCOPES, TYPES};
use crate::{Code, Error, Pointer, Reason};
use wayloop_schemas::artifact::ArtifactKind;

/// Where the one policy that the checks read comes from (SPEC-0001, Project policy, Source of
/// the policy; #540): what the message of an empty list names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PolicySource {
    /// The member `policy` of the input.
    Input,
    /// The section `policy` of the effective configuration of the project.
    Project,
    /// The default policy, whose lists are never empty.
    Default,
}

/// A member of an artifact whose value is a name of one list of the policy.
pub(super) struct PolicyMember {
    /// The member, at the root of the document.
    member: &'static str,
    /// The code of a value outside the list.
    code: Code,
    /// What the member names, in the message: `area`, `branch type`.
    what: &'static str,
    /// One name of the list, with its article, in the message: `an area`, `a type`.
    one: &'static str,
    /// The member of the policy that gives the list, in the section `policy` of the
    /// configuration or in the member `policy` of the input, named in the message of a policy
    /// whose list is empty.
    list: &'static str,
    /// The kind of artifact that takes a default when it gives no member, and that default:
    /// `feat` for the `branch_type` of a task (#529, decided by the maintainer on 2026-12-26);
    /// none for the `area`.
    default: Option<(ArtifactKind, &'static str)>,
}

/// The `area` of epics and tasks, against the areas of the policy.
pub(super) const AREA_RULE: PolicyMember = PolicyMember {
    member: AREA,
    code: codes::AREA_OUTSIDE_POLICY,
    what: "area",
    one: "an area",
    list: AREAS,
    default: None,
};

/// The `branch_type` of tasks, against the types of the policy.
pub(super) const BRANCH_TYPE_RULE: PolicyMember = PolicyMember {
    member: BRANCH_TYPE,
    code: codes::BRANCH_TYPE_OUTSIDE_POLICY,
    what: "branch type",
    one: "a type",
    list: TYPES,
    default: Some((ArtifactKind::Task, DEFAULT_BRANCH_TYPE)),
};

/// The `commit_scope` of living specifications, against the scopes of the policy (#540,
/// decided by the maintainer on 2026-12-28).
pub(super) const COMMIT_SCOPE_RULE: PolicyMember = PolicyMember {
    member: COMMIT_SCOPE,
    code: codes::COMMIT_SCOPE_OUTSIDE_POLICY,
    what: "commit scope",
    one: "a scope",
    list: SCOPES,
    default: None,
};

/// Whether an artifact of `index` passed its schema with a `commit_scope`, which the check
/// `commit_scopes` reads against the policy (R21; #540): a living specification, the one type
/// whose schema has the member.
pub(super) fn reads_policy(index: &[Indexed<'_>]) -> bool {
    index.iter().any(|artifact| {
        artifact
            .read
            .as_ref()
            .is_some_and(|read| members::text(read, COMMIT_SCOPE).is_some())
    })
}

/// Every error of `rule` in the artifacts of `index` against `names`, the list of the policy
/// it reads, indexed once by the caller, in the order of the index; `expected` holds the names
/// in the order of the policy. A document without the member is checked with the default of its
/// kind, and gives none when its kind has no default. `source` is where the policy comes from,
/// which the message of an empty list names.
pub(super) fn errors(
    index: &[Indexed<'_>],
    rule: &PolicyMember,
    names: &Names<'_>,
    source: PolicySource,
) -> Vec<Error> {
    let at = Pointer::root().join(rule.member);
    index
        .iter()
        .filter_map(|artifact| {
            let read = artifact.read.as_ref()?;
            let (value, defaulted) = match members::text(read, rule.member) {
                Some(value) => (value, false),
                None => (
                    rule.default
                        .filter(|(kind, _)| *kind == artifact.kind)
                        .map(|(_, value)| value)?,
                    true,
                ),
            };
            if names.contains(value) {
                return None;
            }
            let empty = names.is_empty();
            let message = if empty && source == PolicySource::Project {
                format!(
                    "The {} of {} is not {} of the policy: the project declares none, and the \
                     key `{POLICY}.{}` of its configuration gives them.",
                    rule.what, artifact.id, rule.one, rule.list
                )
            } else if empty && source == PolicySource::Input {
                format!(
                    "The {} of {} is not {} of the policy: the policy of the input declares \
                     none, in its member `/{POLICY}/{}`.",
                    rule.what, artifact.id, rule.one, rule.list
                )
            } else if defaulted {
                format!(
                    "The {} of {}, {value} since it names none, is not {} of the policy.",
                    rule.what, artifact.id, rule.one
                )
            } else {
                format!(
                    "The {} of {} is not {} of the policy.",
                    rule.what, artifact.id, rule.one
                )
            };
            let error = Error::new(rule.code.clone(), message, at.clone(), Reason::Enum)
                .with_expected(names.expected());
            Some(artifact.of(error))
        })
        .collect()
}

#[cfg(test)]
mod tests;
