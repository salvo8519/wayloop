//! The named formats of the contracts (ADR 0030 G2).
//!
//! One enum lists every named format a contract may use. The generator writes a format only
//! through it, and the format checker of `wayloop-core` matches on it exhaustively: a format
//! added here does not compile until the core can check it, and a format the core lacks cannot
//! be written in a schema. The accepted forms are documented with the interpreter
//! (`wayloop_core::schema`).

use crate::hash::Sha256;

crate::closed_enum! {
    /// A named format of the subset of JSON Schema that the core interprets; its identifier is
    /// the value of the `format` keyword.
    pub enum Format {
        /// An RFC 3339 `full-date`.
        Date = "date",
        /// An RFC 3339 date-time in UTC, written with `Z`.
        UtcDateTime = "utc-date-time",
        /// A time of the ledger: an RFC 3339 date-time in UTC in whole seconds,
        /// `YYYY-MM-DDTHH:MM:SSZ`, without a fraction.
        Timestamp = "timestamp",
        /// A SHA-256 digest: 64 lower-case hexadecimal digits.
        Sha256 = "sha256",
        /// The identifier of a session, `session-<ledger>-<YYYY-MM-DD>-<NN>`: eight lower-case
        /// hexadecimal digits, a date and a number from 1 of at least two digits.
        SessionId = "session-id",
        /// A BCP 47 language tag of language, script, region and variants.
        LanguageTag = "language-tag",
        /// `@` and a user name of the tracker.
        TrackerHandle = "tracker-handle",
        /// A path relative to the root of the project, in one spelling: segments joined by `/`,
        /// none empty, `.` or `..`; no `\` and no drive letter, so that it never leaves the
        /// project.
        ProjectPath = "project-path",
        /// A path relative to the git common directory, in the spelling of a project path:
        /// segments joined by `/`, none empty, `.` or `..`; no `\` and no drive letter, so that
        /// it never leaves that directory.
        CommonDirPath = "common-dir-path",
        /// Lower-case words of ASCII letters and digits joined by single hyphens: the
        /// capability of a living specification, the slug of its folder.
        Capability = "capability",
        /// A name of the project policy, a type of commits, a scope or an area: one lower-case
        /// word of ASCII letters, digits and hyphens that starts with a letter.
        PolicyName = "policy-name",
        /// `BRIEF-` and a sequence.
        BriefId = "brief-id",
        /// `COUNCIL-` and a sequence.
        CouncilId = "council-id",
        /// `BRIEF-` or `COUNCIL-` and a sequence: what a gate issue submits for approval.
        BriefOrCouncilId = "brief-or-council-id",
        /// `GATE-` and a sequence.
        GateId = "gate-id",
        /// `EPIC-` and a sequence.
        EpicId = "epic-id",
        /// `STORY-` and a sequence.
        StoryId = "story-id",
        /// `SPEC-` and a sequence.
        SpecId = "spec-id",
        /// `CHANGE-` and a sequence.
        ChangeId = "change-id",
        /// `TASK-` and a sequence.
        TaskId = "task-id",
        /// `M` and a number from 0.
        MilestoneId = "milestone-id",
        /// `HANDOVER-<issue>-<k>`, both numbers from 1.
        HandoverId = "handover-id",
        /// `R` and a number from 1.
        RequirementId = "requirement-id",
        /// `AC` and a number from 1.
        CriterionId = "criterion-id",
        /// `D` and a number from 1.
        DecisionId = "decision-id",
        /// `Q` and a number from 1.
        QuestionId = "question-id",
        /// An RFC 6901 JSON pointer: empty, or `/`-prefixed reference tokens in which `~` is
        /// followed by `0` or `1`.
        JsonPointer = "json-pointer",
    }
}

/// The most characters of a name of the project policy, a value of the format `policy-name`
/// (#267, decided by the maintainer on 2026-11-25): the schema of the name states it as
/// `maxLength`, so that an error that lists names of the policy in `expected` stays bounded.
pub const POLICY_NAME_MAX_CHARS: usize = 32;

impl Format {
    /// The most characters of a value of the format, which every schema that uses the format
    /// states as `maxLength` beside it; `None` for a format that bounds no length of its own.
    #[must_use]
    pub const fn max_chars(self) -> Option<usize> {
        match self {
            Self::PolicyName => Some(POLICY_NAME_MAX_CHARS),
            Self::Sha256 => Some(Sha256::TEXT_LEN),
            _ => None,
        }
    }

    /// The fewest characters of a value of the format, which every schema that uses the format
    /// states as `minLength` beside it; `None` for a format that bounds no length of its own. A
    /// client that ignores named formats still checks the length of a digest (#355, decided by
    /// the maintainer on 2026-11-28).
    #[must_use]
    pub const fn min_chars(self) -> Option<usize> {
        if matches!(self, Self::Sha256) {
            Some(Sha256::TEXT_LEN)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Format, POLICY_NAME_MAX_CHARS};
    use crate::hash::Sha256;

    // Exhaustive: a new format does not compile until it gets a position here, and then the
    // test fails until ALL lists it in that position.
    const fn position(format: Format) -> usize {
        match format {
            Format::Date => 0,
            Format::UtcDateTime => 1,
            Format::Timestamp => 2,
            Format::Sha256 => 3,
            Format::SessionId => 4,
            Format::LanguageTag => 5,
            Format::TrackerHandle => 6,
            Format::ProjectPath => 7,
            Format::CommonDirPath => 8,
            Format::Capability => 9,
            Format::PolicyName => 10,
            Format::BriefId => 11,
            Format::CouncilId => 12,
            Format::BriefOrCouncilId => 13,
            Format::GateId => 14,
            Format::EpicId => 15,
            Format::StoryId => 16,
            Format::SpecId => 17,
            Format::ChangeId => 18,
            Format::TaskId => 19,
            Format::MilestoneId => 20,
            Format::HandoverId => 21,
            Format::RequirementId => 22,
            Format::CriterionId => 23,
            Format::DecisionId => 24,
            Format::QuestionId => 25,
            Format::JsonPointer => 26,
        }
    }

    #[test]
    fn all_lists_every_format_once_in_order() {
        for (i, format) in Format::ALL.into_iter().enumerate() {
            assert_eq!(position(format), i);
        }
    }

    #[test]
    fn names_and_formats_correspond_one_to_one() {
        for format in Format::ALL {
            assert_eq!(Format::from_id(format.id()), Some(format));
        }
        let names: Vec<&str> = Format::ALL.iter().map(|f| f.id()).collect();
        assert_eq!(
            names,
            [
                "date",
                "utc-date-time",
                "timestamp",
                "sha256",
                "session-id",
                "language-tag",
                "tracker-handle",
                "project-path",
                "common-dir-path",
                "capability",
                "policy-name",
                "brief-id",
                "council-id",
                "brief-or-council-id",
                "gate-id",
                "epic-id",
                "story-id",
                "spec-id",
                "change-id",
                "task-id",
                "milestone-id",
                "handover-id",
                "requirement-id",
                "criterion-id",
                "decision-id",
                "question-id",
                "json-pointer",
            ]
        );
        for unknown in ["email", "uint32", "", "Date"] {
            assert_eq!(Format::from_id(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn only_the_policy_name_and_the_digest_bound_their_length() {
        for format in Format::ALL {
            let (min, max) = match format {
                Format::PolicyName => (None, Some(POLICY_NAME_MAX_CHARS)),
                Format::Sha256 => (Some(Sha256::TEXT_LEN), Some(Sha256::TEXT_LEN)),
                _ => (None, None),
            };
            assert_eq!(
                (format.min_chars(), format.max_chars()),
                (min, max),
                "{format}"
            );
        }
        assert_eq!(POLICY_NAME_MAX_CHARS, 32);
        assert_eq!(Sha256::TEXT_LEN, 64);
    }
}
