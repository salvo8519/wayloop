//! The results of the steps that the runtime hands to the engine, in the area `results` of the
//! contracts (SPEC-0002, Inputs, `step_result`): the members of the output of an executor that a
//! step requires, read by the engine after the schema of the step, so closed. A result without
//! a member its step requires is rejected with `result_schema` (SPEC-0002 R23). The schemas of
//! the other steps come with SPEC-0008; this module holds the one the slice needs.

use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Serialize};

use crate::contract::{PULL_REQUEST_RESULT, rules};
use crate::hash::CommitSha;
use crate::value::{PullRequestNumber, SchemaVersion};

/// The result of the step `pull_request` (SPEC-0002, Inputs, `step_result`; I44), as the runtime
/// hands it to the engine with the outcome `completed`: the pull request of the issue and the
/// head of its branch on the tracker after the step, the head it pushed or, when it pushed
/// nothing, the head already there. The head is required, so a result without it is refused
/// with `result_schema` (decided by the maintainer on 2026-11-28, final check 5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = pull_request_result_rules)]
pub struct PullRequestResult {
    /// Version of the schema of the result the document was written against.
    pub schema_version: SchemaVersion,
    /// The number of the pull request of the issue.
    pub number: PullRequestNumber,
    /// The head of the branch of the issue on the tracker after the step.
    pub head_sha: CommitSha,
}

/// The rules of the result of `pull_request` the derive does not write: its `schema_version`.
fn pull_request_result_rules(schema: &mut Schema) {
    rules::version(schema, &PULL_REQUEST_RESULT);
}

#[cfg(test)]
mod tests {
    use super::PullRequestResult;
    use crate::contract::{Direction, schema_for};

    #[test]
    fn the_head_of_the_result_of_pull_request_is_required() {
        let schema = schema_for::<PullRequestResult>(Direction::Input).unwrap();
        assert_eq!(
            schema["required"],
            serde_json::json!(["schema_version", "number", "head_sha"])
        );
        assert_eq!(schema["properties"]["head_sha"]["format"], "commit-sha");
        assert_eq!(schema["properties"]["schema_version"]["const"], 1);
    }
}
