//! The command `steps` (SPEC-0004, section version and steps): the steps of the issue cycle,
//! in their order.

use wayloop_schemas::commands::StepsData;

use crate::IssueStep;

/// The data of `steps`: every step of the issue cycle, in order.
pub(super) fn data() -> StepsData {
    StepsData {
        issue_steps: IssueStep::ALL.to_vec(),
    }
}
