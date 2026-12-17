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

use std::collections::BTreeSet;

use wayloop_schemas::event::machine::GateOverride;
use wayloop_schemas::state::{AutonomyProfile, GateKind, QuestionCategory, RiskTier};

/// A gate class: a gate kind, refined by tier for `merge` and by category for `question`
/// (ADR 0032 D1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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

impl GateClass {
    /// The gate kind of the class.
    #[must_use]
    pub const fn kind(self) -> GateKind {
        match self {
            Self::Kind(kind) => kind,
            Self::Merge(_) => GateKind::Merge,
            Self::Question(_) | Self::NoCoverageUnit => GateKind::Question,
        }
    }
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

/// The gate classes of the floor (R61): a person gate in every profile, never waived.
pub const FLOOR: &[GateClass] = &[
    GateClass::Kind(GateKind::Configuration),
    GateClass::Question(QuestionCategory::SecuritySensitiveAction),
    GateClass::Question(QuestionCategory::IrreversibleAction),
    GateClass::NoCoverageUnit,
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

/// Every gate class the table Profiles and the floor hold: the classes of each row of
/// [`PROFILES`] in its order, then those of [`FLOOR`].
pub fn classes() -> impl Iterator<Item = GateClass> {
    PROFILES
        .iter()
        .flat_map(|row| row.classes.iter().copied())
        .chain(FLOOR.iter().copied())
}

/// Whether the entry of an override names `class`: its kind, and for `merge` a tier of its
/// `tiers`, for `question` a category of its `categories`. No entry names the question of a task
/// with no coverage unit (I46), which an override naming `needs_validation` never names (R52).
fn names(entry: &GateOverride, class: GateClass) -> bool {
    match class {
        GateClass::Kind(kind) => entry.kind == kind,
        GateClass::Merge(tier) => {
            entry.kind == GateKind::Merge
                && entry
                    .tiers
                    .as_ref()
                    .is_some_and(|tiers| tiers.items().contains(&tier))
        }
        GateClass::Question(category) => {
            entry.kind == GateKind::Question
                && entry
                    .categories
                    .as_ref()
                    .is_some_and(|categories| categories.items().contains(&category))
        }
        GateClass::NoCoverageUnit => false,
    }
}

/// The effective set of person gates of a recorded policy (R60): the gate classes that
/// `profile` keeps in the table Profiles, then the overrides, an entry of `kept` adding the
/// classes it names and an entry of `waived` removing them, then the floor of R61 added last, so
/// that no override removes a class of the floor. A policy whose two lists name one class is
/// refused by R52 (`policy_override_conflict`) before it is recorded, so the order of the two
/// lists never decides a class. The merge gate of an issue is also kept for the facts of R66 and
/// R78, which are facts of the issue, not classes: the selectors of I16, I17 and G7 read them
/// beside this set.
#[must_use]
pub fn effective_set(
    profile: AutonomyProfile,
    waived: &[GateOverride],
    kept: &[GateOverride],
) -> BTreeSet<GateClass> {
    classes()
        .filter(|class| {
            let kept_by_profile = decision(*class, profile) == Some(Decision::PersonGate);
            let kept_by_override = kept.iter().any(|entry| names(entry, *class));
            let waived_by_override = waived.iter().any(|entry| names(entry, *class));
            FLOOR.contains(class) || ((kept_by_profile || kept_by_override) && !waived_by_override)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use wayloop_schemas::event::machine::GateOverride;
    use wayloop_schemas::event::values::SortedSet;
    use wayloop_schemas::state::{AutonomyProfile, GateKind, QuestionCategory, RiskTier};

    use super::{Decision, FLOOR, GateClass, PROFILES, classes, effective_set};

    fn merge(tiers: &[RiskTier]) -> GateOverride {
        GateOverride {
            kind: GateKind::Merge,
            tiers: Some(SortedSet::new(tiers.to_vec()).unwrap()),
            categories: None,
        }
    }

    fn question(categories: &[QuestionCategory]) -> GateOverride {
        GateOverride {
            kind: GateKind::Question,
            tiers: None,
            categories: Some(SortedSet::new(categories.to_vec()).unwrap()),
        }
    }

    fn kind(kind: GateKind) -> GateOverride {
        GateOverride {
            kind,
            tiers: None,
            categories: None,
        }
    }

    /// The column of `profile` in the table Profiles, written out by hand from the table of the
    /// specification, an oracle apart from [`PROFILES`]: the classes it keeps, the floor
    /// included.
    fn column(profile: AutonomyProfile) -> BTreeSet<GateClass> {
        let questions = [
            QuestionCategory::RepeatedFailure,
            QuestionCategory::NeedsValidation,
            QuestionCategory::Decision,
            QuestionCategory::MethodologyChoice,
            QuestionCategory::BrokenPlan,
            QuestionCategory::OutsideWorktree,
            QuestionCategory::InvalidTrackerBlock,
            QuestionCategory::LaneOverlap,
        ]
        .map(GateClass::Question);
        let artifacts = [
            GateKind::Brief,
            GateKind::CouncilReport,
            GateKind::Roadmap,
            GateKind::RoadmapChange,
            GateKind::Specification,
        ]
        .map(GateClass::Kind);
        let mut kept: BTreeSet<GateClass> = FLOOR.iter().copied().collect();
        match profile {
            AutonomyProfile::Supervised => {
                kept.extend(artifacts);
                kept.extend(questions);
                kept.extend(
                    [RiskTier::Small, RiskTier::Substantial, RiskTier::Contract]
                        .map(GateClass::Merge),
                );
            }
            AutonomyProfile::Critical => {
                kept.extend(questions);
                kept.insert(GateClass::Merge(RiskTier::Contract));
            }
            AutonomyProfile::Delegated => {}
        }
        kept
    }

    #[test]
    fn each_profile_without_override_keeps_its_column_of_the_table() {
        // AC87, first clause; a class of the table that the function leaves out, or adds, fails
        // with its name.
        for profile in AutonomyProfile::ALL {
            let set = effective_set(profile, &[], &[]);
            for class in classes() {
                assert_eq!(
                    set.contains(&class),
                    column(profile).contains(&class),
                    "{class:?} under {profile}"
                );
            }
            assert_eq!(set, column(profile), "{profile}");
        }
    }

    #[test]
    fn supervised_waiving_the_merge_of_small_is_the_set_of_adr_0029() {
        // AC87, second clause.
        let set = effective_set(
            AutonomyProfile::Supervised,
            &[merge(&[RiskTier::Small])],
            &[],
        );
        let mut expected = column(AutonomyProfile::Supervised);
        expected.remove(&GateClass::Merge(RiskTier::Small));
        assert_eq!(set, expected);
    }

    #[test]
    fn delegated_keeping_repeated_failure_waives_every_other_class_outside_the_floor() {
        // AC87, third clause.
        let set = effective_set(
            AutonomyProfile::Delegated,
            &[],
            &[question(&[QuestionCategory::RepeatedFailure])],
        );
        let mut expected: BTreeSet<GateClass> = FLOOR.iter().copied().collect();
        expected.insert(GateClass::Question(QuestionCategory::RepeatedFailure));
        assert_eq!(set, expected);
    }

    #[test]
    fn no_override_removes_a_class_of_the_floor() {
        // AC87, property: over every profile and every pair of lists drawn from the overrides
        // below, the floor among them, the set never lacks a class of the floor.
        let entries = [
            kind(GateKind::Configuration),
            kind(GateKind::Specification),
            merge(&[RiskTier::Contract, RiskTier::Small]),
            question(&[
                QuestionCategory::NeedsValidation,
                QuestionCategory::SecuritySensitiveAction,
            ]),
            question(&[QuestionCategory::IrreversibleAction]),
        ];
        let subsets = 1_u32 << entries.len();
        for profile in AutonomyProfile::ALL {
            for waived_bits in 0..subsets {
                for kept_bits in 0..subsets {
                    let pick = |bits: u32| -> Vec<GateOverride> {
                        entries
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| bits & (1 << i) != 0)
                            .map(|(_, e)| e.clone())
                            .collect()
                    };
                    let set = effective_set(profile, &pick(waived_bits), &pick(kept_bits));
                    for class in FLOOR {
                        assert!(set.contains(class), "{class:?} under {profile}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_class_of_the_table_has_a_decision_in_every_profile() {
        for row in PROFILES {
            for class in row.classes {
                for profile in AutonomyProfile::ALL {
                    assert!(
                        matches!(
                            super::decision(*class, profile),
                            Some(
                                Decision::PersonGate | Decision::Waived | Decision::WaivedCritical
                            )
                        ),
                        "{class:?}"
                    );
                }
            }
        }
    }
}
