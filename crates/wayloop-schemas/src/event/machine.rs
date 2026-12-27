//! The payloads of the kinds whose schema SPEC-0002 owns (section Events), version 1, for the
//! kinds that the slice of its plan registers. Each is the `payload` of an
//! [`Event`](super::Event); the header carries the issue, the session, the actor and the cause
//! of SPEC-0002 R3, and no payload repeats them: a gate, a hold or a reconciliation whose subject
//! is an issue names it by the member `issue` of the header. A member that is not given is left
//! out, never written `null`, and a list is written `[]` when empty (ADR 0009 C2).

use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Serialize};

use super::checklist::{AgentIdentity, ItemId};
use super::values::{
    Attempts, Lens, Minutes, PartNumber, Questions, RedoTurns, Retries, RetryNumber,
    RoadmapChanges, SortKey, SortedSet, StoredFile, Turns,
};
use super::{Rules, one_member_of, rule};
use crate::artifact::{ArtifactKind, SpecReference};
use crate::contract::rules;
use crate::hash::{CommitSha, GateRef, Sha256, WaiverRef};
use crate::state::{
    AutonomyProfile, GateKind, HoldReason, IssueState, ProjectStep, QuestionCategory,
    ReconciliationCode, Resolution, RiskTier, Step, WaivedResolution,
};
use crate::tokens::{ProviderTokens, SizeTokens};
use crate::validate::{Policy, Status};
use crate::value::{
    ArtifactId, BriefId, BriefOrCouncilId, CouncilId, CoverageUnit, EpicId, ExecutorName,
    IssueNumber, MilestoneId, PathPattern, PathPrefix, PolicyName, ProjectName, ProjectPath,
    PullRequestNumber, QuestionId, ScopeId, SprintId, StoryId, SubjectId, TaskId, Text, ToolName,
    TrackerHandle,
};
use crate::{Code, IssueStep, Pointer};

/// A group of members of the recorded configuration, written once for two types: `$full`, the
/// members as `limits_set` or `policy_set` records them, every one given; and `$partial`, the
/// same members each optional, as a configuration gate proposes the keys that loosen, the
/// members not proposed left out (SPEC-0002, Configuration in the state). A member of a group
/// holds the full type of a nested group, and its partial type in the partial group.
macro_rules! configuration_group {
    (
        $(#[doc = $doc:literal])*
        pub struct $full:ident;
        $(#[doc = $partial_doc:literal])*
        pub struct $partial:ident;
        {
            $(
                $(#[doc = $member_doc:literal])*
                $(#[schemars($($rule:tt)*)])?
                $member:ident: $ty:ty => $partial_ty:ty,
            )*
        }
    ) => {
        $(#[doc = $doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
        pub struct $full {
            $(
                $(#[doc = $member_doc])*
                $(#[schemars($($rule)*)])?
                pub $member: $ty,
            )*
        }

        $(#[doc = $partial_doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
        pub struct $partial {
            $(
                $(#[doc = $member_doc])*
                $(#[schemars($($rule)*)])?
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $member: Option<$partial_ty>,
            )*
        }
    };
}

configuration_group! {
    /// The limits of an issue (SPEC-0002, Limits and budgets).
    pub struct Limits;
    /// The limits that a configuration gate proposes, each absent when not proposed.
    pub struct LimitsChange;
    {
        /// The most turns of an issue, from 1.
        turns_per_issue: Turns => Turns,
        /// The failed attempt number at which a question `repeated_failure` opens, from 1.
        attempts: Attempts => Attempts,
        /// The consecutive attempts on which one check fails at which a question
        /// `repeated_failure` opens, from 1.
        same_failure: Attempts => Attempts,
        /// The most retries of an executor step, from 0.
        executor_retries: Retries => Retries,
        /// The length of the lease of a session, in minutes, from 1.
        lease_minutes: Minutes => Minutes,
        /// The most gates of kind `roadmap_change` waived in one active sprint, a count of
        /// changes from 0; 0 waives none, and the next one opens a person gate (R67).
        waived_roadmap_changes: RoadmapChanges => RoadmapChanges,
        /// The most questions of the categories `decision` and `methodology_choice` recorded
        /// for an issue, a count of questions from 0; a further one is rejected with
        /// `question_limit`, and 0 lets an agent ask none of them (R83; #376).
        questions_per_issue: Questions => Questions,
        /// The fewest `redo_turns` of a question of the categories `decision` and
        /// `methodology_choice`, in turns from 0; a question below it is rejected with
        /// `question_below_threshold`, and 0 lets every such question through (R83; #376).
        question_min_redo_turns: RedoTurns => RedoTurns,
        /// The length of a wait for checks, in minutes, from 1: at the limit one request of the
        /// checks still awaited, at twice the limit a reconciliation (R38; #376; SPEC-0023).
        checks_wait_minutes: Minutes => Minutes,
    }
}

configuration_group! {
    /// The token budgets of the steps, in provider tokens, each per scope (SPEC-0002, Limits and
    /// budgets).
    pub struct Budgets;
    /// The budgets that a configuration gate proposes, each absent when not proposed.
    pub struct BudgetsChange;
    {
        /// The budget of the `council` steps of one brief, in provider tokens.
        council: ProviderTokens => ProviderTokens,
        /// The budget of the `plan` steps of one brief, in provider tokens.
        planning: ProviderTokens => ProviderTokens,
        /// The budget of one sprint, in provider tokens.
        sprint: ProviderTokens => ProviderTokens,
        /// The budget of one milestone, in provider tokens.
        milestone: ProviderTokens => ProviderTokens,
        /// The budget of one issue, in provider tokens: the executor calls of the issue (R74;
        /// #376).
        issue: ProviderTokens => ProviderTokens,
    }
}

configuration_group! {
    /// The budgets of the documents of the ledger, in size tokens (SPEC-0003, Budgets).
    pub struct LedgerBudgets;
    /// The budgets of the ledger that a configuration gate proposes, each absent when not
    /// proposed.
    pub struct LedgerBudgetsChange;
    {
        /// The budget of a hand-over, in size tokens.
        handover: SizeTokens => SizeTokens,
        /// The budget of a session summary, in size tokens.
        session: SizeTokens => SizeTokens,
        /// The budget of an issue summary, in size tokens.
        issue: SizeTokens => SizeTokens,
        /// The budget of a milestone summary, in size tokens.
        milestone: SizeTokens => SizeTokens,
    }
}

configuration_group! {
    /// The approvers, limits and budgets that `limits_set` records (SPEC-0002 R7, R53).
    pub struct Settings;
    /// The approvers, limits and budgets that a configuration gate proposes, each absent when
    /// not proposed.
    pub struct SettingsChange;
    {
        /// The tracker handles of the approvers, sorted by code point, each once, at least one.
        #[schemars(length(min = 1))]
        approvers: SortedSet<TrackerHandle> => SortedSet<TrackerHandle>,
        /// The limits of an issue.
        limits: Limits => LimitsChange,
        /// The token budgets of the steps, in provider tokens.
        budgets: Budgets => BudgetsChange,
        /// The budgets of the documents of the ledger, in size tokens.
        ledger_budgets: LedgerBudgets => LedgerBudgetsChange,
    }
}

/// An area of the policy, with its paths and its tier (SPEC-0021).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PolicyArea {
    /// The name of the area, without the `area:` prefix.
    pub name: PolicyName,
    /// The patterns of the paths of the area.
    pub paths: Vec<PathPattern>,
    /// The risk tier of the area.
    pub tier: RiskTier,
}

/// The areas of the policy are ordered by name, each once.
impl SortKey for PolicyArea {
    type Key<'a> = &'a str;

    fn sort_key(&self) -> &str {
        self.name.as_str()
    }
}

/// The tier of the paths that match a pattern (SPEC-0002, Risk tier).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PathTier {
    /// The pattern of the paths.
    pub pattern: PathPattern,
    /// The risk tier of those paths.
    pub tier: RiskTier,
}

/// The steps that the policy skips for a tier (SPEC-0002 R25).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TierSkip {
    /// The risk tier.
    pub tier: RiskTier,
    /// The steps skipped for it; the only step a policy may skip is `counter_review` (R52).
    pub steps: Vec<IssueStep>,
}

/// The skips of the policy are ordered by tier, each tier once.
impl SortKey for TierSkip {
    type Key<'a> = &'a str;

    fn sort_key(&self) -> &str {
        self.tier.id()
    }
}

/// An override of the autonomy profile of the policy, for the gate classes of one kind: an
/// entry of `waived_gates`, which removes them from the person gates, or of `kept_gates`, which
/// adds them (SPEC-0002 R17, R52, R60; ADR 0032 D1). A gate class is a gate kind, refined by
/// tier for `merge` and by category for `question`. The policy is flat, so that the profile and
/// its overrides sit at its root within the four levels of objects of ADR 0009 C4 (#356 and
/// #372, decided by the maintainer on 2026-11-28). While the constant
/// `ENABLED_AUTONOMY_PROFILES` of `wayloop-core` enables only `supervised` (R65), the only entry
/// of `waived_gates` accepted is `merge` of the tier `small`; the engine refuses any other with
/// `policy_waiver_not_allowed`, and an entry that names a gate class of the floor (R61) with
/// `policy_floor_not_waivable` (R52).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = override_rules)]
pub struct GateOverride {
    /// The gate kind of the gate classes the entry names; refined by `tiers` for `merge` and by
    /// `categories` for `question`.
    pub kind: GateKind,
    /// The risk tiers of the merge gates the entry names, sorted by code point, each once;
    /// required when `kind` is `merge`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tiers: Option<SortedSet<RiskTier>>,
    /// The categories of the questions the entry names, sorted by code point, each once;
    /// required when `kind` is `question`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub categories: Option<SortedSet<QuestionCategory>>,
}

/// The rules of an override: the tiers of a merge gate, the categories of a question; shared
/// with the override of the section `policy` (#537).
pub(crate) fn override_rules(schema: &mut Schema) {
    rules::require_if_equals(schema, "kind", GateKind::Merge.id(), &["tiers"]);
    rules::require_if_equals(schema, "kind", GateKind::Question.id(), &["categories"]);
}

impl GateOverride {
    /// The rules of an override the schema cannot state: tiers only for `merge`, categories
    /// only for `question`.
    fn check(&self) -> Result<(), &'static str> {
        rule(
            self.tiers.is_none() || self.kind == GateKind::Merge,
            "the tiers of an override are given only for the kind merge",
        )?;
        rule(
            self.categories.is_none() || self.kind == GateKind::Question,
            "the categories of an override are given only for the kind question",
        )
    }
}

/// The overrides of a list are ordered by kind, each kind once.
impl SortKey for GateOverride {
    type Key<'a> = &'a str;

    fn sort_key(&self) -> &str {
        self.kind.id()
    }
}

/// The rules of the overrides of a policy, in `waived_gates` then in `kept_gates`, each in
/// turn; a list that is not given has none.
fn check_overrides(
    waived: Option<&SortedSet<GateOverride>>,
    kept: Option<&SortedSet<GateOverride>>,
) -> Result<(), &'static str> {
    waived
        .into_iter()
        .chain(kept)
        .flat_map(SortedSet::items)
        .try_for_each(GateOverride::check)
}

configuration_group! {
    /// The rules of the recorded policy (SPEC-0002 R7, R17, R25; SPEC-0021).
    pub struct PolicyRules;
    /// The rules of the policy that a configuration gate proposes, each absent when not
    /// proposed.
    pub struct PolicyRulesChange;
    {
        /// The name of the project, which names its worktrees (SPEC-0002, Names of a checkout).
        project_name: ProjectName => ProjectName,
        /// The areas of the project, with their paths and tiers, sorted by name in code point
        /// order, each name once.
        areas: SortedSet<PolicyArea> => SortedSet<PolicyArea>,
        /// The tiers of the paths that match each pattern.
        path_tiers: Vec<PathTier> => Vec<PathTier>,
        /// The steps skipped for each tier, sorted by tier in code point order, each tier once.
        skips: SortedSet<TierSkip> => SortedSet<TierSkip>,
        /// The autonomy profile, which sets the default of every gate class (R60; ADR 0032).
        autonomy_profile: AutonomyProfile => AutonomyProfile,
        /// The overrides that remove gate classes from the person gates of the profile, by
        /// kind, sorted by kind in code point order, each kind once; `[]` removes none (R17,
        /// R52, R60).
        waived_gates: SortedSet<GateOverride> => SortedSet<GateOverride>,
        /// The overrides that add gate classes to the person gates of the profile, by kind,
        /// sorted by kind in code point order, each kind once; `[]` adds none (R52, R60).
        kept_gates: SortedSet<GateOverride> => SortedSet<GateOverride>,
        /// The prefixes of the security-sensitive paths, sorted by code point, each once; the
        /// engine refuses a policy without the project file `wayloop.toml` (R52). The merge of
        /// a change whose changed paths match one is a person gate in every profile (R61,
        /// R66).
        security_sensitive_paths: SortedSet<PathPrefix> => SortedSet<PathPrefix>,
        /// The names of the required checks, sorted by code point, each once.
        required_checks: SortedSet<ToolName> => SortedSet<ToolName>,
        /// The names of the checks that `verify` runs, sorted by code point, each once, at
        /// least one (R78; #376).
        #[schemars(length(min = 1))]
        verify_checks: SortedSet<ToolName> => SortedSet<ToolName>,
        /// The types of commits, branches and pull request titles, sorted by code point, each
        /// once, at least one and at most 32, names of the policy as the member `types` of the
        /// policy of SPEC-0001 (Project policy): the first claim of a task whose `branch_type`,
        /// or `feat` when it names none, is not one of them derives no branch and holds the
        /// issue with `branch_type_outside_policy` (SPEC-0002, Names of a checkout; #529,
        /// decided by the maintainer on 2026-12-26).
        #[schemars(length(min = 1, max = Policy::TYPES_MAX))]
        types: SortedSet<PolicyName> => SortedSet<PolicyName>,
    }
}

/// `limits_set`: the approvers, limits and budgets in force (SPEC-0002 R7, R53).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LimitsSet {
    /// The approvers, limits and budgets.
    #[serde(flatten)]
    pub settings: Settings,
    /// The tracker handle of the approver who set them.
    pub approved_by: TrackerHandle,
    /// The configuration gate whose approval set them; absent when `wayloop init` or a
    /// tightening set them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<GateRef>,
}

/// `policy_set`: the policy in force and its revision (SPEC-0002 R7, R17, R25).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PolicySet {
    /// SHA-256 of the canonical JSON of the policy, 64 lower-case hexadecimal digits.
    pub policy_revision: Sha256,
    /// The rules of the policy.
    #[serde(flatten)]
    pub rules: PolicyRules,
    /// The tracker handle of the approver who set it.
    pub approved_by: TrackerHandle,
    /// The configuration gate whose approval set it; absent when `wayloop init` or a tightening
    /// set it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<GateRef>,
}

impl Rules for PolicySet {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        check_overrides(Some(&self.rules.waived_gates), Some(&self.rules.kept_gates))
    }
}

/// One item of the plan, with the members that apply to its type; the others are left out
/// (SPEC-0002, Configuration in the state). A member given for a type it does not apply to is
/// refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = plan_item_rules)]
pub struct PlanItem {
    /// The identifier of the item, in the form of its type.
    pub id: ArtifactId,
    /// The type of the item.
    #[serde(rename = "type")]
    pub kind: ArtifactKind,
    /// The status of the item on the tracker.
    pub status: Status,
    /// The tracker number of its issue, once it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<IssueNumber>,
    /// For a council report, its brief; absent for the other types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brief: Option<BriefId>,
    /// For a milestone, the council report it was generated from; absent for the other types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub council_report: Option<CouncilId>,
    /// For a gate issue, the brief or the council report it submits for approval; absent for
    /// the other types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<BriefOrCouncilId>,
    /// For a story or a task, its epic; absent for the other types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub epic: Option<EpicId>,
    /// For an epic or a task, its milestone; absent for the other types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestone: Option<MilestoneId>,
    /// For a task, the story it serves; absent for the other types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<StoryId>,
    /// For a task, its title as the tracker gives it, from which the engine derives the branch
    /// of its claim (SPEC-0002, Names of a checkout; #48, decided by the maintainer on
    /// 2026-12-19); required for a task, which the tracker always titles (#48, decided by the
    /// orchestrator on 2026-12-20), absent for the other types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<Text>,
    /// For a task, the specifications and requirements it cites, as the task records them;
    /// `[]` means none; required for a task, absent for the other types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub specification: Option<Vec<SpecReference>>,
    /// For a task, the tasks it depends on; `[]` means none; required for a task, absent for
    /// the other types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depends_on: Option<Vec<TaskId>>,
    /// For an epic or a task, its area of the policy, without the `area:` prefix; absent for
    /// the other types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<PolicyName>,
    /// For a specification, its coverage units, sorted by code point, each once; `[]` when it
    /// has none, as before its approval; required for a specification, absent for the other
    /// types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub units: Option<SortedSet<CoverageUnit>>,
    /// For a task, the type of the branch of its issue, as the task records it; absent when the
    /// task names none, and for the other types (SPEC-0002, Names of a checkout). Named
    /// `branch_type` because `type` is the artifact type of the item (B10).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch_type: Option<PolicyName>,
}

/// The rules of a plan item: the title and the lists of a task and the units of a specification
/// are required, so that a list has one spelling, `[]`, and every task names its branch.
fn plan_item_rules(schema: &mut Schema) {
    rules::require_if_equals(
        schema,
        "type",
        ArtifactKind::Task.id(),
        &["title", "specification", "depends_on"],
    );
    rules::require_if_equals(schema, "type", ArtifactKind::Specification.id(), &["units"]);
}

impl PlanItem {
    /// The rule of a plan item the schema cannot state: each member that applies to some types
    /// only, whether it is given, the types it applies to, and the rule it breaks otherwise.
    fn check(&self) -> Result<(), &'static str> {
        use ArtifactKind::{CouncilReport, Epic, Gate, Milestone, Specification, Story, Task};
        let typed: [(bool, &[ArtifactKind], &'static str); 12] = [
            (
                self.brief.is_some(),
                &[CouncilReport],
                "brief is given only for a council report",
            ),
            (
                self.council_report.is_some(),
                &[Milestone],
                "council_report is given only for a milestone",
            ),
            (
                self.subject.is_some(),
                &[Gate],
                "subject is given only for a gate",
            ),
            (
                self.epic.is_some(),
                &[Story, Task],
                "epic is given only for a story or a task",
            ),
            (
                self.milestone.is_some(),
                &[Epic, Task],
                "milestone is given only for an epic or a task",
            ),
            (
                self.story.is_some(),
                &[Task],
                "story is given only for a task",
            ),
            (
                self.title.is_some(),
                &[Task],
                "title is given only for a task",
            ),
            (
                self.specification.is_some(),
                &[Task],
                "specification is given only for a task",
            ),
            (
                self.depends_on.is_some(),
                &[Task],
                "depends_on is given only for a task",
            ),
            (
                self.area.is_some(),
                &[Epic, Task],
                "area is given only for an epic or a task",
            ),
            (
                self.units.is_some(),
                &[Specification],
                "units is given only for a specification",
            ),
            (
                self.branch_type.is_some(),
                &[Task],
                "branch_type is given only for a task",
            ),
        ];
        typed
            .into_iter()
            .try_for_each(|(given, kinds, why)| rule(!given || kinds.contains(&self.kind), why))?;
        rule(
            self.kind != Task || self.title.is_some(),
            "title is required for a task",
        )
    }
}

/// A lane of a sprint: the paths it may change and its issues (`sprints/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Lane {
    /// The name of the lane, as the sprint names it.
    pub name: ToolName,
    /// The patterns of the paths of the lane.
    pub paths: Vec<PathPattern>,
    /// The tracker numbers of its issues.
    pub issues: Vec<IssueNumber>,
}

/// The active sprint, with its lanes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Sprint {
    /// The identifier of the sprint.
    pub id: SprintId,
    /// Its lanes.
    pub lanes: Vec<Lane>,
}

/// `plan_observed`: one part of the plan, as the plan adapter observed it (SPEC-0002,
/// Configuration in the state; SPEC-0003 R59).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanObserved {
    /// SHA-256 of the plan observed before; absent for the baseline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_plan_sha256: Option<Sha256>,
    /// SHA-256 of the whole observed plan, 64 lower-case hexadecimal digits.
    pub plan_sha256: Sha256,
    /// The number of this part, from 1, not above `parts`.
    pub part: PartNumber,
    /// The number of parts of the plan, from 1.
    pub parts: PartNumber,
    /// The items of this part.
    pub items: Vec<PlanItem>,
    /// The active sprint; absent when no sprint is active.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sprint: Option<Sprint>,
}

/// The rule of a part of an observation split by its adapter: its number is not above the
/// number of parts (SPEC-0003 R59).
fn part_of(part: PartNumber, parts: PartNumber) -> Result<(), &'static str> {
    rule(part <= parts, "part is not above parts")
}

impl Rules for PlanObserved {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        part_of(self.part, self.parts)?;
        self.items.iter().try_for_each(PlanItem::check)
    }
}

/// A change of the status of an artifact: on the default branch and at a head, or the one that
/// an approver accepts (SPEC-0002 R79; #376).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StatusChange {
    /// The artifact.
    pub artifact: ArtifactId,
    /// Its status before: on the default branch.
    pub from: Status,
    /// Its status after: at the head; never `from`.
    pub to: Status,
}

impl StatusChange {
    /// The rule of a status change: it changes the status.
    fn check(&self) -> Result<(), &'static str> {
        rule(
            self.from != self.to,
            "the to of a status change differs from its from",
        )
    }
}

/// The status changes of a head are ordered by artifact, each once.
impl SortKey for StatusChange {
    type Key<'a> = &'a str;

    fn sort_key(&self) -> &str {
        self.artifact.as_str()
    }
}

/// `branch_changes_observed`: one part of the paths changed on a branch at a head (SPEC-0002
/// R25; SPEC-0003 R59).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BranchChangesObserved {
    /// The branch.
    pub branch: ToolName,
    /// The commit at its head.
    pub head_sha: CommitSha,
    /// The number of this part, from 1, not above `parts`.
    pub part: PartNumber,
    /// The number of parts, from 1; 1 when the paths fit one line.
    pub parts: PartNumber,
    /// The changed paths of this part, relative to the root of the project, in Unicode NFC,
    /// sorted by code point, each once: every path added, modified or deleted relative to the
    /// base of the branch, and both the old and the new path of a renamed file, so that a
    /// deletion or a rename of a security-sensitive file is seen (R66; #372, B3).
    pub paths: SortedSet<ProjectPath>,
    /// The artifacts whose files the head changes, with their status on the default branch and
    /// at the head, sorted by artifact in code point order, each once; `[]` when none, and in
    /// every part but the last, which carries them (R79; #376).
    pub status_changes: SortedSet<StatusChange>,
}

impl Rules for BranchChangesObserved {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        part_of(self.part, self.parts)?;
        rule(
            self.status_changes.items().is_empty() || self.part == self.parts,
            "the status changes of a head are carried by its last part",
        )?;
        self.status_changes
            .items()
            .iter()
            .try_for_each(StatusChange::check)
    }
}

/// A question that a gate of kind `question` asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = question_rules)]
pub struct Question {
    /// The category of the question.
    pub category: QuestionCategory,
    /// The question, with its context.
    pub text: Text,
    /// The possible answers, each with its cost; `[]` for a free-text answer.
    pub options: Vec<Text>,
    /// The answer the asker recommends, one of `options`, so absent for a free-text answer;
    /// absent when the engine asks a question with fixed options.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommendation: Option<Text>,
    /// The turns that a wrong choice would cost to redo, an integer from 0; required for the
    /// categories `decision` and `methodology_choice`, absent otherwise (R83; #376). It is not
    /// the `cost_if_wrong` of a ruling, which is a text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redo_turns: Option<RedoTurns>,
    /// The lane of the sprint whose active work the changed paths of the issue overlap, which
    /// the answer `wait` awaits; required for the category `lane_overlap`, absent otherwise
    /// (R85; #48, decided by the maintainer on 2026-12-19).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lane: Option<ToolName>,
    /// The changed paths of the issue that overlap that lane, which the answer `proceed`
    /// accepts, sorted by code point, each once, at least one; required for the category
    /// `lane_overlap`, absent otherwise (R85; #48, decided by the maintainer on 2026-12-19).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub paths: Option<SortedSet<ProjectPath>>,
}

/// The members of a question that only the engine writes, for the category `lane_overlap`
/// (R85): the schema of a question requires them for that category, and the schema of the
/// question of an agent leaves them out (R95).
pub const LANE_OVERLAP_MEMBERS: [&str; 2] = ["lane", "paths"];

/// The rules of a question: the `redo_turns` of the categories that take them, the lane and the
/// paths of a `lane_overlap`.
fn question_rules(schema: &mut Schema) {
    let categories: Vec<&str> = QuestionCategory::ALL
        .into_iter()
        .filter(|category| category.takes_redo_turns())
        .map(QuestionCategory::id)
        .collect();
    rules::require_if_in(schema, "category", &categories, &["redo_turns"]);
    rules::require_if_equals(
        schema,
        "category",
        QuestionCategory::LaneOverlap.id(),
        &LANE_OVERLAP_MEMBERS,
    );
}

impl Question {
    /// The rules of a question the schema cannot state: a recommendation is one of the
    /// options, and `redo_turns` is given only for a category that takes them.
    pub(crate) fn check(&self) -> Result<(), &'static str> {
        rule(
            self.recommendation
                .as_ref()
                .is_none_or(|recommended| self.options.contains(recommended)),
            "the recommendation of a question is one of its options",
        )?;
        rule(
            self.redo_turns.is_none() || self.category.takes_redo_turns(),
            "redo_turns is given only for the categories decision and methodology_choice",
        )?;
        let overlap = self.category == QuestionCategory::LaneOverlap;
        rule(
            self.lane.is_some() == overlap && self.paths.is_some() == overlap,
            "lane and paths are given exactly for the category lane_overlap",
        )
    }
}

/// The keys of the configuration that a gate of kind `configuration` proposes, with their
/// proposed values, in the shape of `limits_set` and `policy_set`; the keys not proposed are left
/// out (SPEC-0002, Configuration in the state).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct ConfigurationChange {
    /// The approvers, limits and budgets proposed.
    #[serde(flatten)]
    pub settings: SettingsChange,
    /// The rules of the policy proposed.
    #[serde(flatten)]
    pub policy: PolicyRulesChange,
}

/// The rule of the subject that the schema states, for `gate_opened` and `gate_waived`: a gate
/// of a kind that names its subject requires it ([`GateKind::names_subject`]), among the kinds
/// that `accepted` keeps, the kinds the event accepts.
fn gate_subject_rules(schema: &mut Schema, accepted: fn(GateKind) -> bool) {
    let kinds: Vec<&str> = GateKind::ALL
        .into_iter()
        .filter(|kind| kind.names_subject() && accepted(*kind))
        .map(GateKind::id)
        .collect();
    rules::require_if_in(schema, "kind", &kinds, &["subject"]);
}

/// The rules of the subject that the schema cannot state, for `gate_opened` and `gate_waived`:
/// a `merge` gate names none, since its subject is the issue of the header; a gate without a
/// subject is about the issue of the header, which is then given (#356, decided by the
/// maintainer on 2026-11-28); and the subject is `configuration` exactly for a gate of that
/// kind.
fn check_gate_subject(
    kind: GateKind,
    subject: Option<&SubjectId>,
    issue: Option<IssueNumber>,
) -> Result<(), &'static str> {
    match subject {
        None => rule(
            issue.is_some(),
            "a gate without subject is about the issue of the header, which is given",
        ),
        Some(subject) => {
            rule(
                kind != GateKind::Merge,
                "a merge gate has no subject: it is the issue of the header",
            )?;
            rule(
                subject.is_configuration() == (kind == GateKind::Configuration),
                "the subject is configuration exactly for a gate of kind configuration",
            )
        }
    }
}

/// `gate_opened`: a pending decision of a person (SPEC-0002, Gates and approval states).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = gate_opened_rules)]
pub struct GateOpened {
    /// The kind of the gate.
    pub kind: GateKind,
    /// The artifact the gate decides, or `configuration` for a gate of kind `configuration`;
    /// required for every kind but `merge` and `question`, and for a question about an
    /// artifact; absent for `merge`, and absent only when the subject is the issue of the
    /// header, which is then given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<SubjectId>,
    /// The question; required when `kind` is `question`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<Question>,
    /// The report, plan or change proposed, as stored; absent when the gate proposes none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal: Option<StoredFile>,
    /// The keys that loosen and their proposed values; required when `kind` is
    /// `configuration`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configuration: Option<ConfigurationChange>,
}

/// The rules of `gate_opened`: the subject, the question and the configuration of their kinds.
fn gate_opened_rules(schema: &mut Schema) {
    gate_subject_rules(schema, |_| true);
    rules::require_if_equals(schema, "kind", GateKind::Question.id(), &["question"]);
    rules::require_if_equals(
        schema,
        "kind",
        GateKind::Configuration.id(),
        &["configuration"],
    );
}

impl Rules for GateOpened {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        check_gate_subject(self.kind, self.subject.as_ref(), issue)?;
        rule(
            self.question.is_some() == (self.kind == GateKind::Question),
            "question is given only when kind is question",
        )?;
        rule(
            self.configuration.is_some() == (self.kind == GateKind::Configuration),
            "configuration is given only when kind is configuration",
        )?;
        self.question.as_ref().map_or(Ok(()), Question::check)?;
        self.configuration.as_ref().map_or(Ok(()), |change| {
            check_overrides(
                change.policy.waived_gates.as_ref(),
                change.policy.kept_gates.as_ref(),
            )
        })
    }
}

/// `gate_resolved`: a recorded approver decided a gate (SPEC-0002 G2 to G4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GateResolved {
    /// The gate, by the hash of its `gate_opened` event.
    pub gate: GateRef,
    /// How it was decided.
    pub resolution: Resolution,
    /// The tracker handle of the approver.
    pub by: TrackerHandle,
}

crate::contract_enum! {
    /// Why the engine withdrew a gate, `reason` (SPEC-0002, Events). It serialises as its
    /// identifier.
    pub enum WithdrawalReason {
        /// The subject of the gate was superseded.
        SubjectSuperseded = "subject_superseded",
        /// The head of the pull request changed.
        HeadChanged = "head_changed",
        /// A required check failed.
        ChecksFailed = "checks_failed",
        /// The pull request was closed without a merge.
        PullRequestClosed = "pull_request_closed",
        /// The pull request merged without the gate.
        Bypassed = "bypassed",
        /// The structured block of the tracker validates again.
        BlockValid = "block_valid",
        /// A new configuration replaced the one the gate proposed.
        ConfigurationReplaced = "configuration_replaced",
        /// The issue left `review` while the question of I46 was pending.
        ReviewLeft = "review_left",
    }
}

/// `gate_withdrawn`: the engine withdrew a gate that was pending, or a merge gate that was
/// approved; never a waived gate, which has no `gate_opened` (SPEC-0002 G5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GateWithdrawn {
    /// The gate, by the hash of its `gate_opened` event.
    pub gate: GateRef,
    /// Why it was withdrawn.
    pub reason: WithdrawalReason,
}

/// The kinds of gate whose `gate_waived` carries the proposal it applies: `roadmap` and
/// `roadmap_change` (SPEC-0002 R17).
const PROPOSAL_KINDS: [GateKind; 2] = [GateKind::Roadmap, GateKind::RoadmapChange];

/// `gate_waived`: a gate is waived by the policy instead of being opened (ADR 0032 D4;
/// SPEC-0002 R17, G7); it is never recorded as a decision of a person. While the constant
/// `ENABLED_AUTONOMY_PROFILES` of `wayloop-core` enables only `supervised` (R65), the only gate
/// class waived is `merge` of the tier `small` (R17, R52). A gate of kind `configuration` is in
/// the floor (R61) and is never waived: the schema of `kind` lists only the waivable kinds, and
/// the type refuses it in an event built in Rust. The resolution of a question and the mark
/// `critical` are not chosen: they are read from the table Questions (R62) and the table
/// Profiles (R63), which the type checks (#415, decided by the maintainer on 2026-11-30).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = gate_waived_rules)]
pub struct GateWaived {
    /// The kind of the waived gate, a kind that a profile may waive (R60); never
    /// `configuration`.
    pub kind: GateKind,
    /// The artifact the waived gate decides, as `gate_opened` names it: the brief, the council
    /// report, the plan proposal, the reconciliation or the specification, required for a kind
    /// that names its subject; absent for `merge`; for a question, the artifact it asks about,
    /// absent only when the subject is the issue of the header, which is then given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<SubjectId>,
    /// The risk tier of the issue, which the policy waives; required when `kind` is `merge`,
    /// absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<RiskTier>,
    /// The question, as `gate_opened` would carry it: its `category` is the category of the
    /// gate class, and its `recommendation` the option that `recommendation_taken` takes;
    /// required when `kind` is `question`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<Question>,
    /// The fixed resolution of the waived question, the one of its category (R62, table
    /// Questions), for `lane_overlap` `rebuild` when its options offer it, else `wait` when they
    /// offer it; a `lane_overlap` that offers neither is not waived and the gate goes to a
    /// person (Q4 and Q5 of #515, decided by the maintainer on 2026-12-24);
    /// `recommendation_taken` only for a question with a recommendation; required when `kind`
    /// is `question`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<WaivedResolution>,
    /// The proposal of the validated result that the waiver applies, as stored; required when
    /// `kind` is `roadmap` or `roadmap_change`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal: Option<StoredFile>,
    /// The autonomy profile of the policy that waives it.
    pub profile: AutonomyProfile,
    /// Whether the profile `critical` keeps the gate class as a person gate, whatever the
    /// profile in force: a critical waiver, of which the adapters notify the approvers (R63);
    /// true exactly for a question and for the merge of the tier `contract` (table Profiles).
    pub critical: bool,
    /// The revision of the policy that waives it.
    pub policy_revision: Sha256,
    /// The tracker handle of the approver of that policy.
    pub policy_approved_by: TrackerHandle,
}

/// The rules of `gate_waived` the schema states: the waivable kinds, the subject of its kind,
/// the tier of a merge, the question and the resolution of a question, the proposal of a
/// roadmap or of its change.
fn gate_waived_rules(schema: &mut Schema) {
    let waivable: Vec<(&str, &str)> = GateKind::ALL
        .into_iter()
        .filter(|kind| kind.waivable())
        .map(|kind| (kind.id(), kind.meaning()))
        .collect();
    rules::only_values(schema, "kind", &waivable);
    gate_subject_rules(schema, GateKind::waivable);
    rules::require_if_equals(schema, "kind", GateKind::Merge.id(), &["tier"]);
    rules::require_if_equals(
        schema,
        "kind",
        GateKind::Question.id(),
        &["question", "resolution"],
    );
    rules::require_if_in(
        schema,
        "kind",
        &PROPOSAL_KINDS.map(GateKind::id),
        &["proposal"],
    );
}

impl Rules for GateWaived {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(
            self.kind.waivable(),
            "a gate of kind configuration is in the floor and never waived",
        )?;
        check_gate_subject(self.kind, self.subject.as_ref(), issue)?;
        rule(
            self.tier.is_none() || self.kind == GateKind::Merge,
            "tier is given only when kind is merge",
        )?;
        let question = self.kind == GateKind::Question;
        rule(
            self.question.is_none() || question,
            "question is given only when kind is question",
        )?;
        rule(
            self.resolution.is_none() || question,
            "resolution is given only when kind is question",
        )?;
        rule(
            self.proposal.is_none() || PROPOSAL_KINDS.contains(&self.kind),
            "proposal is given only when kind is roadmap or roadmap_change",
        )?;
        rule(
            self.critical == self.kind.kept_by_critical(self.tier),
            "critical is true exactly for a gate class that the profile critical keeps",
        )?;
        self.question.as_ref().map_or(Ok(()), |asked| {
            Question::check(asked)?;
            check_waived_resolution(asked, self.resolution)
        })
    }
}

/// The rules of the resolution of a waived question (R62): its category is not in the floor,
/// the resolution is the one of the category, read for `lane_overlap` from the options of the
/// question (Q5 of #515, decided by the maintainer on 2026-12-24), and `recommendation_taken`
/// takes a recommendation that the question gives. A question without its resolution is
/// refused by the schema; an event built in Rust without it fails the first rule that compares
/// it.
fn check_waived_resolution(
    question: &Question,
    resolution: Option<WaivedResolution>,
) -> Result<(), &'static str> {
    rule(
        question.category.waived_resolution(|_| true).is_some(),
        "a question of a category of the floor is never waived",
    )?;
    let offered = |option: WaivedResolution| {
        question
            .options
            .iter()
            .any(|text| text.as_str() == option.id())
    };
    rule(
        resolution == question.category.waived_resolution(offered),
        "the resolution of a waived question is the one of its category and its options",
    )?;
    rule(
        resolution != Some(WaivedResolution::RecommendationTaken)
            || question.recommendation.is_some(),
        "the resolution recommendation_taken requires a recommendation of the question",
    )
}

/// `gate_bypassed`: a pull request merged without its approval (SPEC-0002 I24).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GateBypassed {
    /// The pending merge gate that was bypassed; absent when none was open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<GateRef>,
    /// The merge commit on the default branch.
    pub merge_commit: CommitSha,
}

crate::contract_enum! {
    /// What an approver decided, `decision` (SPEC-0001 R17). It serialises as its identifier.
    pub enum ApprovalDecision {
        /// The subject is approved.
        Approve = "approve",
        /// The subject is rejected.
        Reject = "reject",
    }
}

crate::contract_enum! {
    /// What an approval approves, `approves`, which names the one member that holds it (ADR
    /// 0009 C4; #393, decided by the maintainer on 2026-11-30). It serialises as its identifier.
    pub enum ApprovalTarget {
        /// A gate, by the hash of its `gate_opened` event, in `gate` (SPEC-0001 R17; SPEC-0002 G2,
        /// G3).
        Gate = "gate",
        /// A status change accepted by the removal of the hold of R79, in `status_change` (I32;
        /// #376).
        StatusChange = "status_change",
    }
}

/// `approval_recorded`: an approval or a rejection by a person (SPEC-0001 R17; SPEC-0002 G2,
/// G3), or the acceptance of a status change by the removal of the hold of R79 (I32; #376).
/// `approves` names which, and the member it names is the only one of the two given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = approval_recorded_rules)]
pub struct ApprovalRecorded {
    /// What the approval approves: `gate` or `status_change`, the member that holds it.
    pub approves: ApprovalTarget,
    /// The gate decided; required when `approves` is `gate`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<GateRef>,
    /// The decision; `approve` for the acceptance of a status change.
    pub decision: ApprovalDecision,
    /// The tracker handle of the person.
    pub by: TrackerHandle,
    /// For a `roadmap` or `roadmap_change` gate, SHA-256 of the content of the proposal the
    /// approval carries; absent for the other kinds and when `approves` is `status_change`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal_sha256: Option<Sha256>,
    /// The status change that an approver accepts by removing the hold of R79, with the
    /// decision `approve`; required when `approves` is `status_change`, absent otherwise (R79;
    /// #376, critic finding 14).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_change: Option<StatusChange>,
}

/// The rules of `approval_recorded`: the member that `approves` names is required.
fn approval_recorded_rules(schema: &mut Schema) {
    let members = ApprovalTarget::ALL.map(|target| (target.id(), target.id()));
    rules::require_member_of_each(schema, "approves", &members);
}

impl ApprovalRecorded {
    /// Whether the approval gives the member of `target`.
    const fn given(&self, target: ApprovalTarget) -> bool {
        match target {
            ApprovalTarget::Gate => self.gate.is_some(),
            ApprovalTarget::StatusChange => self.status_change.is_some(),
        }
    }
}

impl Rules for ApprovalRecorded {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        one_member_of(
            &ApprovalTarget::ALL,
            self.approves,
            |target| self.given(target),
            "an approval gives the member that approves names, gate or status_change, and not \
             the other",
        )?;
        rule(
            self.proposal_sha256.is_none() || self.gate.is_some(),
            "proposal_sha256 is given only with a gate",
        )?;
        self.status_change.as_ref().map_or(Ok(()), |change| {
            rule(
                self.decision == ApprovalDecision::Approve,
                "a status change is accepted only by the decision approve",
            )?;
            change.check()
        })
    }
}

/// `question_answered`: a person answered a question gate (SPEC-0002 G4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QuestionAnswered {
    /// The question gate.
    pub gate: GateRef,
    /// The answer, as written.
    pub text: Text,
    /// The option the answer names, one of the options of the question; absent when it names
    /// none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option: Option<Text>,
    /// For a question of a council report, its identifier `Q<k>`; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question_id: Option<QuestionId>,
    /// The tracker handle of the person who answered.
    pub by: TrackerHandle,
}

crate::contract_enum! {
    /// The name of an input of the engine, `input` (SPEC-0002, Events, table Inputs). It
    /// serialises as its identifier.
    pub enum InputName {
        /// The runtime starts a run.
        RunStartRequested = "run_start_requested",
        /// A session is requested.
        SessionStartRequested = "session_start_requested",
        /// A claim of an issue is requested.
        ClaimRequested = "claim_requested",
        /// A step of an issue is requested.
        StepRequested = "step_requested",
        /// A step of the project is requested.
        ProjectStepRequested = "project_step_requested",
        /// The holder renews its lease.
        LeaseRenewalRequested = "lease_renewal_requested",
        /// The holder ends its session.
        SessionEndRequested = "session_end_requested",
        /// A late hand-over is submitted.
        HandoverSubmitted = "handover_submitted",
        /// A specification is submitted.
        SpecificationSubmitted = "specification_submitted",
        /// The result of a step.
        StepResult = "step_result",
        /// The result of `verify`.
        VerificationResult = "verification_result",
        /// An executor failed or timed out.
        ExecutorFailure = "executor_failure",
        /// The report of the council.
        CouncilReport = "council_report",
        /// A plan proposed from a council report.
        PlanProposal = "plan_proposal",
        /// A change of the roadmap proposed by a reconciliation.
        RoadmapChangeProposal = "roadmap_change_proposal",
        /// The report of a counter-review of a subject (R82; #376).
        CounterReviewReport = "counter_review_report",
        /// The plan as observed.
        PlanObserved = "plan_observed",
        /// The paths changed on a branch.
        BranchChangesObserved = "branch_changes_observed",
        /// A brief submitted on its gate issue.
        BriefSubmitted = "brief_submitted",
        /// An approval or a rejection by a person.
        Approval = "approval",
        /// An answer by a person.
        Answer = "answer",
        /// A person asks to remove a hold.
        UnblockRequested = "unblock_requested",
        /// A person stops an issue or a brief.
        StopRequested = "stop_requested",
        /// A person asks for a transition of an artifact.
        StatusChangeRequested = "status_change_requested",
        /// A pull request was opened.
        PullRequestOpened = "pull_request_opened",
        /// The head of a pull request changed.
        PullRequestSynchronized = "pull_request_synchronized",
        /// A run of the checks of a pull request ended.
        PullRequestChecksCompleted = "pull_request_checks_completed",
        /// A review of a pull request was submitted.
        PullRequestReviewSubmitted = "pull_request_review_submitted",
        /// A pull request merged.
        PullRequestMerged = "pull_request_merged",
        /// A pull request was closed without a merge.
        PullRequestClosed = "pull_request_closed",
        /// A pull request was reopened.
        PullRequestReopened = "pull_request_reopened",
        /// An issue was closed.
        IssueClosed = "issue_closed",
        /// An issue was reopened.
        IssueReopened = "issue_reopened",
        /// A push to the default branch that no pull request merged.
        DefaultBranchPushed = "default_branch_pushed",
        /// A structured block of the tracker does not validate.
        TrackerBlockInvalid = "tracker_block_invalid",
    }
}

/// `input_ignored`: an observation with no effect, with the code that says why (SPEC-0002,
/// Input classes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InputIgnored {
    /// The name of the input.
    pub input: InputName,
    /// Why it had no effect, a code of section Errors.
    pub code: Code,
    /// RFC 6901 pointer into the input, at the member that carries the reason; absent when the
    /// reason is the whole input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pointer: Option<Pointer>,
    /// The values accepted at `pointer`, with the meaning of `expected` of an error.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(description = crate::error::EXPECTED)]
    pub expected: Option<Vec<serde_json::Value>>,
}

/// The steps whose dispatch names its verifier: `review`, the agent that runs the lens (R49),
/// and `counter_review`, the agent that runs it (R81; #376).
const VERIFIED_STEPS: [IssueStep; 2] = [IssueStep::Review, IssueStep::CounterReview];

/// `step_started`: the dispatch of a step (SPEC-0002 I3, P3); its hash names the dispatch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = step_started_rules)]
pub struct StepStarted {
    /// The step dispatched.
    pub step: Step,
    /// For a step of the project, the brief or the report it runs on; absent for a step of an
    /// issue, whose subject is the issue of the header, which is then given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<ArtifactId>,
    /// The executor of the step; absent for a step the engine runs itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executor: Option<ExecutorName>,
    /// Whether the dispatch counts as a turn of the issue.
    pub turn: bool,
    /// The number of the attempt, from 1.
    pub attempt: Attempts,
    /// For `review`, the lens of the dispatch; required for `review`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lens: Option<Lens>,
    /// For `review`, the agent that runs the lens; for `counter_review`, the agent that runs
    /// it, which differs from every agent of `reanalysis` (R81); required for these two steps,
    /// absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verifier: Option<AgentIdentity>,
    /// For `review`, the items due for its confirmation; for `verify`, the items it must report,
    /// of the kind `file` or `test`, checked, neither confirmed nor dropped (R96; #426, decided
    /// by the maintainer on 2026-12-21, Q67); sorted by number, each once, `[]` when none;
    /// required for these two steps, absent otherwise (R70; #376). No member names the context
    /// of the dispatch, which is the hash of this event (R84).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items_due: Option<SortedSet<ItemId>>,
    /// For `verify`, the names of `verify_checks` of the recorded policy when the dispatch
    /// starts, against which its result is judged, sorted, each once, at least one; required for
    /// `verify`, absent otherwise (R78, R96; #426, decided by the maintainer on 2026-12-21,
    /// Q68).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub checks: Option<SortedSet<ToolName>>,
}

/// The steps whose dispatch lists the items due: `review`, for their confirmation, and
/// `verify`, for their report (R70, R96).
const ITEMS_DUE_STEPS: [IssueStep; 2] = [IssueStep::Review, IssueStep::Verify];

impl Rules for StepStarted {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        let review = self.step == Step::Issue(IssueStep::Review);
        let verify = self.step == Step::Issue(IssueStep::Verify);
        rule(
            review || self.lens.is_none(),
            "lens is given only for review",
        )?;
        rule(
            self.items_due.is_none()
                || matches!(self.step, Step::Issue(step) if ITEMS_DUE_STEPS.contains(&step)),
            "items_due is given only for review and verify",
        )?;
        rule(
            self.checks.is_none() || verify,
            "checks is given only for verify",
        )?;
        rule(
            self.verifier.is_none()
                || matches!(self.step, Step::Issue(step) if VERIFIED_STEPS.contains(&step)),
            "verifier is given only for review and counter_review",
        )?;
        rule(
            matches!(self.step, Step::Project(_)) || (self.subject.is_none() && issue.is_some()),
            "a step of an issue names no subject: it is the issue of the header, which is given",
        )
    }
}

/// The rules of `step_started`: the lens and the verifier of `review`, and the subject of a
/// step of the project.
fn step_started_rules(schema: &mut Schema) {
    rules::require_if_equals(schema, "step", IssueStep::Review.id(), &["lens"]);
    rules::require_if_in(
        schema,
        "step",
        &ITEMS_DUE_STEPS.map(IssueStep::id),
        &["items_due"],
    );
    rules::require_if_equals(schema, "step", IssueStep::Verify.id(), &["checks"]);
    rules::require_if_in(
        schema,
        "step",
        &VERIFIED_STEPS.map(IssueStep::id),
        &["verifier"],
    );
    rules::require_if_in(
        schema,
        "step",
        &ProjectStep::ALL.map(ProjectStep::id),
        &["subject"],
    );
}

crate::contract_enum! {
    /// How a step ended, `outcome` (SPEC-0002, Payloads, `step_completed`). It serialises as its
    /// identifier.
    pub enum StepOutcome {
        /// The step completed.
        Completed = "completed",
        /// The step asks for changes.
        ChangesRequested = "changes_requested",
        /// The step raised a question.
        QuestionRaised = "question_raised",
    }
}

/// The steps whose `step_completed` names a head: `verify`, the head it verified (I10), and
/// `pull_request`, the head of the branch of the issue on the tracker after the step (I44).
const HEAD_STEPS: [IssueStep; 2] = [IssueStep::Verify, IssueStep::PullRequest];

/// `step_completed`: a step completed, or was skipped (SPEC-0002 I5 to I14, I27, I44).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = step_completed_rules)]
pub struct StepCompleted {
    /// The step.
    pub step: Step,
    /// How it ended.
    pub outcome: StepOutcome,
    /// The steps skipped after it, in order; `[]` means none.
    pub skipped: Vec<IssueStep>,
    /// The output of the step, as stored; absent when the step stored none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<StoredFile>,
    /// For `verify`, the head it verified; for `pull_request`, the head the result names, the
    /// head of the branch of the issue on the tracker after the step; required for these two
    /// steps, absent for the other steps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_sha: Option<CommitSha>,
}

impl Rules for StepCompleted {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(
            self.head_sha.is_none()
                || matches!(self.step, Step::Issue(step) if HEAD_STEPS.contains(&step)),
            "head_sha is given only for verify and pull_request",
        )
    }
}

/// The rules of `step_completed`: the head of the steps that name one.
fn step_completed_rules(schema: &mut Schema) {
    rules::require_if_in(
        schema,
        "step",
        &HEAD_STEPS.map(IssueStep::id),
        &["head_sha"],
    );
}

crate::contract_enum! {
    /// How an executor failed, `error` (SPEC-0002, Inputs, `executor_failure`). It serialises
    /// as its identifier.
    pub enum ExecutorError {
        /// The executor reported an error.
        Error = "error",
        /// The executor did not answer in time.
        Timeout = "timeout",
    }
}

/// `step_retried`: an executor failed with retries left (SPEC-0002 I28).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StepRetried {
    /// The step.
    pub step: Step,
    /// How the executor failed.
    pub error: ExecutorError,
    /// The retries of the step, this one included, from 1.
    pub retries: RetryNumber,
}

crate::contract_enum! {
    /// Why the retries of a step ran out, `cause` (SPEC-0002 I29). It serialises as its
    /// identifier.
    pub enum FailureCause {
        /// The last result was rejected.
        ResultRejected = "result_rejected",
        /// The executor reported an error.
        Error = "error",
        /// The executor did not answer in time.
        Timeout = "timeout",
    }
}

/// `step_failed`: the retries of a step are exhausted (SPEC-0002 I29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StepFailed {
    /// The step.
    pub step: Step,
    /// Why its last try failed.
    pub cause: FailureCause,
    /// The retries of the step, from 0.
    pub retries: Retries,
}

crate::contract_enum! {
    /// What ended an attempt, `source` (SPEC-0002 R26). It serialises as its identifier.
    pub enum FailureSource {
        /// The deterministic checks of `verify` failed.
        Verification = "verification",
        /// A required check of the pull request failed.
        PullRequestChecks = "pull_request_checks",
        /// `review` found uncovered units.
        Review = "review",
        /// The merge was rejected.
        MergeRejected = "merge_rejected",
        /// An item of the checklist was refuted and the issue returned to `build` (R71; #376).
        Checklist = "checklist",
        /// The changed paths overlap another active lane and the question `lane_overlap` was
        /// resolved by `rebuild` (R85; #376).
        LaneOverlap = "lane_overlap",
        /// The lease of the session ended while a dispatch of the issue was open (I31; #359,
        /// decided by the maintainer on 2026-12-19).
        LeaseExpired = "lease_expired",
    }
}

impl FailureSource {
    /// Whether an attempt ended by this source runs checks, and so names the checks that passed:
    /// the checks of `verify` and the required checks of the pull request (SPEC-0002 R27; #505,
    /// decided by the maintainer on 2026-12-22).
    #[must_use]
    pub const fn runs_checks(self) -> bool {
        match self {
            Self::Verification | Self::PullRequestChecks => true,
            Self::Review
            | Self::MergeRejected
            | Self::Checklist
            | Self::LaneOverlap
            | Self::LeaseExpired => false,
        }
    }

    /// Whether an attempt ended by this source names failing items of the checklist: only the
    /// checks do, `verify` for its items and the required checks for the `command` items of the
    /// phase `review` (SPEC-0002 R70; #393, decided by the maintainer on 2026-11-30). These are
    /// the sources that run checks ([`Self::runs_checks`], R27): the two rules coincide by choice,
    /// since an item fails only by a check, so one list of sources serves both (#505).
    #[must_use]
    pub const fn fails_items(self) -> bool {
        self.runs_checks()
    }
}

/// The most characters of a `first_error`: of the note of `attempt_failed` and of a
/// `verification_result`, one bound for both (SPEC-0002, Inputs and Payloads; #426, decided by
/// the maintainer on 2026-12-21).
pub const FIRST_ERROR_MAX_CHARS: usize = 1_000;

/// The failure note of an attempt, which the next brief carries (SPEC-0006 R8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FailureNote {
    /// What was tried.
    pub tried: Text,
    /// What failed.
    pub failed: Text,
    /// The first error, as reported, at most 1,000 characters.
    #[schemars(length(max = FIRST_ERROR_MAX_CHARS))]
    pub first_error: Text,
    /// What to try next.
    pub next: Text,
}

/// `attempt_failed`: an attempt of an issue failed, with its failure note (SPEC-0002 R26).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = attempt_failed_rules)]
pub struct AttemptFailed {
    /// The number of the attempt that failed, from 1.
    pub attempt: Attempts,
    /// What ended it.
    pub source: FailureSource,
    /// The names of the failing checks, sorted by code point, each once; `[]` when no check
    /// failed, as for `review` and `merge_rejected`.
    pub failing_checks: SortedSet<ToolName>,
    /// The names of the checks that passed, sorted by code point, each once; `[]` when none
    /// passed (R27; #505, decided by the maintainer on 2026-12-22). Only an attempt ended by the
    /// checks, `source` `verification` or `pull_request_checks`, names passing checks, those of
    /// the run that the result or the check run reports with the conclusion `success`, each a
    /// check of the dispatch (`verification`) or of the check run (`pull_request_checks`), so
    /// that the list is bounded as `failing_checks` is and a check the run does not report keeps
    /// its count of R27; for any other source it is `[]`. A check is named in at most one of
    /// `failing_checks` and `passing_checks`.
    pub passing_checks: SortedSet<ToolName>,
    /// The identifiers of the items that `verify` reported as failed, sorted by number, each
    /// once; `[]` when none (R70; #376). Only an attempt ended by the checks, `source`
    /// `verification` or `pull_request_checks`, names failing items, those of the kind
    /// `command`, `file` or `test` that `verify` confirms and, for the required checks, the
    /// `command` items of the phase `review`; for any other source it is `[]` (#393, decided by
    /// the maintainer on 2026-11-30).
    pub failing_items: SortedSet<ItemId>,
    /// For `review`, the coverage units found uncovered, sorted by code point, each once, at
    /// least one; required when `source` is `review`, absent otherwise (#356, decided by the maintainer on
    /// 2026-11-28).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub uncovered_units: Option<SortedSet<CoverageUnit>>,
    /// The failure note.
    pub note: FailureNote,
}

/// The rules of `attempt_failed`: the uncovered units of a review.
fn attempt_failed_rules(schema: &mut Schema) {
    rules::require_if_equals(
        schema,
        "source",
        FailureSource::Review.id(),
        &["uncovered_units"],
    );
}

impl Rules for AttemptFailed {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(
            self.uncovered_units.is_none() || self.source == FailureSource::Review,
            "uncovered_units is given only when source is review",
        )?;
        rule(
            self.failing_items.items().is_empty() || self.source.fails_items(),
            "failing_items is [] unless source is verification or pull_request_checks",
        )?;
        rule(
            self.passing_checks.items().is_empty() || self.source.runs_checks(),
            "passing_checks is [] unless source is verification or pull_request_checks",
        )?;
        rule(
            self.failing_checks.is_disjoint(&self.passing_checks),
            "a check is named in at most one of failing_checks and passing_checks",
        )
    }
}

/// `issue_blocked`: a hold was added to the issue of the header (SPEC-0002, Holds); no target,
/// since the target is computed at the removal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = issue_blocked_rules)]
pub struct IssueBlocked {
    /// The reason of the hold.
    pub reason: HoldReason,
    /// The question gate of a hold `question`; required for that reason, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<GateRef>,
}

/// The rules of `issue_blocked`: the gate of a question.
fn issue_blocked_rules(schema: &mut Schema) {
    hold_rules(schema);
}

/// The rule of the schema of a hold named by its reason and its gate (`issue_blocked`,
/// `hold_removed`): the gate is required for the reason `question`.
fn hold_rules(schema: &mut Schema) {
    rules::require_if_equals(schema, "reason", HoldReason::Question.id(), &["gate"]);
}

/// The rule of a hold named by its reason and its gate that the schema cannot state: the gate is
/// given only for the reason `question`.
fn hold_gate(reason: HoldReason, gate: Option<&GateRef>) -> Result<(), &'static str> {
    rule(
        gate.is_none() || reason == HoldReason::Question,
        "gate is given only when reason is question",
    )
}

impl Rules for IssueBlocked {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        hold_gate(self.reason, self.gate.as_ref())
    }
}

/// `hold_removed`: one hold of the issue of the header was removed (SPEC-0002 R31, table Holds),
/// one event per hold removed, whether other holds remain or not; the last removal is followed by
/// `issue_unblocked` (#48, decided by the maintainer on 2026-12-19). A kind of its own rather
/// than a member of `issue_unblocked`, which means that the last hold was removed and the issue
/// resumes: each field keeps one meaning (ADR 0009 C3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = hold_rules)]
pub struct HoldRemoved {
    /// The reason of the hold removed.
    pub reason: HoldReason,
    /// The question gate of a hold `question`; required for that reason, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<GateRef>,
    /// The final state of the issue after the whole input that removed the hold, every row,
    /// chained row and move of that input applied (the move of R49 and the shared move of I39
    /// included): the same for every `hold_removed` of one input, and equal to `resumed_at` of
    /// the `issue_unblocked` that follows the last (R31).
    pub issue_state: IssueState,
}

impl Rules for HoldRemoved {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        super::of_an_issue(issue)?;
        hold_gate(self.reason, self.gate.as_ref())
    }
}

/// `issue_unblocked`: the last hold of the issue of the header was removed (SPEC-0002, Holds).
/// The reason of that hold is in the `hold_removed` before it, the one source of every removal,
/// so this event does not repeat it (#48, decided by the orchestrator on 2026-12-19).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueUnblocked {
    /// The state the issue resumes at, the `issue_state` of the last `hold_removed` (R31).
    pub resumed_at: IssueState,
}

/// `issue_done`: the cycle of the issue of the header completed by a merge (SPEC-0002 I18,
/// I24).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueDone {
    /// The number of the pull request that closed it.
    pub pull_request: PullRequestNumber,
    /// The merge commit on the default branch.
    pub merge_commit: CommitSha,
}

/// `artifact_status_changed`: the status of an artifact changed (SPEC-0002 R43).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ArtifactStatusChanged {
    /// The artifact.
    pub artifact: ArtifactId,
    /// Its status before.
    pub from: Status,
    /// Its status after, never `from`.
    pub to: Status,
    /// The tracker handle of the person who changed it; absent for a transition of the engine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<TrackerHandle>,
    /// The waiver that lets the engine take a transition of a person, by the hash of its
    /// `gate_waived` event (ADR 0032 D6; #372). The contract refuses `waiver` beside `by`; the
    /// engine, not the contract, gives it exactly when it takes a transition of a person of
    /// SPEC-0001 (SPEC-0001, actor rule; SPEC-0002 AC13), since the contract does not know
    /// which transitions are of a person (#415, decided by the maintainer on 2026-11-30).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiver: Option<WaiverRef>,
}

impl Rules for ArtifactStatusChanged {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(self.from != self.to, "to differs from from")?;
        rule(
            self.by.is_none() || self.waiver.is_none(),
            "a transition is taken by a person or under a waiver, never both",
        )
    }
}

crate::contract_enum! {
    /// The kind of the scope of a token budget, one per budget of `limits_set` (SPEC-0002,
    /// Limits and budgets). It serialises as its identifier.
    pub enum BudgetKind {
        /// The `council` steps of one brief.
        Council = "council",
        /// The `plan` steps of one brief.
        Planning = "planning",
        /// One sprint.
        Sprint = "sprint",
        /// One milestone.
        Milestone = "milestone",
        /// One issue, named by the identifier of its task (R74; #376).
        Issue = "issue",
    }
}

/// The scope of a token budget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetScope {
    /// The kind of the scope.
    pub kind: BudgetKind,
    /// The brief, the sprint, the milestone, or for `issue` the task of the scope.
    pub id: ScopeId,
}

/// A budget of a scope and the provider tokens it counted, the members of `budget_exhausted`
/// and `budget_restored`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetCount {
    /// The scope.
    pub scope: BudgetScope,
    /// The budget of the scope, in provider tokens.
    pub budget: ProviderTokens,
    /// The provider tokens the scope counted.
    pub provider_tokens: ProviderTokens,
}

/// `budget_exhausted`: the provider tokens of a scope reached its budget (SPEC-0002 R29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetExhausted {
    /// The scope, its budget and its count, which is not below the budget.
    #[serde(flatten)]
    pub count: BudgetCount,
}

impl Rules for BudgetExhausted {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(
            self.count.provider_tokens >= self.count.budget,
            "the provider tokens of an exhausted budget are not below the budget",
        )
    }
}

/// `budget_restored`: the budget of an exhausted scope was raised above its count (SPEC-0002
/// R29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetRestored {
    /// The scope, its new budget and its count, which is below the budget.
    #[serde(flatten)]
    pub count: BudgetCount,
}

impl Rules for BudgetRestored {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(
            self.count.budget > self.count.provider_tokens,
            "a restored budget is above the provider tokens counted",
        )
    }
}

/// `reconciliation_required`: an observation is not consistent with the state (SPEC-0002 R32;
/// SPEC-0007).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReconciliationRequired {
    /// The artifact found inconsistent; absent only when it is the issue of the header, which
    /// is then given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<SubjectId>,
    /// The inconsistency found.
    pub code: ReconciliationCode,
    /// What was observed, for a person; absent when the code says enough.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Text>,
}

impl Rules for ReconciliationRequired {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(
            self.subject.is_some() || issue.is_some(),
            "a reconciliation without subject is about the issue of the header, which is given",
        )
    }
}
