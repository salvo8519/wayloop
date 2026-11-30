//! The table Profiles of SPEC-0002, section Autonomy profiles (#372, ADR 0032 D1, decided by the
//! maintainer on 2026-11-28), held once as data: for each gate class, whether each profile keeps
//! it as a person gate or waives it, and whether the waiver is marked `critical` (R63). The
//! function of the effective set of person gates (R60), with the floor (R61), reads this table;
//! it comes with task T15.
//!
//! The row of the category `rollback_blocked` of SPEC-0023 is not held yet: the category is not a
//! value of `question_category` until SPEC-0023 adds it, and whichever of the two changes lands
//! second aligns the row (#372, decided by the maintainer on 2026-11-29, review of #375, item
//! 12). It is named in [`NOT_HELD`].

use wayloop_schemas::state::{AutonomyProfile, GateKind, QuestionCategory, RiskTier};

/// A gate class: a gate kind, refined by tier for `merge` and by category for `question`
/// (ADR 0032 D1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateClass {
    /// A gate kind other than `merge` and `question`.
    Kind(GateKind),
    /// The merge of a tier.
    Merge(RiskTier),
    /// A question of a category; `needs_validation` here is the one a tally raises (I38).
    Question(QuestionCategory),
    /// The question `needs_validation` of a task with no coverage unit (I46), in the floor.
    NoCoverageUnit,
}

/// What a profile does with a gate class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// A person gate.
    PersonGate,
    /// Waived.
    Waived,
    /// Waived, with the mark `critical` (R63).
    WaivedCritical,
}

/// A row of the table Profiles: its classes and the decision of each profile, in the order of
/// [`AutonomyProfile::ALL`], from the narrowest to the widest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileRow {
    /// The gate classes of the row.
    pub classes: &'static [GateClass],
    /// The decision of `supervised`, `critical` and `delegated`.
    pub decisions: [Decision; 3],
}

const PERSON: Decision = Decision::PersonGate;
const WAIVED: Decision = Decision::Waived;
const CRITICAL: Decision = Decision::WaivedCritical;

/// The rows of the table Profiles above the floor, in its order.
pub const PROFILES: &[ProfileRow] = &[
    ProfileRow {
        classes: &[
            GateClass::Kind(GateKind::Brief),
            GateClass::Kind(GateKind::CouncilReport),
            GateClass::Kind(GateKind::Roadmap),
            GateClass::Kind(GateKind::RoadmapChange),
            GateClass::Kind(GateKind::Specification),
        ],
        decisions: [PERSON, WAIVED, WAIVED],
    },
    ProfileRow {
        classes: &[GateClass::Merge(RiskTier::Small)],
        decisions: [PERSON, WAIVED, WAIVED],
    },
    ProfileRow {
        classes: &[GateClass::Merge(RiskTier::Substantial)],
        decisions: [PERSON, WAIVED, WAIVED],
    },
    ProfileRow {
        classes: &[GateClass::Merge(RiskTier::Contract)],
        decisions: [PERSON, PERSON, CRITICAL],
    },
    ProfileRow {
        classes: &[
            GateClass::Question(QuestionCategory::RepeatedFailure),
            GateClass::Question(QuestionCategory::NeedsValidation),
            GateClass::Question(QuestionCategory::Decision),
            GateClass::Question(QuestionCategory::MethodologyChoice),
            GateClass::Question(QuestionCategory::BrokenPlan),
            GateClass::Question(QuestionCategory::OutsideWorktree),
            GateClass::Question(QuestionCategory::InvalidTrackerBlock),
            GateClass::Question(QuestionCategory::LaneOverlap),
        ],
        decisions: [PERSON, PERSON, CRITICAL],
    },
];

/// The rows of the table Profiles that are not held, with the reason.
pub const NOT_HELD: &[(&str, &str)] = &[(
    "question:rollback_blocked",
    "the category comes with SPEC-0023",
)];

/// A condition of the floor on the merge gate (R61, R66, R78): while it holds, the merge is a
/// person gate in every profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeFloor {
    /// A changed path is security-sensitive, `wayloop.toml` always among them (R66).
    SecuritySensitivePath,
    /// The pull request uses a rule waiver that no recorded approver gave (R66).
    UnapprovedRuleWaiver,
    /// The recorded policy lists no required check (R78).
    NoRequiredCheck,
}

/// The gate classes of the floor (R61): a person gate in every profile, never waived.
pub const FLOOR: &[GateClass] = &[
    GateClass::Kind(GateKind::Configuration),
    GateClass::Question(QuestionCategory::SecuritySensitiveAction),
    GateClass::Question(QuestionCategory::IrreversibleAction),
    GateClass::NoCoverageUnit,
];

/// The conditions of the floor on the merge gate (R61).
pub const MERGE_FLOOR: [MergeFloor; 3] = [
    MergeFloor::SecuritySensitivePath,
    MergeFloor::UnapprovedRuleWaiver,
    MergeFloor::NoRequiredCheck,
];

/// What `profile` does with `class`, from the table: a person gate for a class of the floor; none
/// for a class the table does not hold.
#[must_use]
pub fn decision(class: GateClass, profile: AutonomyProfile) -> Option<Decision> {
    if FLOOR.contains(&class) {
        return Some(Decision::PersonGate);
    }
    let column = AutonomyProfile::ALL.iter().position(|p| *p == profile)?;
    PROFILES
        .iter()
        .find(|row| row.classes.contains(&class))
        .and_then(|row| row.decisions.get(column).copied())
}
