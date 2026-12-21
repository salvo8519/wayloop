//! The named formats of the contracts (ADR 0030 G2).
//!
//! One enum lists every named format a contract may use. The generator writes a format only
//! through it, and the format checker of `wayloop-core` matches on it exhaustively: a format
//! added here does not compile until the core can check it, and a format the core lacks cannot
//! be written in a schema. The accepted forms are documented with the interpreter
//! (`wayloop_core::schema`).

use crate::artifact::ArtifactKind;
use crate::hash::{CommitSha, Sha256};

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
        /// `@` and a user name of the tracker in lower case: 1 to 39 lower-case letters, digits or
        /// single hyphens, none at either end.
        TrackerHandle = "tracker-handle",
        /// A path relative to the root of the project, in one spelling: segments joined by `/`,
        /// none empty, `.` or `..`; no `\` and no drive letter, so that it never leaves the
        /// project.
        ProjectPath = "project-path",
        /// A path relative to the git common directory, in the spelling of a project path:
        /// segments joined by `/`, none empty, `.` or `..`; no `\` and no drive letter, so that
        /// it never leaves that directory.
        CommonDirPath = "common-dir-path",
        /// A prefix of paths of the project: a `project-path`, or a folder written as a
        /// `project-path` and one trailing `/`; a path matches it when it begins with it.
        PathPrefix = "path-prefix",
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
        /// The full name of a git commit: 40 lower-case hexadecimal digits (SHA-1), or 64
        /// (SHA-256) in a repository of that object format.
        CommitSha = "commit-sha",
        /// A coverage unit, `<spec>/R<k>/AC<k>`: the sequence of a specification, four digits
        /// or five or more without a leading zero, a requirement and an acceptance criterion of
        /// it, numbers from 1 (SPEC-0003, Coverage and verification).
        CoverageUnit = "coverage-unit",
        /// An ISO 4217 code of a currency: three upper-case ASCII letters.
        Currency = "currency",
        /// A UUID in its canonical text: 32 lower-case hexadecimal digits in groups of 8, 4, 4,
        /// 4 and 12 joined by hyphens.
        Uuid = "uuid",
        /// A version of Semantic Versioning 2.0.0: `MAJOR.MINOR.PATCH`, numbers without a leading
        /// zero, with an optional pre-release after `-` and build metadata after `+`.
        SemanticVersion = "semantic-version",
        /// The name of a project, the slug of its worktrees: lower-case words of ASCII letters
        /// and digits joined by single hyphens.
        ProjectName = "project-name",
        /// The identifier of an artifact: a value of one of the formats of
        /// [`ARTIFACT_ID_FORMATS`], the identifiers of the kinds of artifact.
        ArtifactId = "artifact-id",
        /// The subject of a gate or of a reconciliation: an `artifact-id`, or the word
        /// `configuration`, the configuration of a run.
        SubjectId = "subject-id",
        /// The identifier of an item of the checklist of an issue, `C` and a number from 1
        /// without a leading zero, assigned by the engine (SPEC-0002, Checklists; #393).
        ItemId = "item-id",
        /// A requirement that an item of a checklist meets: `<spec>/R<k>`, a whole requirement,
        /// or `<spec>/R<k>/AC<k>`, one of its acceptance criteria, a `coverage-unit` (SPEC-0002,
        /// table Evidence kinds; #393).
        RequirementRef = "requirement-ref",
        /// The name of an environment variable of the configuration: `WAYLOOP_` and any
        /// further characters (SPEC-0004 R35).
        WayloopVariable = "wayloop-variable",
    }
}

/// The format of the identifier of an artifact of `kind` (SPEC-0001, Identifiers): the one map
/// from a kind to its identifier, read by [`ARTIFACT_ID_FORMATS`] and by the allocator of the
/// core.
#[must_use]
pub const fn artifact_id_format(kind: ArtifactKind) -> Format {
    match kind {
        ArtifactKind::Brief => Format::BriefId,
        ArtifactKind::CouncilReport => Format::CouncilId,
        ArtifactKind::Gate => Format::GateId,
        ArtifactKind::Milestone => Format::MilestoneId,
        ArtifactKind::Epic => Format::EpicId,
        ArtifactKind::Story => Format::StoryId,
        ArtifactKind::Specification => Format::SpecId,
        ArtifactKind::Change => Format::ChangeId,
        ArtifactKind::Task => Format::TaskId,
        ArtifactKind::Handover => Format::HandoverId,
    }
}

/// The formats of the identifiers of the kinds of artifact (SPEC-0001, Identifiers), the
/// alternatives of the format `artifact-id`, in the order of [`ArtifactKind::ALL`].
#[expect(
    clippy::indexing_slicing,
    reason = "evaluated when compiled: an index out of bounds does not compile"
)]
pub const ARTIFACT_ID_FORMATS: [Format; ArtifactKind::ALL.len()] = {
    let mut formats = [Format::BriefId; ArtifactKind::ALL.len()];
    let mut i = 0;
    while i < formats.len() {
        formats[i] = artifact_id_format(ArtifactKind::ALL[i]);
        i += 1;
    }
    formats
};

/// The most characters of a name of the project policy, a value of the format `policy-name`
/// (#267, decided by the maintainer on 2026-11-25): the schema of the name states it as
/// `maxLength`, so that an error that lists names of the policy in `expected` stays bounded.
pub const POLICY_NAME_MAX_CHARS: usize = 32;

/// The characters of a value of the format `currency`, an ISO 4217 code.
pub const CURRENCY_CHARS: usize = 3;

/// The characters of a value of the format `uuid`: 32 hexadecimal digits and four hyphens.
pub const UUID_CHARS: usize = 36;

impl Format {
    /// The formats of which a value of a composed format is one, `[]` for a format of its own:
    /// an `artifact-id` is a value of one of [`ARTIFACT_ID_FORMATS`], and a `subject-id` an
    /// `artifact-id` or the word of [`CONFIGURATION_SUBJECT`](crate::value::CONFIGURATION_SUBJECT).
    #[must_use]
    pub const fn alternatives(self) -> &'static [Format] {
        match self {
            Self::ArtifactId => &ARTIFACT_ID_FORMATS,
            Self::SubjectId => &[Self::ArtifactId],
            _ => &[],
        }
    }

    /// The most characters of a value of the format, which every schema that uses the format
    /// states as `maxLength` beside it; `None` for a format that bounds no length of its own.
    #[must_use]
    pub const fn max_chars(self) -> Option<usize> {
        match self {
            Self::PolicyName => Some(POLICY_NAME_MAX_CHARS),
            Self::Sha256 => Some(Sha256::TEXT_LEN),
            Self::CommitSha => Some(CommitSha::SHA256_LEN),
            Self::Currency => Some(CURRENCY_CHARS),
            Self::Uuid => Some(UUID_CHARS),
            _ => None,
        }
    }

    /// The fewest characters of a value of the format, which every schema that uses the format
    /// states as `minLength` beside it; `None` for a format that bounds no length of its own. A
    /// client that ignores named formats still checks the length of a digest (#355, decided by
    /// the maintainer on 2026-11-28), and of every other value of a fixed length (#356).
    #[must_use]
    pub const fn min_chars(self) -> Option<usize> {
        match self {
            Self::Sha256 => Some(Sha256::TEXT_LEN),
            Self::CommitSha => Some(CommitSha::SHA1_LEN),
            Self::Currency => Some(CURRENCY_CHARS),
            Self::Uuid => Some(UUID_CHARS),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ARTIFACT_ID_FORMATS, Format, POLICY_NAME_MAX_CHARS};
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
            Format::PathPrefix => 9,
            Format::Capability => 10,
            Format::PolicyName => 11,
            Format::BriefId => 12,
            Format::CouncilId => 13,
            Format::BriefOrCouncilId => 14,
            Format::GateId => 15,
            Format::EpicId => 16,
            Format::StoryId => 17,
            Format::SpecId => 18,
            Format::ChangeId => 19,
            Format::TaskId => 20,
            Format::MilestoneId => 21,
            Format::HandoverId => 22,
            Format::RequirementId => 23,
            Format::CriterionId => 24,
            Format::DecisionId => 25,
            Format::QuestionId => 26,
            Format::JsonPointer => 27,
            Format::CommitSha => 28,
            Format::CoverageUnit => 29,
            Format::Currency => 30,
            Format::Uuid => 31,
            Format::SemanticVersion => 32,
            Format::ProjectName => 33,
            Format::ArtifactId => 34,
            Format::SubjectId => 35,
            Format::ItemId => 36,
            Format::RequirementRef => 37,
            Format::WayloopVariable => 38,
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
                "path-prefix",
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
                "commit-sha",
                "coverage-unit",
                "currency",
                "uuid",
                "semantic-version",
                "project-name",
                "artifact-id",
                "subject-id",
                "item-id",
                "requirement-ref",
                "wayloop-variable",
            ]
        );
        for unknown in ["email", "uint32", "", "Date"] {
            assert_eq!(Format::from_id(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn only_the_policy_name_the_digests_and_the_fixed_forms_bound_their_length() {
        for format in Format::ALL {
            let (min, max) = match format {
                Format::PolicyName => (None, Some(POLICY_NAME_MAX_CHARS)),
                Format::Sha256 => (Some(Sha256::TEXT_LEN), Some(Sha256::TEXT_LEN)),
                Format::CommitSha => (Some(40), Some(64)),
                Format::Currency => (Some(3), Some(3)),
                Format::Uuid => (Some(36), Some(36)),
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

    #[test]
    fn an_artifact_id_is_the_identifier_of_any_kind_of_artifact() {
        use crate::artifact::ArtifactKind;
        // One format per kind of artifact, each an identifier format of its own.
        assert_eq!(ARTIFACT_ID_FORMATS.len(), ArtifactKind::ALL.len());
        let mut distinct = ARTIFACT_ID_FORMATS.to_vec();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), ARTIFACT_ID_FORMATS.len());
        for format in ARTIFACT_ID_FORMATS {
            assert!(format.id().ends_with("-id"), "{format}");
            assert_eq!(format.alternatives(), [], "{format}");
        }
        assert_eq!(Format::SubjectId.alternatives(), [Format::ArtifactId]);
        let composed: Vec<Format> = Format::ALL
            .into_iter()
            .filter(|f| !f.alternatives().is_empty())
            .collect();
        assert_eq!(composed, [Format::ArtifactId, Format::SubjectId]);
    }
}
