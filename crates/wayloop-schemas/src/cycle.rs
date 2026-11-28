//! The vocabulary of the issue cycle that reaches a contract: the steps, which the hand-over of
//! SPEC-0001 records and the state machine of SPEC-0002 builds on. A contract type, so it lives
//! here (ADR 0030 G1); the decisions on the steps belong to `wayloop-core`, which re-exports it.

crate::contract_enum! {
    /// Step of the issue cycle, in order. The identifier of a step is its spelling in the
    /// contract: in the ledger, in hand-overs and in the JSON output of every channel, a
    /// `snake_case` value as every enum value of the contract (ADR 0009 C4, SPEC-0001), with one
    /// spelling everywhere. Other spellings, such as the kebab-case labels of a tracker, are
    /// produced by the adapters from it; the core never spells them.
    pub enum IssueStep {
        /// First checkout in progress: branch and worktree being prepared.
        Claim = "claim",
        /// The issue, story, specification and code are read again.
        Reanalysis = "reanalysis",
        /// A second agent looks for gaps; every objection ends in a ruling or a question.
        CounterReview = "counter_review",
        /// The checklist is generated from the specification and published.
        Checklist = "checklist",
        /// Tests where they pay, then the code.
        Build = "build",
        /// Deterministic checks decide.
        Verify = "verify",
        /// Verifiers by risk tier, one dispatch per lens, none of them the implementer or the
        /// counter-reviewer (R8, R11, R49).
        Review = "review",
        /// The pull request is opened or updated, then its required checks run.
        PullRequest = "pull_request",
        /// Approval state: the merge gate is pending, approved or waived; the merge is awaited.
        Merge = "merge",
    }
}

#[cfg(test)]
mod tests {
    use super::IssueStep;

    #[test]
    fn the_steps_are_listed_in_the_order_of_the_cycle() {
        // The spelling of every value is checked by the generator for every contract enum, and
        // a repeated one is refused at compile time by the macro of the enum.
        assert!(IssueStep::ALL.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(IssueStep::ALL.first(), Some(&IssueStep::Claim));
        assert_eq!(IssueStep::ALL.last(), Some(&IssueStep::Merge));
    }
}
