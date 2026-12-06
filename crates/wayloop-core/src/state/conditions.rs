//! The named conditions of SPEC-0002, section Named conditions: each defined once, cited by its
//! name, never restated by a row (R55). The predicate of each, on the view of one issue, comes
//! with task T15; here each condition holds the places that cite it outside the transition
//! table. The rows that cite it are those whose [`conditions`](super::transitions::Transition)
//! name it, and the codes that cite it are those of the guards and rules whose
//! [`condition`](super::guards::GuardId::condition) it is.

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
