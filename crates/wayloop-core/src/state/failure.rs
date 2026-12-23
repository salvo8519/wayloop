//! The failure note of every `attempt_failed` (SPEC-0002 R26, section Events, the frame of a
//! result; #426, decided by the maintainer on 2026-12-21, Q75; task T6b, third part).
//!
//! One generator of the core writes the note `{tried, failed, first_error, next}` for every
//! source, from the facts of that source; a result supplies at most `first_error`, so that no
//! member of a result carries a note that the engine rewrites. The note names how many checks and
//! items failed and points to the lists of its event, `failing_checks` and `failing_items`,
//! rather than copying them, so that its length does not grow with the result.

use wayloop_schemas::event::checklist::ItemId;
use wayloop_schemas::event::machine::{FailureNote, FailureSource};
use wayloop_schemas::value::{Text, ToolName};

use super::transitions::TransitionId;

/// The source of the `attempt_failed` of each row built that records one (section Events, the
/// payload of `attempt_failed`): a failing verification (I11) and the refutation of an item
/// checked at `build` (I52, R71). The rows of the review, the checks of the pull request, the
/// merge, the overlap and the lease come with their tasks.
const SOURCES: [(TransitionId, FailureSource); 3] = [
    (TransitionId::I11, FailureSource::Verification),
    (TransitionId::I20, FailureSource::PullRequestChecks),
    (TransitionId::I52, FailureSource::Checklist),
];

/// The source of the `attempt_failed` that the row `row` records; none for a row not built.
#[must_use]
pub fn source_of(row: TransitionId) -> Option<FailureSource> {
    SOURCES.iter().find(|(r, _)| *r == row).map(|(_, s)| *s)
}

/// The facts of a failed attempt that its note is written from.
#[derive(Debug, Clone, Copy)]
pub struct Failure<'f> {
    /// The number of the attempt that failed, from 1.
    pub attempt: u64,
    /// What ended it.
    pub source: FailureSource,
    /// The failing checks, sorted by code point.
    pub failing_checks: &'f [ToolName],
    /// The failing items, sorted by number.
    pub failing_items: &'f [ItemId],
    /// The first item a verifier refuted, by number, for the source `checklist` (R71); it is not
    /// a failing item, which only the checks name.
    pub refuted: Option<ItemId>,
    /// The first error that the result supplied, when it supplied one (R96: `first_error` of a
    /// `verification_result`).
    pub first_error: Option<&'f Text>,
}

/// What the attempt tried, by its source.
const fn tried(source: FailureSource) -> &'static str {
    match source {
        FailureSource::Verification => "the verification of the work of build",
        FailureSource::PullRequestChecks => "the required checks of the pull request",
        FailureSource::Review => "the review of the work against its coverage units",
        FailureSource::MergeRejected => "the merge, which its gate rejected",
        FailureSource::Checklist => "the checklist, whose item a verifier refuted",
        FailureSource::LaneOverlap => "the work, whose changed paths overlap another lane",
        FailureSource::LeaseExpired => "the step, whose lease ended",
    }
}

/// What to try next, by the source of the failure.
const fn next(source: FailureSource) -> &'static str {
    match source {
        FailureSource::Verification | FailureSource::PullRequestChecks => {
            "Make the failing checks and items pass in build, then verify again."
        }
        FailureSource::Review => "Cover the uncovered units in build, then verify again.",
        FailureSource::MergeRejected => {
            "Address the reasons of the rejection in build, then verify again."
        }
        FailureSource::Checklist => {
            "Redo the work of the refuted item, then continue from its step."
        }
        FailureSource::LaneOverlap => {
            "Rebuild the work so that it no longer overlaps the other lane."
        }
        FailureSource::LeaseExpired => "Claim the issue again and resume from its hand-over.",
    }
}

/// The plural of `noun` for `n`.
fn counted(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// The note of the failed attempt `failure`. Its `first_error` is the one the result supplied;
/// otherwise the first failing check by name, then the first failing item by number, then the
/// first refuted item by number, whose reason its `checklist_item_refuted` holds (a reason may be
/// longer than a `first_error`, so it is pointed to, not copied), and a fixed text when nothing
/// failed by name (a review, a rejection, the end of a lease).
#[must_use]
pub fn note(failure: &Failure<'_>) -> FailureNote {
    let first_error = failure.first_error.cloned().unwrap_or_else(|| {
        Text::new(
            match (
                failure.failing_checks.first(),
                failure.failing_items.first(),
                failure.refuted,
            ) {
                (Some(check), _, _) => format!("The check {} did not pass.", check.as_str()),
                (None, Some(item), _) => format!("The item {item} did not pass."),
                (None, None, Some(item)) => {
                    format!("The item {item} was refuted; its reason is in checklist_item_refuted.")
                }
                (None, None, None) => "The failure reported no first error.".to_owned(),
            },
        )
    });
    FailureNote {
        tried: Text::new(format!(
            "Attempt {}: {}.",
            failure.attempt,
            tried(failure.source)
        )),
        failed: Text::new(format!(
            "{} and {} failed, named in failing_checks and failing_items.",
            counted(failure.failing_checks.len(), "check"),
            counted(failure.failing_items.len(), "item"),
        )),
        first_error,
        next: Text::new(next(failure.source)),
    }
}

#[cfg(test)]
mod tests {
    use wayloop_schemas::event::checklist::ItemId;
    use wayloop_schemas::event::machine::FailureSource;
    use wayloop_schemas::value::{Text, ToolName};

    use super::{Failure, note};

    #[test]
    fn q75_the_engine_writes_the_note_and_the_result_supplies_only_its_first_error() {
        let checks = [ToolName::new("unit")];
        let items = [ItemId::from_number(3).unwrap()];
        let mut failure = Failure {
            attempt: 2,
            source: FailureSource::Verification,
            failing_checks: &checks,
            failing_items: &items,
            refuted: None,
            first_error: None,
        };
        let written = note(&failure);
        assert_eq!(
            written.tried.as_str(),
            "Attempt 2: the verification of the work of build."
        );
        assert_eq!(
            written.failed.as_str(),
            "1 check and 1 item failed, named in failing_checks and failing_items."
        );
        assert_eq!(written.first_error.as_str(), "The check unit did not pass.");
        let supplied = Text::new("assertion failed at tests/entries.rs:4");
        failure.first_error = Some(&supplied);
        assert_eq!(note(&failure).first_error, supplied);
        failure.failing_checks = &[];
        failure.first_error = None;
        assert_eq!(
            note(&failure).first_error.as_str(),
            "The item C3 did not pass."
        );
        failure.failing_items = &[];
        failure.source = FailureSource::Review;
        let review = note(&failure);
        assert_eq!(
            review.failed.as_str(),
            "0 checks and 0 items failed, named in failing_checks and failing_items."
        );
        assert_eq!(
            review.first_error.as_str(),
            "The failure reported no first error."
        );
        // R71: a refutation names no failing item; its note points to the refuted item.
        failure.source = FailureSource::Checklist;
        failure.refuted = items.first().copied();
        assert_eq!(
            note(&failure).first_error.as_str(),
            "The item C3 was refuted; its reason is in checklist_item_refuted."
        );
    }
}
