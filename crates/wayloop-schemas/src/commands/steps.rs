//! The command `steps`, version 1 (SPEC-0004, section version and steps): the steps of the
//! issue cycle in their order.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::IssueStep;

/// The data of a result of `steps`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StepsData {
    /// Every step of the issue cycle, once, in the order of the cycle, from `claim` to `merge`.
    pub issue_steps: Vec<IssueStep>,
}
