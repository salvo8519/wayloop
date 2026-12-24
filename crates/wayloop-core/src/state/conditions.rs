//! The named conditions of SPEC-0002, section Named conditions: each defined once, cited by its
//! name, never restated by a row (R55). Each is one predicate on the views of one issue and of an
//! input, [`ConditionId::holds`] (task T15), which the guards and selectors that cite it call;
//! each also holds the places that cite it outside the transition table. The rows that cite it
//! are those whose [`conditions`](super::transitions::Transition) name it, and the codes that
//! cite it are those of the guards and rules whose
//! [`condition`](super::guards::GuardId::condition) it is.

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::state::IssueState;

use super::view::{Head, InputView, IssueView};

wayloop_schemas::closed_enum! {
    /// A named condition of section Named conditions.
    pub enum ConditionId {
        /// `h` differs from the recorded head; a head already in `heads` other than the recorded
        /// head is new.
        NewHead = "new_head",
        /// `h` is a head of `heads` other than the recorded head.
        StaleHead = "stale_head",
        /// A pull request is recorded and its recorded head equals `verified_head`.
        AtVerifiedHead = "at_verified_head",
        /// A pull request is recorded, `verified_head` is in `heads`, and the recorded head
        /// differs from `verified_head`.
        MovedAfterVerify = "moved_after_verify",
        /// `verified_head` is set and is not in `heads`; it holds when no pull request is
        /// recorded.
        VerifiedHeadUnpublished = "verified_head_unpublished",
        /// Every required check of the recorded policy is `success` in `checks`; it holds when
        /// the policy lists no required check.
        RequiredChecksGreen = "required_checks_green",
        /// A required check of the recorded policy is `failure` or `timed_out` in `checks`.
        RequiredCheckFailed = "required_check_failed",
        /// The issue waits for the required checks of its pull request (R38; #376, second
        /// critic pass of #370, B2).
        AwaitingRequiredChecks = "awaiting_required_checks",
    }
}

impl ConditionId {
    /// The places outside the transition table that cite the condition, as its column Cited by
    /// names them, in that order: requirements, sections and fields, without the rows of the
    /// tables and the codes of section Errors.
    #[must_use]
    pub const fn cited_elsewhere(self) -> &'static [&'static str] {
        match self {
            Self::NewHead => &["R37"],
            Self::StaleHead => &["R37", "section The functions of the core"],
            Self::AtVerifiedHead => &["R38", "notes on the table Issue transitions"],
            Self::MovedAfterVerify => &["R37", "R38", "section The functions of the core"],
            Self::VerifiedHeadUnpublished => &["R38", "section The functions of the core"],
            Self::RequiredChecksGreen => &[
                "R38",
                "R39",
                "section Gates and approval states",
                "the introduction and the notes of the table Issue transitions",
            ],
            Self::RequiredCheckFailed => &["notes on the table Issue transitions"],
            Self::AwaitingRequiredChecks => &["R38", "field `checks_wait`", "section Stop reasons"],
        }
    }
}

impl ConditionId {
    /// Whether the condition holds for `issue` and `input`. The head `h` of `new_head(h)` and
    /// `stale_head(h)` is the head the input names, and neither holds for an input that names
    /// none. `required_checks_green` and `required_check_failed` read `checks` after a check run
    /// at the recorded head is applied, as a row decided on that run reads them (second
    /// counter-review B3).
    #[must_use]
    pub fn holds(self, issue: &IssueView, input: &InputView) -> bool {
        let recorded = issue.recorded_head();
        match self {
            Self::NewHead => differs_from(input.head, recorded),
            Self::StaleHead => input
                .head
                .is_some_and(|h| issue.in_heads(h) && recorded != Some(h)),
            Self::AtVerifiedHead => Head::same(recorded, issue.verified_head),
            Self::MovedAfterVerify => {
                let (Some(head), Some(verified)) = (recorded, issue.verified_head) else {
                    return false;
                };
                issue.in_heads(verified) && head != verified
            }
            Self::VerifiedHeadUnpublished => issue
                .verified_head
                .is_some_and(|verified| !issue.in_heads(verified)),
            Self::RequiredChecksGreen => {
                checks_after(issue, input).all(|c| c == Some(CheckConclusion::Success))
            }
            Self::RequiredCheckFailed => checks_after(issue, input).any(|c| c.is_some_and(fails)),
            Self::AwaitingRequiredChecks => {
                issue.state == IssueState::Step(IssueStep::PullRequest)
                    && !issue.dispatch_open
                    && issue
                        .pull_request
                        .as_ref()
                        .is_some_and(|pr| !pr.head_pending)
                    && issue.pull_request_pass_completed
                    && Self::AtVerifiedHead.holds(issue, input)
                    && !Self::RequiredChecksGreen.holds(issue, input)
                    && !Self::RequiredCheckFailed.holds(issue, input)
            }
        }
    }
}

/// The conclusion of each required check in `checks` after the input: a check run at the
/// recorded head is applied over `checks` ([`after_run`]); any other input leaves `checks` as it
/// is.
fn checks_after<'a>(
    issue: &'a IssueView,
    input: &'a InputView,
) -> impl Iterator<Item = Option<CheckConclusion>> + 'a {
    let applies = issue
        .recorded_head()
        .is_some_and(|head| input.is_check_run_at(head));
    let run: &[Option<CheckConclusion>] = if applies { &input.run } else { &[] };
    after_run(&issue.checks, run)
}

/// Whether `head` names a head and it differs from `recorded`: the comparison of `new_head`,
/// written once, which I26 also makes against the pull request kept in `closed_pull_request`
/// ([`SelectorId::ReopensAtANewHead`](super::selectors::SelectorId::ReopensAtANewHead)).
#[must_use]
pub(crate) fn differs_from(head: Option<Head>, recorded: Option<Head>) -> bool {
    head.is_some_and(|h| recorded != Some(h))
}

/// The conclusions of `held`, one per required check, after a run that reports `run`: a check
/// the run does not report and a `cancelled` conclusion leave the entry unchanged (R38). The one
/// rule of a run over the conclusions of a head, which the guards, the selectors and the model of
/// `apply` read.
pub(crate) fn after_run<'a>(
    held: &'a [Option<CheckConclusion>],
    run: &'a [Option<CheckConclusion>],
) -> impl Iterator<Item = Option<CheckConclusion>> + 'a {
    held.iter().enumerate().map(move |(i, held)| {
        run.get(i)
            .copied()
            .flatten()
            .filter(|c| replaces(*c))
            .or(*held)
    })
}

/// R38: whether a required check of that conclusion has failed: `failure`, and `timed_out`, which
/// R38 treats as failed. The one reading of a failed required check, which the condition
/// `required_check_failed` and the failing checks of `attempt_failed` (I20) read.
#[must_use]
pub(crate) const fn fails(conclusion: CheckConclusion) -> bool {
    matches!(
        conclusion,
        CheckConclusion::Failure | CheckConclusion::TimedOut
    )
}

/// R38: whether a conclusion that a run reports replaces the conclusion held for its check; a
/// `cancelled` conclusion leaves it unchanged. The one predicate of the rule, which the view
/// ([`after_run`]) and the state (`Runs` of its checks) apply.
#[must_use]
pub(crate) const fn replaces(conclusion: CheckConclusion) -> bool {
    !matches!(conclusion, CheckConclusion::Cancelled)
}

#[cfg(test)]
mod tests {
    use wayloop_schemas::event::kinds::CheckConclusion as K;

    use super::after_run;

    #[test]
    fn a_run_replaces_only_the_conclusions_it_reports() {
        // R38: a check the run does not report and a `cancelled` conclusion keep the entry;
        // `failure` and `timed_out` replace it, as `success` does; an entry of the run beyond the
        // checks held is ignored, since the policy lists the checks.
        let held = [Some(K::Success), Some(K::Failure), None, Some(K::Success)];
        let run = [
            None,
            Some(K::Cancelled),
            Some(K::TimedOut),
            Some(K::Failure),
            Some(K::Success),
        ];
        let after: Vec<Option<K>> = after_run(&held, &run).collect();
        assert_eq!(
            after,
            [
                Some(K::Success),
                Some(K::Failure),
                Some(K::TimedOut),
                Some(K::Failure)
            ]
        );
        let none: Vec<Option<K>> = after_run(&held, &[]).collect();
        assert_eq!(none, held);
    }
}
