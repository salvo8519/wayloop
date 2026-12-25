//! The stages of the names of the policy across the set (SPEC-0001 R21; Project policy): the
//! `area` of each epic and task is an area of the policy, and the `branch_type` of each task
//! that gives one is a type of the policy (SPEC-0002, Names of a checkout), of the default
//! policy when the input gives none. The schema checks the form of the name; these stages check
//! that the policy holds it. They read only a document that passed its schema, as the parts
//! stage does, so a value is a name of the policy, at most 32 characters, and the cost of a
//! lookup does not grow with the documents.
//!
//! Only the schemas of epics and tasks have an `area`, and only the schema of a task has a
//! `branch_type`; every schema of an artifact is closed, so each stage reads its member in
//! every document that passed its schema without a list of kinds of its own.
//!
//! A name outside the policy is refused with the code of its member, `area_outside_policy`
//! (#160, decided by the maintainer on 2026-11-28) or `branch_type_outside_policy` (#529,
//! decided by the maintainer on 2026-12-25): one code, one meaning. The reason is `enum` at the
//! member, with the names of the policy in `expected` and no `fix`. The list is bounded by the
//! schema of the policy, so no error copies a list that grows with the input. Every status is
//! checked, as for titles (R21).

use wayloop_schemas::value::PolicyName;

use super::codes;
use super::identifiers::Indexed;
use super::members::{self, AREA as AREA_MEMBER, BRANCH_TYPE as BRANCH_TYPE_MEMBER};
use crate::naming::Names;
use crate::{Code, Error, Pointer, Reason};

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
}

/// The `area` of epics and tasks, against the areas of the policy.
pub(super) const AREA: PolicyMember = PolicyMember {
    member: AREA_MEMBER,
    code: codes::AREA_OUTSIDE_POLICY,
    what: "area",
    one: "an area",
};

/// The `branch_type` of tasks, against the types of the policy.
pub(super) const BRANCH_TYPE: PolicyMember = PolicyMember {
    member: BRANCH_TYPE_MEMBER,
    code: codes::BRANCH_TYPE_OUTSIDE_POLICY,
    what: "branch type",
    one: "a type",
};

/// Every error of `rule` in the artifacts of `index` against `names`, the list of the policy
/// it reads, indexed once, in the order of the index. A document without the member gives none.
pub(super) fn errors(
    index: &[Indexed<'_>],
    rule: &PolicyMember,
    names: &[PolicyName],
) -> Vec<Error> {
    let names = Names::new(names);
    let at = Pointer::root().join(rule.member);
    index
        .iter()
        .filter_map(|artifact| {
            let value = members::text(artifact.read.as_ref()?, rule.member)?;
            if names.contains(value) {
                return None;
            }
            let message = format!(
                "The {} of {} is not {} of the policy.",
                rule.what, artifact.id, rule.one
            );
            let error = Error::new(rule.code.clone(), message, at.clone(), Reason::Enum)
                .with_expected(names.expected());
            Some(artifact.of(error))
        })
        .collect()
}

#[cfg(test)]
mod tests;
