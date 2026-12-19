//! The payloads of the checklist kinds, whose schema SPEC-0003 owns (section Payloads), version
//! 1, and the rules of one checklist event (SPEC-0002, Checklists; #376, decided by the maintainer
//! on 2026-11-29).
//!
//! An item of the checklist of an issue is `{id, phase, kind}` with the target member of its kind
//! (#393, decided by the maintainer on 2026-11-30): `id` is `C<k>`, assigned by the engine from 1
//! in the order the items are declared, never reused; `phase` a value of [`CyclePhase`]; `kind`
//! the kind of the evidence it requires, and `check`, `path`, `test` or `requirement` its target.
//! It is defined by `checklist_items_defined`, checked by `checklist_item_checked`, confirmed by
//! `checklist_item_confirmed` and refuted by `checklist_item_refuted`. Each payload keeps the
//! rules of one event ([`Rules`]). The rules of SPEC-0003 R64 that compare an event with the
//! events before it for the same issue are decision logic, kept by the fold of the checklist in
//! `wayloop-core` (`ledger::checklist`, #393, decided by the maintainer on 2026-11-30).

use core::fmt;
use core::num::NonZeroU32;
use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::kinds::Citation;
use super::values::SortKey;
use super::{Rules, of_an_issue, one_member_of, refuse, rule};
use crate::contract::rules;
use crate::hash::CommitSha;
use crate::number::is_counter;
use crate::state::{CyclePhase, EvidenceKind};
use crate::value::{
    ActorId, ExecutorName, IssueNumber, ProjectPath, RequirementRef, Text, ToolName,
};
use crate::{Format, IssueStep, Reason};

/// The letter that starts the identifier of an item, `C<k>`: the one spelling of the prefix,
/// which the format checker of the core reads too.
pub const ITEM_PREFIX: &str = "C";

/// The identifier of an item of the checklist of an issue, `C<k>`: `C` and a number from 1 to
/// 4294967295 (the greatest `u32`) without a leading zero, assigned by the engine in the order the
/// items are declared, never reused (SPEC-0002 Q39). Its schema is a string in the format
/// `item-id`, which the interpreter checks with [`ItemId::accepts`] and the reason `syntax`, and
/// reading refuses any other form with the same reason (#393, decided by the maintainer on
/// 2026-11-30). Lists of identifiers are ordered by number, `C9` before `C10` (#393, decided by
/// the maintainer on 2026-11-30).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemId(NonZeroU32);

impl ItemId {
    /// The identifier of number `number`; `None` for 0.
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match NonZeroU32::new(number) {
            Some(number) => Some(Self(number)),
            None => None,
        }
    }

    /// The number of the identifier, from 1: the position of the item in the order the engine
    /// assigns them, which the fold of the checklist indexes by.
    #[must_use]
    pub const fn number(self) -> NonZeroU32 {
        self.0
    }

    /// The identifier `text` holds, `C` and a number from 1 to the greatest `u32` without a
    /// leading zero; `None` for any other text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix(ITEM_PREFIX).filter(|d| is_counter(d))?;
        digits.parse().ok().map(Self)
    }

    /// Whether `text` is the identifier of an item, the one rule of the format `item-id` that
    /// the format checker of the core reads, so that the format and the type accept the same
    /// texts, the bound of the number included.
    #[must_use]
    pub fn accepts(text: &str) -> bool {
        Self::parse(text).is_some()
    }
}

impl fmt::Display for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{ITEM_PREFIX}{}", self.0)
    }
}

impl Serialize for ItemId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// Why a text is not read as an [`ItemId`].
const NOT_AN_ITEM: &str =
    "the identifier of an item is C and a number from 1 to 4294967295 without a leading zero";

impl<'de> Deserialize<'de> for ItemId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = Cow::<'de, str>::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| refuse(Reason::Syntax, NOT_AN_ITEM))
    }
}

impl JsonSchema for ItemId {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "ItemId".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        rules::formatted(
            Format::ItemId,
            "The identifier of an item of the checklist of an issue, `C` and a number from 1 to \
             4294967295 without a leading zero, for example `C3`, assigned by the engine in the \
             order the items are declared (SPEC-0002 Q39).",
        )
    }
}

/// Identifiers of items are ordered by their number, the order in which the engine assigns
/// them.
impl SortKey for ItemId {
    type Key<'a> = NonZeroU32;

    fn sort_key(&self) -> NonZeroU32 {
        self.0
    }
}

/// The agent of an executor step, its executor and its holder (SPEC-0002 R49, R71, R81): the
/// verifier of a dispatch, or the agent that checked, confirmed or refuted an item.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
pub struct AgentIdentity {
    /// The executor of the agent.
    pub executor: ExecutorName,
    /// The holder of the agent.
    pub holder: ActorId,
}

/// The test a `test` item names: its file and its name (SPEC-0002, table Evidence kinds).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TestTarget {
    /// The file of the test, relative to the root of the project.
    pub file: ProjectPath,
    /// The name of the test, as its test runner names it.
    pub name: ToolName,
}

/// An item of the checklist of an issue, as `checklist_items_defined` defines it: its
/// identifier, its phase, the kind of the evidence it requires, and its target in the one member
/// of that kind, each member with one meaning and one form (SPEC-0002, Items and table Evidence
/// kinds; #393, decided by the maintainer on 2026-11-30). The members of the evidence are members
/// of the item, so that the target of a test, `{file, name}`, stays within the four levels of
/// objects of ADR 0009 C4. The schema requires the member of the kind; the type refuses every
/// other member with the reason `conflict`, a rule the subset cannot state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = item_rules)]
pub struct ChecklistItem {
    /// The identifier of the item, `C` and a number from 1 without a leading zero, assigned by
    /// the engine.
    pub id: ItemId,
    /// The cycle phase that holds the item.
    pub phase: CyclePhase,
    /// The kind of the evidence the item requires.
    pub kind: EvidenceKind,
    /// For `command`, the name of a check of `verify_checks` of the recorded policy, or for the
    /// phase `review` of `required_checks`, as the policy names it; required for `command`,
    /// absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<ToolName>,
    /// For `file`, the path of the project whose presence is the evidence; required for `file`,
    /// absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<ProjectPath>,
    /// For `test`, the test written first, its file and its name; required for `test`, absent
    /// otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<TestTarget>,
    /// For `requirement`, the requirement `<spec>/R<k>` or the acceptance criterion
    /// `<spec>/R<k>/AC<k>` that the item meets, of the requirements cited by the task; required
    /// for `requirement`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requirement: Option<RequirementRef>,
}

impl ChecklistItem {
    /// The name of the member that holds the target of an item of the kind `kind`.
    #[must_use]
    pub const fn target_member(kind: EvidenceKind) -> &'static str {
        match kind {
            EvidenceKind::Command => "check",
            EvidenceKind::File => "path",
            EvidenceKind::Test => "test",
            EvidenceKind::Requirement => "requirement",
        }
    }

    /// Whether the item gives the target member of the kind `kind`.
    const fn target_given(&self, kind: EvidenceKind) -> bool {
        match kind {
            EvidenceKind::Command => self.check.is_some(),
            EvidenceKind::File => self.path.is_some(),
            EvidenceKind::Test => self.test.is_some(),
            EvidenceKind::Requirement => self.requirement.is_some(),
        }
    }

    /// The rule of the target: the member of the kind of the item is given, and no other.
    fn check_target(&self) -> Result<(), &'static str> {
        one_member_of(
            &EvidenceKind::ALL,
            self.kind,
            |kind| self.target_given(kind),
            "an item gives the target member of its kind and no other",
        )
    }
}

/// The rules of an item the schema states: the target member of each kind is required with it.
fn item_rules(schema: &mut Schema) {
    let members = EvidenceKind::ALL.map(|kind| (kind.id(), ChecklistItem::target_member(kind)));
    rules::require_member_of_each(schema, "kind", &members);
}

/// `checklist_items_defined`: items of the checklist of the issue of the header, defined in the
/// order a result declared them or, for the phase `review`, derived by the engine (SPEC-0003
/// R64; SPEC-0002 R68; #376).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChecklistItemsDefined {
    /// The items, at least one, by their identifiers in order, each the next number of the one
    /// before it, the first the next free identifier of the issue.
    #[schemars(length(min = 1))]
    pub items: Vec<ChecklistItem>,
}

impl Rules for ChecklistItemsDefined {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        of_an_issue(issue)?;
        self.items
            .iter()
            .try_for_each(ChecklistItem::check_target)?;
        rule(
            self.items
                .windows(2)
                .all(|pair| matches!(pair, [a, b] if a.id.0.checked_add(1) == Some(b.id.0))),
            "the identifiers of a definition follow each other in order, C<k> then C<k+1>",
        )
    }
}

crate::contract_enum! {
    /// The form of the evidence of a check, `form`, which names the one member of the evidence
    /// that holds it (SPEC-0002, table Evidence kinds; SPEC-0003, Payloads,
    /// `checklist_item_checked`; ADR 0009 C4; #393, decided by the maintainer on 2026-11-30). It
    /// serialises as its identifier.
    pub enum EvidenceForm {
        /// The head the item was checked at, in `head_sha`: the evidence of a `command` or a
        /// `file` item.
        HeadSha = "head_sha",
        /// A commit of the branch at which the test exists and fails, before the code it tests,
        /// in `red_commit`: the evidence of a `test` item.
        RedCommit = "red_commit",
        /// The lines that meet the requirement, in `citations`: the evidence of a `requirement`
        /// item.
        Citations = "citations",
    }
}

impl EvidenceForm {
    /// The form of the evidence of an item of the kind `kind` (SPEC-0002, table Evidence kinds).
    #[must_use]
    pub const fn of(kind: EvidenceKind) -> Self {
        match kind {
            EvidenceKind::Command | EvidenceKind::File => Self::HeadSha,
            EvidenceKind::Test => Self::RedCommit,
            EvidenceKind::Requirement => Self::Citations,
        }
    }
}

/// The evidence given when an item is checked: its form and the one member of that form
/// (SPEC-0003, Payloads, `checklist_item_checked`). The schema requires the member of the form;
/// the type refuses every other member with the reason `conflict`, a rule the subset cannot
/// state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = evidence_rules)]
pub struct CheckEvidence {
    /// The form of the evidence, which names the member that holds it: `head_sha` for a
    /// `command` or a `file` item, `red_commit` for a `test` item, `citations` for a
    /// `requirement` item.
    pub form: EvidenceForm,
    /// For the form `head_sha`, the head the item was checked at; required for that form,
    /// absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_sha: Option<CommitSha>,
    /// For the form `red_commit`, a commit of the branch at which the test exists and fails,
    /// before the code it tests; required for that form, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub red_commit: Option<CommitSha>,
    /// For the form `citations`, the lines that meet the requirement, at least one, as a vote
    /// cites them, each with its `end_line` not before its `line`; required for that form,
    /// absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub citations: Option<Vec<Citation>>,
}

/// The rules of the evidence the schema states: the member of each form is required with it.
fn evidence_rules(schema: &mut Schema) {
    let members = EvidenceForm::ALL.map(|form| (form.id(), form.id()));
    rules::require_member_of_each(schema, "form", &members);
}

impl CheckEvidence {
    /// Whether the evidence is of the form that an item of the kind `kind` takes.
    #[must_use]
    pub fn fits(&self, kind: EvidenceKind) -> bool {
        self.form == EvidenceForm::of(kind)
    }

    /// Whether the evidence gives the member of the form `form`.
    const fn given(&self, form: EvidenceForm) -> bool {
        match form {
            EvidenceForm::HeadSha => self.head_sha.is_some(),
            EvidenceForm::RedCommit => self.red_commit.is_some(),
            EvidenceForm::Citations => self.citations.is_some(),
        }
    }

    /// The rules of the evidence: the member of its form and no other, and each citation with
    /// its last line not before its first.
    fn check(&self) -> Result<(), &'static str> {
        one_member_of(
            &EvidenceForm::ALL,
            self.form,
            |form| self.given(form),
            "the evidence of a check gives the member of its form and no other",
        )?;
        self.citations
            .iter()
            .flatten()
            .try_for_each(Citation::check)
    }
}

/// `checklist_item_checked`: one item checked with its evidence (SPEC-0003 R64; SPEC-0002 R69;
/// #376).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChecklistItemChecked {
    /// The item checked, `C<k>`.
    pub item: ItemId,
    /// The step that checked it; `build` for a derived `requirement` item of the phase
    /// `review`.
    pub step: IssueStep,
    /// The agent of that step, for a derived `requirement` item of the phase `review` the agent
    /// of the latest dispatch of `build`; absent only when the engine checks a derived `command`
    /// item of the phase `review`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<AgentIdentity>,
    /// The evidence, in the form of the kind of the item: `head_sha` for `command` and `file`,
    /// `red_commit` for `test`, `citations` for `requirement`.
    pub evidence: CheckEvidence,
}

impl Rules for ChecklistItemChecked {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        of_an_issue(issue)?;
        self.evidence.check()
    }
}

crate::contract_enum! {
    /// Who confirmed an item, `source` (SPEC-0003, Payloads, `checklist_item_confirmed`). It
    /// serialises as its identifier.
    pub enum ConfirmationSource {
        /// The engine, on a passing `verification_result`, at the tally of `review` or at
        /// `required_checks_green` (SPEC-0002 R70).
        Engine = "engine",
        /// A verifier of `review` that answered the item `confirmed` (SPEC-0002 R70).
        Agent = "agent",
    }
}

/// `checklist_item_confirmed`: one item confirmed by the engine or by another agent (SPEC-0003
/// R64; SPEC-0002 R70; #376).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = confirmed_rules)]
pub struct ChecklistItemConfirmed {
    /// The item confirmed, `C<k>`.
    pub item: ItemId,
    /// Who confirmed it.
    pub source: ConfirmationSource,
    /// The verifier that confirmed it; required when `source` is `agent`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<AgentIdentity>,
    /// The head of the `verification_result` or of the required checks that confirmed it, and
    /// for a confirmation at the tally of `review` the verified head of the issue,
    /// `verified_head`; required when `source` is `engine`, absent otherwise (#393, decided by
    /// the maintainer on 2026-11-30).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_sha: Option<CommitSha>,
}

impl ConfirmationSource {
    /// The member that names who confirmed, given for this source and for no other: the agent
    /// of an agent, the head of the engine.
    #[must_use]
    pub const fn member(self) -> &'static str {
        match self {
            Self::Engine => "head_sha",
            Self::Agent => "by",
        }
    }
}

/// The rules of `checklist_item_confirmed`: the member of each source is required with it.
fn confirmed_rules(schema: &mut Schema) {
    let members = ConfirmationSource::ALL.map(|source| (source.id(), source.member()));
    rules::require_member_of_each(schema, "source", &members);
}

impl ChecklistItemConfirmed {
    /// Whether the confirmation gives the member of the source `source`.
    const fn given(&self, source: ConfirmationSource) -> bool {
        match source {
            ConfirmationSource::Engine => self.head_sha.is_some(),
            ConfirmationSource::Agent => self.by.is_some(),
        }
    }
}

impl Rules for ChecklistItemConfirmed {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        of_an_issue(issue)?;
        one_member_of(
            &ConfirmationSource::ALL,
            self.source,
            |source| self.given(source),
            "a confirmation gives by for the source agent and head_sha for the source engine, \
             and no other",
        )
    }
}

/// The most characters of the reason of a refutation (SPEC-0003, Payloads).
pub const REFUTATION_REASON_MAX_CHARS: usize = 2_000;

/// `checklist_item_refuted`: one item refuted by another agent (SPEC-0003 R64; SPEC-0002 R71,
/// I52; #376). The item is not deleted: its check and its confirmations stay in the ledger, and
/// `apply` reopens it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChecklistItemRefuted {
    /// The item refuted, `C<k>`.
    pub item: ItemId,
    /// The agent that refuted it, other than the one that checked it, and for a confirmed item
    /// a verifier of `review`.
    pub by: AgentIdentity,
    /// Why, in controlled English, 1 to 2,000 characters.
    #[schemars(length(max = REFUTATION_REASON_MAX_CHARS))]
    pub reason: Text,
}

impl Rules for ChecklistItemRefuted {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        of_an_issue(issue)
    }
}
