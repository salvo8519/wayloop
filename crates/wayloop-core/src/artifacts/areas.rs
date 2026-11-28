//! The areas stage across the set (SPEC-0001 R21; Project policy).
//!
//! The `area` of each epic and task is an area of the project policy, or of the default policy
//! when the input gives none. The schema checks the form of the name; this stage checks that
//! the policy holds it. It reads only a document that passed its schema, as the parts stage
//! does, so an area is a name of the policy, at most 32 characters, and the cost of a lookup
//! does not grow with the documents.
//!
//! An area outside the policy is refused with its own code, `area_outside_policy`, and the
//! reason `enum` at `/area`, with the areas of the policy in `expected` (#160, decided by the
//! maintainer on 2026-11-28: one code, one meaning). The list is bounded by the schema of the policy, so no error copies a list that
//! grows with the input. Every status is checked, as for titles (R21).

use wayloop_schemas::artifact::ArtifactKind;
use wayloop_schemas::value::PolicyName;

use super::codes;
use super::identifiers::Indexed;
use super::members::{self, AREA};
use crate::naming::Names;
use crate::{Error, Pointer, Reason};

/// The kinds that carry an area.
const AREA_KINDS: [ArtifactKind; 2] = [ArtifactKind::Epic, ArtifactKind::Task];

/// Every error of the areas of the epics and tasks of `index` against `areas`, the areas of
/// the policy, indexed once, in the order of the index.
pub(super) fn errors(index: &[Indexed<'_>], areas: &[PolicyName]) -> Vec<Error> {
    let names = Names::new(areas);
    let at = Pointer::root().join(AREA);
    index
        .iter()
        .filter(|artifact| AREA_KINDS.contains(&artifact.kind))
        .filter_map(|artifact| {
            let area = members::text(artifact.read.as_ref()?, AREA)?;
            if names.contains(area) {
                return None;
            }
            let message = format!("The area of {} is not an area of the policy.", artifact.id);
            let error = Error::new(
                codes::AREA_OUTSIDE_POLICY,
                message,
                at.clone(),
                Reason::Enum,
            )
            .with_expected(names.expected());
            Some(artifact.of(error))
        })
        .collect()
}

#[cfg(test)]
mod tests;
