//! Named formats of the subset and the fixes derived from them (SPEC-0001, Identifiers and
//! the field tables; the list is in the documentation of the parent module).
//!
//! Every check works on ASCII and reads the text once; no regular expression is involved. A
//! fix is offered only when it is a value the format accepts and differs from the text.

use core::cmp::Ordering;

use wayloop_schemas::event::checklist::{ITEM_PREFIX, ItemId};
use wayloop_schemas::hash::{CommitSha, Sha256, is_lower_hex};
// The written forms of numbers are shared with the reading of the contract types, so that the
// format checker and the types read one rule (ADR 0030).
use wayloop_schemas::config::VARIABLE_PREFIX;
use wayloop_schemas::number::{all_digits, is_counter, is_sequence};
use wayloop_schemas::time::{Fraction, Timestamp, is_date, is_utc_date_time};
use wayloop_schemas::value::{
    CONFIGURATION_SUBJECT, CoverageUnit, ProjectPath, RequirementRef, TrackerHandle,
};
use wayloop_schemas::{CURRENCY_CHARS, Format, Pointer, UUID_CHARS};

/// How a named format is checked. The match in [`shape`] is exhaustive over [`Format`], the
/// one list of named formats shared with the generator of `wayloop-schemas` (ADR 0030 G2): a
/// format added there does not compile until it is checked here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// RFC 3339 `full-date`.
    Date,
    /// RFC 3339 date-time in UTC, written with `Z`.
    UtcDateTime,
    /// RFC 3339 date-time in UTC in whole seconds, as [`Timestamp::accepts`] reads it.
    Timestamp,
    /// A SHA-256 digest, as [`Sha256::accepts`] reads it.
    Sha256,
    /// `session-<8 hex>-<date>-<NN>`.
    SessionId,
    /// BCP 47 language tag: language, script, region and variants.
    LanguageTag,
    /// Tracker handle, as [`TrackerHandle::accepts`] reads it.
    TrackerHandle,
    /// A path relative to a root, in one spelling, as [`ProjectPath::accepts`] reads it: the
    /// root of the project, or the git common directory.
    RelativePath,
    /// A prefix of relative paths: a relative path, or a folder written as one and a trailing
    /// `/`.
    PathPrefix,
    /// Lower-case words of ASCII letters and digits joined by single hyphens.
    HyphenatedWords,
    /// A name of the policy: a lower-case ASCII letter, then lower-case ASCII letters, digits and
    /// hyphens.
    PolicyName,
    /// `<PREFIX>-<seq>`, with one of the prefixes: four digits, or five or more without a
    /// leading zero.
    Sequence(&'static [&'static str]),
    /// `M<n>`: `0` or a number without a leading zero.
    Milestone,
    /// `HANDOVER-<issue>-<k>`, both numbers from 1.
    Handover,
    /// `<PREFIX><k>`, a part of an artifact: a number from 1.
    Part(&'static str),
    /// `C<k>`, an item of a checklist: a part whose number is bounded by its type, as
    /// [`ItemId::accepts`] reads it, so that the format and the type accept the same texts.
    Item,
    /// An RFC 6901 JSON pointer, as [`Pointer::parse`] reads it.
    JsonPointer,
    /// The full name of a git commit, as [`CommitSha::accepts`] reads it.
    CommitSha,
    /// `<spec>/R<k>/AC<k>`, a coverage unit, as [`CoverageUnit::accepts`] reads it.
    CoverageUnit,
    /// `<spec>/R<k>` or `<spec>/R<k>/AC<k>`, a requirement or one of its acceptance criteria,
    /// as [`RequirementRef::accepts`] reads it.
    RequirementRef,
    /// Three upper-case ASCII letters.
    Currency,
    /// A UUID in lower-case hexadecimal digits, `8-4-4-4-12`.
    Uuid,
    /// A version of Semantic Versioning 2.0.0.
    SemanticVersion,
    /// A text that starts with a fixed prefix.
    Prefix(&'static str),
    /// A value of one of the formats, or the word when one is given: a composed format of
    /// [`Format::alternatives`].
    OneOf(&'static [Format], Option<&'static str>),
}

/// The shape that checks `format`.
const fn shape(format: Format) -> Shape {
    match format {
        Format::Date => Shape::Date,
        Format::UtcDateTime => Shape::UtcDateTime,
        Format::Timestamp => Shape::Timestamp,
        Format::Sha256 => Shape::Sha256,
        Format::SessionId => Shape::SessionId,
        Format::LanguageTag => Shape::LanguageTag,
        Format::TrackerHandle => Shape::TrackerHandle,
        Format::ProjectPath | Format::CommonDirPath => Shape::RelativePath,
        Format::PathPrefix => Shape::PathPrefix,
        Format::Capability | Format::ProjectName => Shape::HyphenatedWords,
        Format::PolicyName => Shape::PolicyName,
        Format::BriefId => Shape::Sequence(&["BRIEF"]),
        Format::CouncilId => Shape::Sequence(&["COUNCIL"]),
        Format::BriefOrCouncilId => Shape::Sequence(&["BRIEF", "COUNCIL"]),
        Format::GateId => Shape::Sequence(&["GATE"]),
        Format::EpicId => Shape::Sequence(&["EPIC"]),
        Format::StoryId => Shape::Sequence(&["STORY"]),
        Format::SpecId => Shape::Sequence(&["SPEC"]),
        Format::ChangeId => Shape::Sequence(&["CHANGE"]),
        Format::TaskId => Shape::Sequence(&["TASK"]),
        Format::MilestoneId => Shape::Milestone,
        Format::HandoverId => Shape::Handover,
        Format::RequirementId => Shape::Part("R"),
        Format::CriterionId => Shape::Part("AC"),
        Format::DecisionId => Shape::Part("D"),
        Format::QuestionId => Shape::Part("Q"),
        Format::ItemId => Shape::Item,
        Format::RequirementRef => Shape::RequirementRef,
        Format::JsonPointer => Shape::JsonPointer,
        Format::CommitSha => Shape::CommitSha,
        Format::CoverageUnit => Shape::CoverageUnit,
        Format::Currency => Shape::Currency,
        Format::Uuid => Shape::Uuid,
        Format::SemanticVersion => Shape::SemanticVersion,
        Format::WayloopVariable => Shape::Prefix(VARIABLE_PREFIX),
        Format::ArtifactId => Shape::OneOf(Format::ArtifactId.alternatives(), None),
        Format::SubjectId => Shape::OneOf(
            Format::SubjectId.alternatives(),
            Some(CONFIGURATION_SUBJECT),
        ),
    }
}

/// Whether `text` is in the form of `format`.
pub(crate) fn accepts(format: Format, text: &str) -> bool {
    shape(format).accepts(text)
}

/// The prefix of `format` when it is the identifier of a part, such as `R` of a requirement or
/// `C` of an item of a checklist; `None` for any other format.
pub(crate) const fn part_prefix(format: Format) -> Option<&'static str> {
    match shape(format) {
        Shape::Part(prefix) => Some(prefix),
        Shape::Item => Some(ITEM_PREFIX),
        _ => None,
    }
}

/// The prefix of `format` when it is the identifier of an artifact of one type, such as `SPEC`
/// of a specification; `None` for any other format.
const fn sequence_prefix(format: Format) -> Option<&'static str> {
    match shape(format) {
        Shape::Sequence([prefix]) => Some(prefix),
        _ => None,
    }
}

/// The number of `text`, an identifier of `format`, without leading zeros (`0` for zeros only):
/// `7` of `TASK-0007`, `12` of `M12`. `None` when `format` does not number its identifiers with
/// one number after one prefix, as an artifact of one type and a milestone do, or when `text`
/// is not in its form.
pub(crate) fn identifier_number(format: Format, text: &str) -> Option<&str> {
    let digits = match shape(format) {
        Shape::Sequence([prefix]) => sequence_digits(prefix, text)?,
        Shape::Milestone => milestone_digits(text)?,
        _ => return None,
    };
    number(digits)
}

/// The first number of `format`, given to the first identifier of a kind that has none yet:
/// `0` of a milestone (`M0`), `1` of a sequence (`TASK-0001`) (SPEC-0001, Identifiers). `None`
/// when `format` does not number its identifiers as [`identifier_number`] reads them.
pub(crate) const fn first_number(format: Format) -> Option<&'static str> {
    match shape(format) {
        Shape::Milestone => Some("0"),
        Shape::Sequence(_) => Some("1"),
        _ => None,
    }
}

/// The sequence of `text` when it is `<prefix>-<seq>` in its one form.
fn sequence_digits<'t>(prefix: &str, text: &'t str) -> Option<&'t str> {
    text.strip_prefix(prefix)?
        .strip_prefix('-')
        .filter(|digits| is_sequence(digits))
}

/// The number of `text` when it is the milestone identifier `M<n>` in its one form.
fn milestone_digits(text: &str) -> Option<&str> {
    text.strip_prefix(MILESTONE_PREFIX)
        .filter(|digits| *digits == "0" || is_counter(digits))
}

/// The identifier of `format` whose number is `digits`, ASCII digits without a leading zero
/// or `0`, in its one form: `TASK-0007` for a task numbered `7`, `M12` for a milestone numbered
/// `12`. `None` when `format` does not number its identifiers as [`identifier_number`] reads
/// them.
pub(crate) fn numbered(format: Format, digits: &str) -> Option<String> {
    match shape(format) {
        Shape::Sequence([prefix]) => Some(sequence_id(prefix, digits)),
        Shape::Milestone => Some(milestone_id(digits)),
        _ => None,
    }
}

/// The identifier `<prefix>-<seq>` whose number is `digits`, without a leading zero or `0`:
/// the number padded to four digits.
fn sequence_id(prefix: &str, digits: &str) -> String {
    format!("{prefix}-{}", padded(digits))
}

/// The sequence of an identifier whose number is `digits`, without a leading zero or `0`,
/// padded to four digits (SPEC-0001, Identifiers).
fn padded(digits: &str) -> String {
    format!("{digits:0>4}")
}

/// The milestone identifier `M<n>` whose number is `digits`, without a leading zero or `0`.
fn milestone_id(digits: &str) -> String {
    format!("{MILESTONE_PREFIX}{digits}")
}

/// The prefix of a milestone identifier.
const MILESTONE_PREFIX: &str = "M";

/// The prefix of the identifier of a hand-over record, `HANDOVER-<issue>-<k>`.
const HANDOVER_PREFIX: &str = "HANDOVER";

/// The order of two decimal numbers written without a leading zero, or `0`: the longer is the
/// greater, and two of one length compare as text.
pub(crate) fn by_value(a: &str, b: &str) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// The decimal number `digits`, ASCII digits without a leading zero or `0`, plus one.
pub(crate) fn incremented(digits: &str) -> String {
    let mut bytes: Vec<u8> = digits.bytes().collect();
    let mut carry = true;
    for byte in bytes.iter_mut().rev() {
        if *byte == b'9' {
            *byte = b'0';
        } else {
            *byte += 1;
            carry = false;
            break;
        }
    }
    if carry {
        bytes.insert(0, b'1');
    }
    bytes.into_iter().map(char::from).collect()
}

/// A corrected value for `text`, when one can be derived and `format` accepts it.
pub(crate) fn fix(format: Format, text: &str) -> Option<String> {
    // A fix longer than the format allows is not a value that can be written at the pointer.
    shape(format).fix(text).filter(|candidate| {
        format
            .max_chars()
            .is_none_or(|max| candidate.chars().nth(max).is_none())
    })
}

impl Shape {
    /// Whether `text` is in the form of the shape.
    fn accepts(self, text: &str) -> bool {
        match self {
            Shape::Date => is_date(text.as_bytes()),
            Shape::UtcDateTime => is_utc_date_time(text.as_bytes(), Fraction::Allowed),
            Shape::Timestamp => Timestamp::accepts(text),
            Shape::Sha256 => Sha256::accepts(text),
            Shape::SessionId => is_session_id(text),
            Shape::LanguageTag => is_language_tag(text),
            Shape::TrackerHandle => TrackerHandle::accepts(text),
            Shape::RelativePath => ProjectPath::accepts(text),
            Shape::PathPrefix => ProjectPath::accepts(text.strip_suffix('/').unwrap_or(text)),
            Shape::HyphenatedWords => is_hyphenated_words(text),
            Shape::PolicyName => is_policy_name(text),
            Shape::Sequence(prefixes) => prefixes
                .iter()
                .any(|prefix| sequence_digits(prefix, text).is_some()),
            Shape::Milestone => milestone_digits(text).is_some(),
            Shape::Handover => text
                .strip_prefix(HANDOVER_PREFIX)
                .and_then(|rest| rest.strip_prefix('-'))
                .and_then(|rest| rest.split_once('-'))
                .is_some_and(|(issue, k)| is_counter(issue) && is_counter(k)),
            Shape::Part(prefix) => text.strip_prefix(prefix).is_some_and(is_counter),
            Shape::Item => ItemId::accepts(text),
            Shape::JsonPointer => Pointer::parse(text).is_some(),
            Shape::CommitSha => CommitSha::accepts(text),
            Shape::CoverageUnit => CoverageUnit::accepts(text),
            Shape::RequirementRef => RequirementRef::accepts(text),
            Shape::Currency => {
                text.len() == CURRENCY_CHARS && text.bytes().all(|b| b.is_ascii_uppercase())
            }
            Shape::Uuid => is_uuid(text),
            Shape::SemanticVersion => is_semantic_version(text),
            Shape::Prefix(prefix) => text.starts_with(prefix),
            Shape::OneOf(formats, word) => {
                word == Some(text) || formats.iter().any(|format| accepts(*format, text))
            }
        }
    }

    /// A corrected value for `text`, when one can be derived and the shape accepts it.
    fn fix(self, text: &str) -> Option<String> {
        let candidate = match self {
            Shape::Date
            | Shape::UtcDateTime
            | Shape::Timestamp
            | Shape::Sha256
            | Shape::SessionId
            | Shape::JsonPointer
            | Shape::CommitSha
            | Shape::Currency
            | Shape::Uuid
            | Shape::SemanticVersion => None,
            // The name of a variable is written in upper case (R35).
            Shape::Prefix(_) => Some(text.to_ascii_uppercase()),
            Shape::LanguageTag => Some(text.replace('_', "-")),
            // One spelling of a person: `@` and the user name in lower case.
            Shape::TrackerHandle => Some(format!(
                "@{}",
                text.strip_prefix('@').unwrap_or(text).to_ascii_lowercase()
            )),
            Shape::RelativePath => project_path_fix(text),
            Shape::PathPrefix => path_prefix_fix(text),
            Shape::HyphenatedWords => hyphenated_words_fix(text),
            Shape::PolicyName => Some(text.to_ascii_lowercase()),
            Shape::Sequence(prefixes) => prefixes.iter().find_map(|prefix| {
                after_prefix(text, &[prefix])
                    .and_then(number)
                    .map(|n| sequence_id(prefix, n))
            }),
            Shape::Milestone => after_prefix(text, &["MILESTONE", MILESTONE_PREFIX])
                .and_then(number)
                .map(milestone_id),
            Shape::Handover => after_prefix(text, &[HANDOVER_PREFIX]).and_then(|rest| {
                let (issue, k) = rest.split_once('-')?;
                Some(format!(
                    "{HANDOVER_PREFIX}-{}-{}",
                    number(issue)?,
                    number(k)?
                ))
            }),
            Shape::Part(prefix) => part_fix(prefix, text),
            Shape::Item => part_fix(ITEM_PREFIX, text),
            // A coverage unit is a requirement reference of three parts: the same fix, which
            // `accepts` below keeps only when it has the three parts.
            Shape::RequirementRef | Shape::CoverageUnit => requirement_fix(text),
            Shape::OneOf(formats, _) => formats.iter().find_map(|format| fix(*format, text)),
        }?;
        (candidate != text && self.accepts(&candidate)).then_some(candidate)
    }
}

/// The path written in its one spelling: `\` as `/`, without empty and `.` segments. None for
/// an absolute path, whose meaning a fix would change.
fn project_path_fix(text: &str) -> Option<String> {
    if text.starts_with(['/', '\\']) {
        return None;
    }
    let segments: Vec<&str> = text
        .split(['/', '\\'])
        .filter(|segment| !matches!(*segment, "" | "."))
        .collect();
    Some(segments.join("/"))
}

/// The prefix written in its one spelling: the text without its trailing separators written
/// as a project path ([`project_path_fix`]), and one `/` after it when the text ended with a
/// separator, the mark of a folder. None for an absolute path.
fn path_prefix_fix(text: &str) -> Option<String> {
    let path = text.trim_end_matches(['/', '\\']);
    let fixed = project_path_fix(path)?;
    Some(if path.len() < text.len() {
        format!("{fixed}/")
    } else {
        fixed
    })
}

/// Whether `text` is one or more words of `[a-z0-9]+` joined by single hyphens: a
/// `capability`, and the slug of a branch (SPEC-0001, Naming grammar).
pub(crate) fn is_hyphenated_words(text: &str) -> bool {
    text.split('-').all(|word| {
        !word.is_empty()
            && word
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}

/// Whether `text` is a name of the policy: `[a-z][a-z0-9-]*`.
pub(crate) fn is_policy_name(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The words of an ASCII `text` in lower case, every run of other characters written as one
/// hyphen, none at either end. None for a text with a character outside ASCII, which a fix
/// would drop and so change its meaning.
pub(crate) fn hyphenated_words_fix(text: &str) -> Option<String> {
    if !text.is_ascii() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    Some(words.join("-"))
}

/// The requirement `<spec>/R<k>` of the requirement `requirement` of the specification `spec`,
/// the form of the formats `requirement-ref` and `coverage-unit`: the sequence of the
/// specification without its prefix `SPEC-`, as `0003/R1` for `R1` of `SPEC-0003` (SPEC-0003,
/// Coverage and verification). The one place that writes it, so that the requirements a task
/// cites and the coverage units planned for it are compared in one form. A specification
/// identifier out of its form, which the schema of its event refuses before it reaches the
/// state, keeps its text and matches no unit.
pub(crate) fn requirement_ref(spec: &str, requirement: &str) -> String {
    let sequence = sequence_prefix(Format::SpecId)
        .and_then(|prefix| sequence_digits(prefix, spec))
        .unwrap_or(spec);
    format!("{sequence}/{requirement}")
}

/// The requirement written in its one form: the sequence of the specification padded to four
/// digits, without a prefix `SPEC-`; `R` and `AC` in upper case with their numbers without
/// leading zeros. None when a part is not a number, or when there are not two or three parts.
fn requirement_fix(text: &str) -> Option<String> {
    let mut parts = text.split('/');
    let spec = parts.next()?;
    let spec = sequence_prefix(Format::SpecId)
        .and_then(|prefix| after_prefix(spec, &[prefix]))
        .unwrap_or(spec);
    let mut fixed = format!(
        "{}/{}",
        sequence_number(spec)?,
        part_fix(part_prefix(Format::RequirementId)?, parts.next()?)?
    );
    if let Some(criterion) = parts.next() {
        let criterion = part_fix(part_prefix(Format::CriterionId)?, criterion)?;
        fixed = format!("{fixed}/{criterion}");
    }
    parts.next().is_none().then_some(fixed)
}

/// The part `text` written in its one form, `prefix` and its number without leading zeros,
/// whatever the case of the prefix and with an optional separator after it.
fn part_fix(prefix: &str, text: &str) -> Option<String> {
    after_prefix(text, &[prefix])
        .and_then(number)
        .map(|n| format!("{prefix}{n}"))
}

/// The sequence of an identifier of an artifact written in its one form: the number of `text`
/// padded to four digits.
fn sequence_number(text: &str) -> Option<String> {
    number(text).map(padded)
}

/// What follows the first of `prefixes` that starts `text`, ignoring ASCII case, and one
/// optional separator (`-`, `_` or a space).
fn after_prefix<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    let rest = prefixes.iter().find_map(|prefix| {
        let head = text.get(..prefix.len())?;
        head.eq_ignore_ascii_case(prefix)
            .then(|| text.get(prefix.len()..))
            .flatten()
    })?;
    Some(rest.strip_prefix(['-', '_', ' ']).unwrap_or(rest))
}

/// The digits of `text` without leading zeros (`0` for zeros only), when `text` is one or
/// more ASCII digits.
fn number(text: &str) -> Option<&str> {
    if !all_digits(text) {
        return None;
    }
    let trimmed = text.trim_start_matches('0');
    Some(if trimmed.is_empty() { "0" } else { trimmed })
}

/// Whether `text` is the identifier of a session, `session-<ledger>-<YYYY-MM-DD>-<NN>`
/// (SPEC-0003 R47): eight lower-case hexadecimal digits of the ledger, a day of the calendar,
/// and a number from 1 written with at least two digits, `01` to `99`, then without a leading
/// zero.
fn is_session_id(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("session-") else {
        return false;
    };
    let bytes = rest.as_bytes();
    let [l0, l1, l2, l3, l4, l5, l6, l7, b'-', rest @ ..] = bytes else {
        return false;
    };
    let ledger = [*l0, *l1, *l2, *l3, *l4, *l5, *l6, *l7];
    let Some((date, number)) = rest.split_at_checked(10) else {
        return false;
    };
    let Some(number) = number.strip_prefix(b"-") else {
        return false;
    };
    let number_ok = number.len() >= 2
        && number.iter().all(u8::is_ascii_digit)
        && number.iter().any(|b| *b != b'0')
        && (number.len() == 2 || number.first() != Some(&b'0'));
    ledger.into_iter().all(is_lower_hex) && is_date(date) && number_ok
}

/// Whether `text` is a UUID in its canonical text: [`UUID_CHARS`] characters, lower-case
/// hexadecimal digits in groups of 8, 4, 4, 4 and 12 joined by hyphens.
fn is_uuid(text: &str) -> bool {
    const HYPHENS: [usize; 4] = [8, 13, 18, 23];
    text.len() == UUID_CHARS
        && text.bytes().enumerate().all(|(i, b)| {
            if HYPHENS.contains(&i) {
                b == b'-'
            } else {
                is_lower_hex(b)
            }
        })
}

/// Whether `text` is a version of Semantic Versioning 2.0.0: three numbers joined by `.`,
/// each `0` or without a leading zero; then optionally `-` and the pre-release, identifiers of
/// ASCII letters, digits and hyphens joined by `.`, a numeric one without a leading zero; then
/// optionally `+` and the build metadata, identifiers of the same characters joined by `.`.
fn is_semantic_version(text: &str) -> bool {
    let (rest, build) = match text.split_once('+') {
        Some((rest, build)) => (rest, Some(build)),
        None => (text, None),
    };
    let (core, pre_release) = match rest.split_once('-') {
        Some((core, pre_release)) => (core, Some(pre_release)),
        None => (rest, None),
    };
    let identifier =
        |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let number = |n: &str| n == "0" || is_counter(n);
    let mut numbers = core.split('.');
    let core_ok = (0..3).all(|_| numbers.next().is_some_and(number)) && numbers.next().is_none();
    let pre_release_ok = pre_release.is_none_or(|pre| {
        pre.split('.')
            .all(|id| identifier(id) && (!all_digits(id) || number(id)))
    });
    let build_ok = build.is_none_or(|build| build.split('.').all(identifier));
    core_ok && pre_release_ok && build_ok
}

/// A BCP 47 tag limited to language, script, region and variants. Each subtag has one kind by
/// its shape, so reading them in order is enough: 2 or 3 letters (language, first only),
/// 4 letters (script, right after the language), 2 letters or 3 digits (region, after the
/// language or the script), 5 to 8 letters or digits or a digit and 3 (variant, last).
fn is_language_tag(text: &str) -> bool {
    let mut subtags = text.split('-');
    let language = subtags.next().unwrap_or_default();
    if !((2..=3).contains(&language.len()) && language.bytes().all(|b| b.is_ascii_alphabetic())) {
        return false;
    }
    // 1: after the language; 2: after the script; 3: after the region; 4: in the variants.
    let mut stage = 1;
    for subtag in subtags {
        let alpha = subtag.bytes().all(|b| b.is_ascii_alphabetic());
        let alnum = subtag.bytes().all(|b| b.is_ascii_alphanumeric());
        let starts_with_digit = subtag.bytes().next().is_some_and(|b| b.is_ascii_digit());
        stage = if stage == 1 && subtag.len() == 4 && alpha {
            2
        } else if stage <= 2
            && ((subtag.len() == 2 && alpha) || (subtag.len() == 3 && all_digits(subtag)))
        {
            3
        } else if alnum
            && ((5..=8).contains(&subtag.len()) || (subtag.len() == 4 && starts_with_digit))
        {
            4
        } else {
            return false;
        };
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{Shape, accepts, part_prefix, requirement_ref, shape};
    use wayloop_schemas::Format;

    #[test]
    fn a_requirement_is_named_by_the_sequence_of_its_specification() {
        let written = requirement_ref("SPEC-0003", "R1");
        assert_eq!(written, "0003/R1");
        assert!(accepts(Format::RequirementRef, &written), "{written}");
        assert!(
            accepts(Format::CoverageUnit, &format!("{written}/AC1")),
            "{written}"
        );
    }

    #[test]
    fn every_identifier_format_checks_its_own_prefix() {
        for format in Format::ALL {
            let name = format.id();
            if let Shape::Sequence(prefixes) = shape(format) {
                let lower: Vec<String> = prefixes.iter().map(|p| p.to_ascii_lowercase()).collect();
                assert_eq!(name, format!("{}-id", lower.join("-or-")));
                for prefix in prefixes {
                    assert!(accepts(format, &format!("{prefix}-0001")), "{name}");
                }
            }
            assert_eq!(
                part_prefix(format).is_some(),
                matches!(shape(format), Shape::Part(_) | Shape::Item),
                "{name}"
            );
            if let Some(prefix) = part_prefix(format) {
                assert!(name.ends_with("-id"), "{name}");
                assert!(accepts(format, &format!("{prefix}1")), "{name}");
            }
        }
    }
}
