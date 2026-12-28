//! The conflicts that the changed paths of a head of an issue raise (SPEC-0002 R79, R85; row
//! I53; task T7a): the status changes of artifacts that no approval of the ledger allows, and
//! the changed paths that overlap another lane that an issue occupies. `decide` reads them once
//! for the view of the observation, for its events and for the observations it does not decide
//! yet; every scan is bounded by the status changes of the observation, and by its paths times
//! the path patterns of the lanes.

use wayloop_schemas::artifact::ArtifactKind;
use wayloop_schemas::event::ActorKind;
use wayloop_schemas::event::machine::{BranchChangesObserved, Lane, StatusChange};
use wayloop_schemas::state::{GateKind, GateState};
use wayloop_schemas::validate::Status;
use wayloop_schemas::value::{IssueNumber, ProjectPath, ToolName};

use super::model::{Issue, State};
use super::view::{lane_occupied, lanes};
use crate::artifacts::transitions::TRANSITIONS;

/// How R79 reads one status change of an artifact between the default branch and a head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusReading {
    /// Not compared, or allowed: an engine transition of SPEC-0001, a change that no row of
    /// SPEC-0001 holds (its validation refuses it), or a status that the ledger already records
    /// for the artifact, which only an approval or a waiver of the ledger gave it.
    Allowed,
    /// A person transition of SPEC-0001 that no approval and no waiver of the ledger allows.
    Unapproved,
    /// Not decided before T7b ((x) of T7a; #515, decided by the maintainer on 2026-12-28): the
    /// plan does not hold the artifact, which counts as unapproved once T7b builds it; or a
    /// specification changes to `approved` while a gate of kind `specification` is pending,
    /// whose subject the state keeps from T7b on.
    Undecided,
}

/// Whether a person takes the change of an artifact of `kind` from `from` to `to` (SPEC-0001,
/// Statuses and transitions): a row of the table that names a person.
fn person_transition(kind: ArtifactKind, from: Status, to: Status) -> bool {
    TRANSITIONS.iter().any(|t| {
        t.kind == kind && t.from == from && t.to == to && t.by.contains(&ActorKind::Person)
    })
}

/// The reading of `change` under R79. The recorded status of an artifact is the one the state
/// holds for it: the status observed on the default branch, replaced by every
/// `artifact_status_changed` of the ledger, each of which follows an approval or a waiver.
/// Known limit ((x) of T7a; #515, decided by the maintainer on 2026-12-28): R79 reads the
/// approvals and the waivers of the ledger, and this reads the current status; the two agree
/// until T7b, where I32 records `approval_recorded` with a status change whose
/// `artifact_status_changed` follows only at the merge, and where the reading is built on the
/// approvals with the subject of the gate. The
/// exception of a specification approved under a waived class needs `counter_review_recorded`,
/// which 0.1.0 does not register, so it never holds (Q10 of #515, decided by the orchestrator on
/// 2026-12-24).
#[must_use]
pub fn read_status_change(state: &State, change: &StatusChange) -> StatusReading {
    let Some(item) = state.plan.items.get(change.artifact.as_str()) else {
        return StatusReading::Undecided;
    };
    if item.status == change.to || !person_transition(item.kind, change.from, change.to) {
        return StatusReading::Allowed;
    }
    let approves_a_specification =
        item.kind == ArtifactKind::Specification && change.to == Status::Approved;
    let a_specification_gate_pending = state.gates.values().any(|gate| {
        gate.kind == GateKind::Specification && gate.standing.gate_state() == GateState::Pending
    });
    if approves_a_specification && a_specification_gate_pending {
        StatusReading::Undecided
    } else {
        StatusReading::Unapproved
    }
}

/// The status changes of `observed` that R79 holds the issue for, in their order, by artifact.
pub fn unapproved<'o>(
    state: &'o State,
    observed: &'o BranchChangesObserved,
) -> impl Iterator<Item = &'o StatusChange> {
    observed
        .status_changes
        .items()
        .iter()
        .filter(|change| read_status_change(state, change) == StatusReading::Unapproved)
}

/// Whether R79 does not decide a status change of `observed` yet ([`StatusReading::Undecided`]).
#[must_use]
pub fn status_undecided(state: &State, observed: &BranchChangesObserved) -> bool {
    observed
        .status_changes
        .items()
        .iter()
        .any(|change| read_status_change(state, change) == StatusReading::Undecided)
}

/// Whether the changed path `path` overlaps a path of `lane` (section Ready work and lanes): one
/// is a prefix of the other, compared by code point.
fn overlaps(lane: &Lane, path: &ProjectPath) -> bool {
    lane.paths.iter().any(|pattern| {
        path.as_str().starts_with(pattern.as_str()) || pattern.as_str().starts_with(path.as_str())
    })
}

/// The overlaps of the changed paths `paths` of the issue `number` under R85: for each other
/// lane that an issue occupies, in the order of the lanes, the paths that overlap it at a pair
/// of lane and path not accepted for the issue, in their order; a lane with none is left out,
/// and so is a lane whose same paths a pending question `lane_overlap` of the issue already
/// asks about ((bb) of T7a; #515, decided by the maintainer on 2026-12-28). The lanes are built
/// once; the gates read are those of the holds of the issue.
#[must_use]
pub fn lane_overlaps(
    state: &State,
    number: IssueNumber,
    issue: &Issue,
    paths: &[ProjectPath],
) -> Vec<(ToolName, Vec<ProjectPath>)> {
    lanes(state)
        .iter()
        .filter(|lane| !lane.issues.contains(&number) && lane_occupied(state, lane, None))
        .filter_map(|lane| {
            let found: Vec<ProjectPath> = paths
                .iter()
                .filter(|path| overlaps(lane, path))
                .filter(|path| {
                    !issue
                        .accepted_overlaps
                        .contains(&(lane.name.clone(), (*path).clone()))
                })
                .cloned()
                .collect();
            let asked = issue
                .holds
                .keys()
                .filter_map(|(_, gate)| gate.as_ref())
                .filter_map(|gate| state.gates.get(gate))
                .filter(|gate| gate.standing.gate_state() == GateState::Pending)
                .filter_map(|gate| gate.overlap.as_ref())
                .any(|overlap| overlap.lane == lane.name && overlap.paths == found);
            (!found.is_empty() && !asked).then(|| (lane.name.clone(), found))
        })
        .collect()
}
