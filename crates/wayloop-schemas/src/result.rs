//! The results of the steps that the runtime hands to the engine, in the area `results` of the
//! contracts (SPEC-0002, Inputs, `step_result` and `verification_result`): the members of the
//! output of an executor that a step requires, read by the engine after the schema of the step,
//! so closed. A result without a member its step requires is rejected with `result_schema`
//! (SPEC-0002 R23).
//!
//! The result of each executor step holds the step report, [`StepReport`], flattened at its root
//! (SPEC-0002, Events, the frame of a result; #426, decided by the maintainer on 2026-12-21,
//! Q73): its context, its rulings, its checklist part and its question. `reanalysis`,
//! `checklist`, `build` and `review` hold the report only, one type, [`StepResult`], under the
//! contract of each step; `counter_review` adds its objections ([`CounterReviewResult`]);
//! `verify` reports facts ([`VerifyResult`]). The members that SPEC-0008 adds to a step come by
//! an amendment of version 1 while no release holds it. Reading a result calls [`Rules::check`]
//! after its members are read, as reading an event does, so that a rule the schema cannot state
//! is refused with the reason `conflict` ([`read_result`]).

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;

use crate::Reason;
use crate::artifact::{RULINGS_MAX, Ruling};
use crate::contract::{
    BUILD_RESULT, COUNTER_REVIEW_RESULT, PULL_REQUEST_RESULT, VERIFY_RESULT, rules,
};
use crate::event::checklist::{DeclaredItem, ISSUE_ITEMS_MAX, ItemId, ItemMark};
use crate::event::kinds::CheckRun;
use crate::event::machine::{FIRST_ERROR_MAX_CHARS, Question};
use crate::event::values::{SortKey, SortedSet};
use crate::event::{Rules, refuse, rule};
use crate::hash::{CommitSha, DispatchRef};
use crate::state::{EvidenceKind, QuestionCategory};
use crate::value::{IssueNumber, PullRequestNumber, SchemaVersion, Text};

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

/// `document` read into the result type `T`, whose rules are then checked: the one way the
/// engine reads a result, which refuses a rule the schema cannot state with the reason
/// `conflict`, as reading an event does (ADR 0030 G1, as amended on 2026-11-28).
///
/// # Errors
///
/// The error of `serde_json` when `document` is not a value of `T` or breaks a rule of `T`.
pub fn read_result<T: DeserializeOwned + Rules>(document: &Value) -> Result<T, serde_json::Error> {
    let result = T::deserialize(document)?;
    result
        .check(None)
        .map_err(|why| refuse(Reason::Conflict, why))?;
    Ok(result)
}

/// `document` read as a result of type `T` and written again, the round trip of a result
/// contract (ADR 0030 G1).
///
/// # Errors
///
/// As [`read_result`].
pub fn reread_result<T: Serialize + DeserializeOwned + Rules>(
    document: &Value,
) -> Result<Value, serde_json::Error> {
    serde_json::to_value(read_result::<T>(document)?)
}

/// A question that an agent raises in the result of an executor step (SPEC-0002 R95; #426,
/// decided by the maintainer on 2026-12-21, Q65): a question of a gate, `{category, text,
/// options, recommendation, redo_turns}`, of a category that an agent raises
/// ([`QuestionCategory::raised_by_agent`]). Its schema lists only those categories, so that a
/// category of the engine is refused with `result_schema` and the reason `enum`, and has no
/// `lane` and no `paths`, which only the engine writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AgentQuestion(pub Question);

impl AgentQuestion {
    /// The rules of the question: those of a question of a gate, and a category that an agent
    /// raises.
    fn check(&self) -> Result<(), &'static str> {
        self.0.check()?;
        rule(
            self.0.category.raised_by_agent(),
            "an agent raises a question of a category of the table Questions raised by an agent",
        )
    }
}

impl JsonSchema for AgentQuestion {
    fn schema_name() -> Cow<'static, str> {
        "AgentQuestion".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = Question::json_schema(generator);
        let category = values_of::<QuestionCategory>(
            generator,
            |id| QuestionCategory::from_id(id).is_some_and(QuestionCategory::raised_by_agent),
            "The category of the question, one that an agent raises (SPEC-0002, table Questions).",
        );
        if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
            properties.insert("category".to_owned(), category.to_value());
            for member in ENGINE_MEMBERS {
                properties.remove(member);
            }
        }
        // The rule that requires the members of the engine for its category no longer applies.
        if let Some(all) = schema.get_mut("allOf").and_then(Value::as_array_mut) {
            all.retain(|condition| {
                condition
                    .get("then")
                    .and_then(|then| then.get("required"))
                    .and_then(Value::as_array)
                    .is_none_or(|required| {
                        !required
                            .iter()
                            .any(|m| ENGINE_MEMBERS.iter().any(|e| m == e))
                    })
            });
        }
        schema.insert(
            "description".to_owned(),
            "A question that an agent raises in the result of an executor step (SPEC-0002 R95)."
                .into(),
        );
        schema
    }
}

/// The schema of the enum `E` with only the values whose identifier `keep` accepts, each with
/// its meaning, and the description `description`: the one form of a contract that admits a
/// part of an enum of the contracts.
fn values_of<E: JsonSchema>(
    generator: &mut SchemaGenerator,
    keep: impl Fn(&str) -> bool,
    description: &str,
) -> Schema {
    let mut schema = E::json_schema(generator);
    if let Some(values) = schema.get_mut("oneOf").and_then(Value::as_array_mut) {
        values.retain(|value| {
            value
                .get("const")
                .and_then(Value::as_str)
                .is_some_and(&keep)
        });
    }
    schema.insert("description".to_owned(), description.into());
    schema
}

/// The schema of the kind of an entry of a verification: `file` or `test`.
fn verified_kind(generator: &mut SchemaGenerator) -> Schema {
    values_of::<EvidenceKind>(
        generator,
        |id| EvidenceKind::from_id(id).is_some_and(|kind| VERIFIED_KINDS.contains(&kind)),
        "The kind of the item, `file` or `test`, which names the members of its facts.",
    )
}

/// The members of a question that only the engine writes, for the category `lane_overlap`.
const ENGINE_MEMBERS: [&str; 2] = ["lane", "paths"];

/// The members of the result of every executor step (SPEC-0002 R92 to R95; #426, decided by the
/// maintainer on 2026-12-21, Q73), flattened at the root of the contract of each step, so that
/// the checklist part keeps the four levels of objects of ADR 0009 C4.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StepReport {
    /// The dispatch that the runtime gave to the new context of the agent and that the agent
    /// wrote back, by the hash of its `step_started` event; the engine rejects a result whose
    /// context is not the dispatch it answers with `context_not_fresh` (R84, R93).
    pub context: DispatchRef,
    /// The rulings of the result, at most 64, in the order the engine records them; `[]` when
    /// none (R80, R94).
    #[schemars(length(max = RULINGS_MAX))]
    pub rulings: Vec<Ruling>,
    /// The items the result declares, without identifiers, in the order the engine numbers
    /// them, at most 1,024; `[]` when none (R92).
    #[schemars(length(max = ISSUE_ITEMS_MAX))]
    pub declared: Vec<DeclaredItem>,
    /// The acts of the result on items already defined, sorted by the number of their items,
    /// each item once, at most 1,024; `[]` when none (R92).
    #[schemars(length(max = ISSUE_ITEMS_MAX))]
    pub marks: SortedSet<ItemMark>,
    /// The question the result raises; required with the outcome `question_raised` and refused
    /// with any other, which the frame of the result carries (R95).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<AgentQuestion>,
}

impl StepReport {
    /// The rules of the report: those of each declared item, each mark and the question.
    fn check(&self) -> Result<(), &'static str> {
        self.declared.iter().try_for_each(DeclaredItem::check)?;
        self.marks.items().iter().try_for_each(ItemMark::check)?;
        self.question.as_ref().map_or(Ok(()), AgentQuestion::check)
    }
}

/// The result of the step `reanalysis`, `checklist`, `build` or `review`, one type under the
/// contract of each step, at one version (SPEC-0002 R92 to R95; #426, decided by the maintainer
/// on 2026-12-21, Q73): the step report at its root. The votes of `review` come with SPEC-0008
/// and SPEC-0003.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = step_result_rules)]
pub struct StepResult {
    /// Version of the schema of the result the document was written against.
    pub schema_version: SchemaVersion,
    /// The members of every executor step.
    #[serde(flatten)]
    pub report: StepReport,
}

impl Rules for StepResult {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        self.report.check()
    }
}

/// The rules of a step result the derive does not write: its `schema_version`, the version of
/// the four contracts of the type.
fn step_result_rules(schema: &mut Schema) {
    rules::version(schema, &BUILD_RESULT);
}

/// An objection of `counter_review` and the ruling that settles it, inside it, so that no two
/// lists are aligned by position (SPEC-0002 R24, R94; ADR 0009 C4; #426, decided by the
/// maintainer on 2026-12-21, Q63).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Objection {
    /// The objection.
    pub text: Text,
    /// The ruling that settles it; absent only when the result raises a question, which stands
    /// for every objection left without a ruling (R24).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ruling: Option<Ruling>,
}

/// The result of the step `counter_review` (SPEC-0002 R24, R94): the step report and the
/// objections, at most 64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = counter_review_result_rules)]
pub struct CounterReviewResult {
    /// Version of the schema of the result the document was written against.
    pub schema_version: SchemaVersion,
    /// The members of every executor step.
    #[serde(flatten)]
    pub report: StepReport,
    /// The objections the review found, each with its ruling, at most 64; `[]` when none.
    #[schemars(length(max = RULINGS_MAX))]
    pub objections: Vec<Objection>,
}

impl Rules for CounterReviewResult {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        self.report.check()
    }
}

/// The rules of the result of `counter_review` the derive does not write: its
/// `schema_version`.
fn counter_review_result_rules(schema: &mut Schema) {
    rules::version(schema, &COUNTER_REVIEW_RESULT);
}

crate::contract_enum! {
    /// How a test ran at one commit, `test_outcome` (SPEC-0002 R96; #426, decided by the
    /// maintainer on 2026-12-21, Q69). It serialises as its identifier.
    pub enum TestOutcome {
        /// The test ran and passed.
        Passed = "passed",
        /// The test ran and failed, or its target failed to build: a red commit that does not
        /// compile counts as failed.
        Failed = "failed",
        /// The file of the test is absent at that commit, or the runner selected no test of that
        /// name, so that a runner that passes when a filter selects nothing is not read as a
        /// pass.
        NotFound = "not_found",
    }
}

/// The kinds of the items that `verify` reports, `file` and `test`; a `command` item is read
/// from its check (R96, Q70).
const VERIFIED_KINDS: [EvidenceKind; 2] = [EvidenceKind::File, EvidenceKind::Test];

/// The members of a `test` entry of a verification.
const TEST_FACTS: [&str; 4] = [
    "red_commit_ancestor_of_head",
    "red_commit_ancestor_of_base",
    "at_red_commit",
    "at_head",
];

/// The facts that `verify` reports for one item of `items_due` of its dispatch (SPEC-0002 R96;
/// #426, decided by the maintainer on 2026-12-21, Q66): facts only, whose outcome the engine
/// decides. The schema lists the kinds `file` and `test` only and requires the members of each;
/// the type refuses the members of the other kind with the reason `conflict`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = verified_item_rules)]
pub struct VerifiedItem {
    /// The item, `C<k>`.
    pub item: ItemId,
    /// The kind of the item, `file` or `test`, which names the members of its facts.
    #[schemars(schema_with = "verified_kind")]
    pub kind: EvidenceKind,
    /// For `file`, whether the path exists at the head verified; required for `file`, absent
    /// otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub present: Option<bool>,
    /// For `test`, whether the `red_commit` of its check is an ancestor of the head verified;
    /// false when the commit is unknown; required for `test`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub red_commit_ancestor_of_head: Option<bool>,
    /// For `test`, whether the `red_commit` of its check is an ancestor of the base of the
    /// branch, its merge base with the default branch; required for `test`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub red_commit_ancestor_of_base: Option<bool>,
    /// For `test`, how the test ran at its `red_commit`; required for `test`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_red_commit: Option<TestOutcome>,
    /// For `test`, how the test ran at the head verified; required for `test`, absent
    /// otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_head: Option<TestOutcome>,
}

/// The rules of an entry of a verification the schema states: the kinds it reports, and the
/// members of each.
fn verified_item_rules(schema: &mut Schema) {
    rules::require_if_equals(schema, "kind", EvidenceKind::File.id(), &["present"]);
    rules::require_if_equals(schema, "kind", EvidenceKind::Test.id(), &TEST_FACTS);
}

impl VerifiedItem {
    /// The rules of the entry: a kind that `verify` reports, and the members of its kind and no
    /// other.
    fn check(&self) -> Result<(), &'static str> {
        let test = self.kind == EvidenceKind::Test;
        let facts = [
            self.red_commit_ancestor_of_head.is_some(),
            self.red_commit_ancestor_of_base.is_some(),
            self.at_red_commit.is_some(),
            self.at_head.is_some(),
        ];
        rule(
            VERIFIED_KINDS.contains(&self.kind)
                && self.present.is_some() != test
                && facts.iter().all(|given| *given == test),
            "an entry of a verification is of the kind file, with present, or test, with its \
             four facts, and gives no member of the other kind",
        )
    }
}

/// The entries of a verification are ordered by the number of their items.
impl SortKey for VerifiedItem {
    type Key<'a> = core::num::NonZeroU32;

    fn sort_key(&self) -> core::num::NonZeroU32 {
        self.item.number()
    }
}

/// The result of the step `verify`, `verification_result` (SPEC-0002, Inputs; R96; #426,
/// decided by the maintainer on 2026-12-21, Q66 to Q70): the head it verified, the conclusion
/// of each check of its dispatch and the facts of each item of `items_due` of its dispatch. The
/// runtime reports facts and decides none; the engine decides every outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = verify_result_rules)]
pub struct VerifyResult {
    /// Version of the schema of the result the document was written against.
    pub schema_version: SchemaVersion,
    /// The head the runtime verified.
    pub head_sha: CommitSha,
    /// The conclusion of each check of `checks` of the dispatch, sorted by name, each once.
    pub checks: SortedSet<CheckRun>,
    /// The facts of each item of `items_due` of the dispatch, sorted by the number of their
    /// items, each once, at most 1,024.
    #[schemars(length(max = ISSUE_ITEMS_MAX))]
    pub items: SortedSet<VerifiedItem>,
    /// The first error of the failure, as the runtime saw it, which the engine writes into the
    /// `first_error` of the note of `attempt_failed`; absent when nothing failed or the runtime
    /// gives none, at most 1,000 characters (Q75).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = FIRST_ERROR_MAX_CHARS))]
    pub first_error: Option<Text>,
}

impl Rules for VerifyResult {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        self.items.items().iter().try_for_each(VerifiedItem::check)
    }
}

/// The rules of the result of `verify` the derive does not write: its `schema_version`.
fn verify_result_rules(schema: &mut Schema) {
    rules::version(schema, &VERIFY_RESULT);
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
