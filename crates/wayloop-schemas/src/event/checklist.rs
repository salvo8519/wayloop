//! The payloads of the checklist kinds, whose schema SPEC-0003 owns (section Payloads), version
//! 1, and the rules of SPEC-0003 R64 that hold across the checklist events of one issue
//! (SPEC-0002, Checklists; #376, decided by the maintainer on 2026-11-29).
//!
//! An item of the checklist of an issue is `{id, phase, evidence}`: `id` is `C<k>`, assigned by
//! the engine from 1 in the order the items are declared, never reused; `phase` a value of
//! [`CyclePhase`]; `evidence` the kind of the evidence it requires and its target. It is
//! defined by `checklist_items_defined`, checked by `checklist_item_checked`, confirmed by
//! `checklist_item_confirmed` and refuted by `checklist_item_refuted`. Each payload keeps the
//! rules of one event ([`Rules`]); the rules that compare an event with the events before it
//! for the same issue are kept by [`Checklist`], the fold of the checklist of one issue, which
//! the loader of the ledger calls in the order of the events and whose refusals it reports, as
//! those of [`Rules`], with the code `event_schema` and the reason `conflict`.

use core::fmt;
use core::num::NonZeroU32;
use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::kinds::Citation;
use super::values::SortKey;
use super::{Rules, refuse, rule};
use crate::contract::rules;
use crate::hash::CommitSha;
use crate::number::is_counter;
use crate::state::{CyclePhase, EvidenceKind};
use crate::value::{ActorId, CoverageUnit, ExecutorName, IssueNumber, ProjectPath, Text, ToolName};
use crate::{Format, IssueStep, Reason};

/// The letter that starts the identifier of an item, `C<k>`.
const ITEM_PREFIX: char = 'C';

/// The identifier of an item of the checklist of an issue, `C<k>`: `C` and a number from 1
/// without a leading zero, assigned by the engine in the order the items are declared, never
/// reused (SPEC-0002 Q39). Its schema is a string in the format `item-id`, which the interpreter
/// checks with the reason `syntax`, and reading refuses any other form with the same reason
/// (#393, decided by the maintainer on 2026-11-30). Lists of identifiers are ordered by number,
/// `C9` before `C10` (#393, decided by the maintainer on 2026-11-30).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemId(NonZeroU32);

impl ItemId {
    /// The identifier of number `number`.
    #[must_use]
    pub const fn new(number: NonZeroU32) -> Self {
        Self(number)
    }

    /// The identifier of number `number`; `None` for 0.
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match NonZeroU32::new(number) {
            Some(number) => Some(Self(number)),
            None => None,
        }
    }

    /// The number of the identifier, from 1.
    #[must_use]
    pub const fn number(self) -> NonZeroU32 {
        self.0
    }

    /// The identifier `text` holds, `C` and a number from 1 without a leading zero; `None` for
    /// any other text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix(ITEM_PREFIX).filter(|d| is_counter(d))?;
        digits.parse().ok().map(Self)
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
    "the identifier of an item is C and a number from 1 without a leading zero";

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
            "The identifier of an item of the checklist of an issue, `C` and a number from 1 \
             without a leading zero, for example `C3`, assigned by the engine in the order the \
             items are declared (SPEC-0002 Q39).",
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentIdentity {
    /// The executor of the agent.
    pub executor: ExecutorName,
    /// The holder of the agent.
    pub holder: ActorId,
}

/// The test a `test` item names: its file and its name (SPEC-0002, table Evidence kinds).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TestTarget {
    /// The file of the test, relative to the root of the project.
    pub file: ProjectPath,
    /// The name of the test, as its test runner names it.
    pub name: ToolName,
}

/// What an item requires evidence of, in the form of its kind (SPEC-0002, table Evidence
/// kinds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// For `command`, the name of a check of `verify_checks`, or for the phase `review` of
    /// `required_checks`.
    Check(ToolName),
    /// For `file`, a path of the project.
    Path(ProjectPath),
    /// For `test`, the file and the name of a test.
    Test(TestTarget),
    /// For `requirement`, a requirement `<spec>/R<k>` or a coverage unit `<spec>/R<k>/AC<k>`
    /// cited by the task, in the form [`CoverageUnit::accepts_requirement`] or
    /// [`CoverageUnit::accepts`] reads.
    Requirement(Text),
}

/// The evidence an item requires: its kind and its target, in the form of the kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemEvidence {
    /// The kind of the evidence.
    pub kind: EvidenceKind,
    /// The target, in the form of the kind.
    pub target: Target,
}

/// The evidence of an item, as written: its schema, and the form it is read from. The subset of
/// the interpreter has no alternative of types, so the schema of `target` names no type: a text
/// is checked by the format `item-target`, an object as the `{file, name}` of a test, each by
/// the interpreter; the type reads it in the form of the kind, refusing another with the reason
/// `syntax` (#393, decided by the maintainer on 2026-11-30).
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ItemEvidence")]
struct EvidenceForm {
    /// The kind of the evidence the item requires.
    kind: EvidenceKind,
    /// The target, in the form of `kind`: for `command`, the name of a check, a string; for
    /// `file`, a path of the project, a string; for `test`, `{file, name}`, the file of the test
    /// relative to the root of the project and its name; for `requirement`, a requirement
    /// `<spec>/R<k>` or a coverage unit `<spec>/R<k>/AC<k>`, a string (SPEC-0002, table Evidence
    /// kinds). A string is in the format `item-target`, the spelling of a project path; the form
    /// of the kind is checked when the event is read.
    #[schemars(schema_with = "target_schema")]
    target: serde_json::Value,
}

/// The schema of the target of an item: no type, since the subset has no alternative of types;
/// a string in the format `item-target`, or an object with the members of [`TestTarget`]. The
/// format applies to strings only and the members to objects only, in the interpreter and in
/// JSON Schema.
fn target_schema(generator: &mut SchemaGenerator) -> Schema {
    // The description is the doc comment of the member, which the derive writes over this one.
    let mut schema = rules::formatted(Format::ItemTarget, "The target of an item.");
    schema.remove("type");
    let test = TestTarget::json_schema(generator);
    for member in ["properties", "required"] {
        if let Some(value) = test.get(member) {
            schema.insert(member.to_owned(), value.clone());
        }
    }
    schema
}

/// Why a target is not read in the form of its kind.
const TARGET_FORM: &str = "the target of an item has the form of its kind: the name of a \
    check, a project path, {file, name} of a test, or a requirement <spec>/R<k> or a coverage \
    unit <spec>/R<k>/AC<k>";

impl ItemEvidence {
    /// The evidence of the kind `kind` whose target is `target`, read in the form of the kind;
    /// `None` when the target has another form. The paths and the requirements are checked with
    /// the rules of their formats, shared with the interpreter.
    fn read(kind: EvidenceKind, target: serde_json::Value) -> Option<Self> {
        let target = match kind {
            EvidenceKind::Command => Target::Check(serde_json::from_value(target).ok()?),
            EvidenceKind::File => Target::Path(
                serde_json::from_value::<ProjectPath>(target)
                    .ok()
                    .filter(|path| ProjectPath::accepts(path.as_str()))?,
            ),
            EvidenceKind::Test => Target::Test(
                serde_json::from_value::<TestTarget>(target)
                    .ok()
                    .filter(|test| ProjectPath::accepts(test.file.as_str()))?,
            ),
            EvidenceKind::Requirement => {
                Target::Requirement(serde_json::from_value::<Text>(target).ok().filter(|text| {
                    CoverageUnit::accepts_requirement(text.as_str())
                        || CoverageUnit::accepts(text.as_str())
                })?)
            }
        };
        Some(Self { kind, target })
    }

    /// The target as it is written.
    fn written_target(&self) -> serde_json::Value {
        // Each form serialises to JSON: a text, or an object of two texts.
        let written = match &self.target {
            Target::Check(name) => serde_json::to_value(name),
            Target::Path(path) => serde_json::to_value(path),
            Target::Test(test) => serde_json::to_value(test),
            Target::Requirement(requirement) => serde_json::to_value(requirement),
        };
        written.unwrap_or(serde_json::Value::Null)
    }
}

impl Serialize for ItemEvidence {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        EvidenceForm {
            kind: self.kind,
            target: self.written_target(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ItemEvidence {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let EvidenceForm { kind, target } = EvidenceForm::deserialize(deserializer)?;
        Self::read(kind, target).ok_or_else(|| refuse(Reason::Syntax, TARGET_FORM))
    }
}

impl JsonSchema for ItemEvidence {
    fn schema_name() -> Cow<'static, str> {
        EvidenceForm::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        EvidenceForm::json_schema(generator)
    }
}

/// An item of the checklist of an issue, as `checklist_items_defined` defines it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChecklistItem {
    /// The identifier of the item, `C` and a number from 1 without a leading zero, assigned by
    /// the engine.
    pub id: ItemId,
    /// The cycle phase that holds the item.
    pub phase: CyclePhase,
    /// The evidence the item requires.
    pub evidence: ItemEvidence,
}

/// `checklist_items_defined`: items of the checklist of the issue of the header, defined in the
/// order a result declared them or, for the phase `review`, derived by the engine (SPEC-0003
/// R64; SPEC-0002 R68; #376).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChecklistItemsDefined {
    /// The items, by their identifiers in order, each the next number of the one before it,
    /// the first the next free identifier of the issue.
    pub items: Vec<ChecklistItem>,
}

/// The rule of every checklist event: the header names its issue.
fn of_an_issue(issue: Option<IssueNumber>) -> Result<(), &'static str> {
    rule(
        issue.is_some(),
        "a checklist event is about the issue of the header, which is given",
    )
}

impl Rules for ChecklistItemsDefined {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        of_an_issue(issue)?;
        rule(
            self.items
                .windows(2)
                .all(|pair| matches!(pair, [a, b] if a.id.0.checked_add(1) == Some(b.id.0))),
            "the identifiers of a definition follow each other in order, C<k> then C<k+1>",
        )
    }
}

/// The evidence given when an item is checked, one of three forms (SPEC-0003, Payloads,
/// `checklist_item_checked`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CheckEvidence {
    /// For a `command` or a `file` item, the head it was checked at; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_sha: Option<CommitSha>,
    /// For a `test` item, a commit of the branch at which the test exists and fails, before the
    /// code it tests; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub red_commit: Option<CommitSha>,
    /// For a `requirement` item, the lines that meet it, at least one, as a vote cites them;
    /// absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub citations: Option<Vec<Citation>>,
}

impl CheckEvidence {
    /// Whether the evidence is of a form that an item of the kind `kind` takes.
    #[must_use]
    pub const fn fits(&self, kind: EvidenceKind) -> bool {
        match kind {
            EvidenceKind::Command | EvidenceKind::File => self.head_sha.is_some(),
            EvidenceKind::Test => self.red_commit.is_some(),
            EvidenceKind::Requirement => self.citations.is_some(),
        }
    }

    /// The rules of the evidence: exactly one form, and each citation with its last line not
    /// before its first.
    fn check(&self) -> Result<(), &'static str> {
        let forms = [
            self.head_sha.is_some(),
            self.red_commit.is_some(),
            self.citations.is_some(),
        ];
        rule(
            forms.into_iter().filter(|given| *given).count() == 1,
            "the evidence of a check is one of head_sha, red_commit and citations",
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
    /// The evidence, in the form of the kind of the item.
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
    /// The head of the `verification_result` or of the required checks that confirmed it;
    /// required when `source` is `engine`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_sha: Option<CommitSha>,
}

/// The rules of `checklist_item_confirmed`: the agent of an agent, the head of the engine.
fn confirmed_rules(schema: &mut Schema) {
    rules::require_if_equals(schema, "source", ConfirmationSource::Agent.id(), &["by"]);
    rules::require_if_equals(
        schema,
        "source",
        ConfirmationSource::Engine.id(),
        &["head_sha"],
    );
}

impl Rules for ChecklistItemConfirmed {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        of_an_issue(issue)?;
        let agent = self.source == ConfirmationSource::Agent;
        rule(
            self.by.is_none() || agent,
            "by is given only when source is agent",
        )?;
        rule(
            self.head_sha.is_none() || !agent,
            "head_sha is given only when source is engine",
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

/// The state of one item in the fold of a checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ItemState {
    /// The phase of the item.
    phase: CyclePhase,
    /// The kind of its evidence.
    kind: EvidenceKind,
    /// Checked in the current pass.
    checked: bool,
    /// Confirmed in the current pass.
    confirmed: bool,
    /// Dropped under SPEC-0002 R87: never checked, confirmed, refuted or reopened again.
    dropped: bool,
}

/// The checklist of one issue as its events define it, and the rules of SPEC-0003 R64 that
/// compare an event with the events before it (#376, decided by the maintainer on 2026-11-29).
/// The loader of the ledger applies the checklist events of the issue in order and reports a
/// refusal with the code `event_schema` and the reason `conflict`. The current pass ends where
/// the engine reopens items, which no checklist event records: `apply` calls
/// [`reopen`](Self::reopen) and [`unconfirm`](Self::unconfirm) at the returns of SPEC-0002
/// (section Checklists, Later passes; R71) and [`drop_item`](Self::drop_item) under R87, so that
/// no rule here decides when a pass ends. Each lookup is by the number of the identifier, so
/// the work is linear in the events.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Checklist {
    /// The items by number: the item `C<k>` at index `k - 1`.
    items: Vec<ItemState>,
}

impl Checklist {
    /// The next free identifier of the issue.
    #[must_use]
    pub fn next_id(&self) -> ItemId {
        let defined = u32::try_from(self.items.len()).unwrap_or(u32::MAX);
        ItemId(NonZeroU32::MIN.saturating_add(defined))
    }

    /// The state of the item `id`, when it is defined.
    fn item(&mut self, id: ItemId) -> Option<&mut ItemState> {
        let index = usize::try_from(id.0.get() - 1).ok()?;
        self.items.get_mut(index)
    }

    /// The state of the item `id` when it is defined and not dropped.
    fn live(&mut self, id: ItemId) -> Result<&mut ItemState, &'static str> {
        let item = self
            .item(id)
            .ok_or("an item is checked, confirmed or refuted only once it is defined")?;
        if item.dropped {
            return Err("an item dropped under SPEC-0002 R87 is not checked, confirmed or refuted");
        }
        Ok(item)
    }

    /// Applies a definition: its first identifier is the next free one of the issue.
    ///
    /// # Errors
    ///
    /// The rule of R64 it breaks: an identifier already defined, or other than the next free.
    pub fn define(&mut self, event: &ChecklistItemsDefined) -> Result<(), &'static str> {
        for item in &event.items {
            rule(
                item.id == self.next_id(),
                "an item is defined once, with the next free identifier of the issue",
            )?;
            self.items.push(ItemState {
                phase: item.phase,
                kind: item.evidence.kind,
                checked: false,
                confirmed: false,
                dropped: false,
            });
        }
        Ok(())
    }

    /// Applies a check: the item is defined, its evidence has the form of its kind, and only a
    /// derived `command` item of the phase `review` is checked without an agent.
    ///
    /// # Errors
    ///
    /// The rule of R64 it breaks.
    pub fn check(&mut self, event: &ChecklistItemChecked) -> Result<(), &'static str> {
        let item = self.live(event.item)?;
        rule(
            event.evidence.fits(item.kind),
            "the evidence of a check has the form of the kind of the item",
        )?;
        rule(
            event.by.is_some()
                || (item.kind == EvidenceKind::Command && item.phase == CyclePhase::Review),
            "only a command item of the phase review is checked without an agent",
        )?;
        item.checked = true;
        Ok(())
    }

    /// Applies a confirmation: the item is checked in the current pass.
    ///
    /// # Errors
    ///
    /// The rule of R64 it breaks.
    pub fn confirm(&mut self, event: &ChecklistItemConfirmed) -> Result<(), &'static str> {
        let item = self.live(event.item)?;
        rule(
            item.checked,
            "an item is confirmed only once it is checked in the current pass",
        )?;
        item.confirmed = true;
        Ok(())
    }

    /// Applies a refutation: the item is checked or confirmed in the current pass. The items it
    /// reopens are reopened by `apply` (SPEC-0002 R71).
    ///
    /// # Errors
    ///
    /// The rule of R64 it breaks.
    pub fn refute(&mut self, event: &ChecklistItemRefuted) -> Result<(), &'static str> {
        let item = self.live(event.item)?;
        rule(
            item.checked || item.confirmed,
            "an item is refuted only while it is checked or confirmed in the current pass",
        )
    }

    /// Reopens the item `id` for a new pass: neither checked nor confirmed; a dropped item is
    /// never reopened (SPEC-0002, Later passes, R87).
    pub fn reopen(&mut self, id: ItemId) {
        if let Some(item) = self.item(id).filter(|item| !item.dropped) {
            item.checked = false;
            item.confirmed = false;
        }
    }

    /// Sets the item `id` back to checked, for a return to `verify` without an attempt
    /// (SPEC-0002, Later passes); a dropped item is left as it is.
    pub fn unconfirm(&mut self, id: ItemId) {
        if let Some(item) = self.item(id).filter(|item| !item.dropped) {
            item.confirmed = false;
        }
    }

    /// Drops the item `id`, whatever its state, when the policy removes its check (SPEC-0002
    /// R87).
    pub fn drop_item(&mut self, id: ItemId) {
        if let Some(item) = self.item(id) {
            item.dropped = true;
        }
    }
}
