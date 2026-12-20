//! The configuration of `wayloop init` and its decision, `genesis` (SPEC-0002 R44, R52, R53,
//! R65, R78; sections The functions of the core, Configuration in the state, Names of a checkout,
//! Limits and budgets, Autonomy profiles; SPEC-0003 R37; task T6a).
//!
//! The defaults and minimums of the limits and budgets are one table of the core, [`LimitKey`],
//! [`BudgetKey`] and [`LedgerBudgetKey`]; SPEC-0004 T2 imports it and writes none of its own
//! (plan of SPEC-0004, D7). The policy checks of R52 are one function, [`policy_errors`], which
//! `genesis` calls and the decision of `run_start_requested` (R45) will call. The constant
//! [`ENABLED_AUTONOMY_PROFILES`] is passed as a parameter only at the entry point
//! ([`genesis`]), so that the tests cover both sets without changing it (#372, decided by the
//! maintainer on 2026-11-29, review of #375, item 8).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};
use wayloop_schemas::event::kinds::{Canonicalization, HashAlgorithm, LedgerCreated};
use wayloop_schemas::event::machine::{
    GateOverride, LimitsSet, PathTier, PolicyArea, PolicyRules, PolicySet, TierSkip,
};
use wayloop_schemas::event::values::{FormatVersion, SortedSet};
use wayloop_schemas::event::{Actor, ActorKind, Cause, Event, EventPayload, Payload};
use wayloop_schemas::hash::Sha256;
use wayloop_schemas::state::{AutonomyProfile, GateKind, RiskTier};
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::{
    ActorId, EngineVersion, LedgerId, PathPrefix, ProjectName, ToolName, TrackerHandle,
};
use wayloop_schemas::{DefaultApplied, DefaultReason, IssueStep};

use super::codes;
use super::profiles::{FLOOR, GateClass, effective_set, names};
use crate::canonical::canonical_json;
use crate::ledger::encode::{Last, finish};
use crate::ledger::{FORMAT_VERSION, LINE_LIMIT};
use crate::naming::branch::{EMPTY_SLUG, SLUG_MAX_WORDS, slug};
use crate::schema::format::accepts;
use crate::sha256::sha256;
use crate::{Error, ErrorReport, Pointer, Reason};
use wayloop_schemas::Format;

/// The profiles the engine accepts (R65): only `supervised` until the pull request that completes
/// version 1 of SPEC-0023 widens it; no configuration, flag or recorded event changes it.
pub const ENABLED_AUTONOMY_PROFILES: &[AutonomyProfile] = &[AutonomyProfile::Supervised];

/// The project file of ADR 0010, which `security_sensitive_paths` always holds (R52, B3).
pub const PROJECT_FILE: &str = "wayloop.toml";

/// The default security-sensitive paths that `genesis` records when the person gives none (section
/// Autonomy profiles; #372, decided by the maintainer on 2026-11-29, review of #375, Q-B), each a
/// prefix in M1, sorted by code point.
pub const DEFAULT_SECURITY_SENSITIVE_PATHS: [&str; 18] = [
    ".agents/",
    ".github/",
    ".pre-commit-config.yaml",
    "AGENTS.md",
    "CLAUDE.md",
    "Cargo.toml",
    "Justfile",
    "Makefile",
    "Taskfile.yml",
    "clippy.toml",
    "deny.toml",
    "justfile",
    "package.json",
    "pyproject.toml",
    "ruff.toml",
    "rustfmt.toml",
    "scripts/",
    PROJECT_FILE,
];

/// The reason of a default of `wayloop init` in `meta.defaults_applied` (R53; ADR 0009 C2).
pub const ENGINE_DEFAULT: DefaultReason = DefaultReason::new("engine_default");

/// The identifier of the engine as the actor of `ledger_created`.
pub const ENGINE_ACTOR: &str = "wayloop";

/// The engine as the actor of the events it decides on its own (SPEC-0003, Common fields).
pub(crate) fn engine_actor() -> Actor {
    Actor {
        kind: ActorKind::Engine,
        id: ActorId::new(ENGINE_ACTOR),
    }
}

/// The fewest size tokens of a budget of the ledger (SPEC-0003 R37).
pub const LEDGER_BUDGET_MIN: u64 = 256;

wayloop_schemas::closed_enum! {
    /// A limit of section Limits and budgets: its key under `limits`, its default and its
    /// minimum, the one table of the core.
    pub enum LimitKey {
        /// Turns per issue.
        TurnsPerIssue = "turns_per_issue",
        /// Attempts per issue.
        Attempts = "attempts",
        /// Same failure.
        SameFailure = "same_failure",
        /// Executor retries per step.
        ExecutorRetries = "executor_retries",
        /// The lease.
        LeaseMinutes = "lease_minutes",
        /// Roadmap changes waived per sprint.
        WaivedRoadmapChanges = "waived_roadmap_changes",
        /// Questions of an issue.
        QuestionsPerIssue = "questions_per_issue",
        /// The threshold of a question.
        QuestionMinRedoTurns = "question_min_redo_turns",
        /// The wait for checks.
        ChecksWaitMinutes = "checks_wait_minutes",
    }
}

impl LimitKey {
    /// The default and the minimum of the limit (table of section Limits and budgets).
    #[must_use]
    pub const fn bounds(self) -> (u64, u64) {
        match self {
            Self::TurnsPerIssue => (20, 1),
            Self::Attempts => (3, 1),
            Self::SameFailure => (2, 1),
            Self::ExecutorRetries => (2, 0),
            Self::LeaseMinutes => (120, 1),
            Self::WaivedRoadmapChanges | Self::QuestionsPerIssue | Self::QuestionMinRedoTurns => {
                (3, 0)
            }
            Self::ChecksWaitMinutes => (60, 1),
        }
    }
}

wayloop_schemas::closed_enum! {
    /// A token budget of section Limits and budgets, under `budgets`: no default, minimum 1
    /// provider token.
    pub enum BudgetKey {
        /// Council steps.
        Council = "council",
        /// Plan steps.
        Planning = "planning",
        /// A sprint.
        Sprint = "sprint",
        /// A milestone.
        Milestone = "milestone",
        /// An issue.
        Issue = "issue",
    }
}

/// The minimum of every token budget, in provider tokens.
pub const BUDGET_MIN: u64 = 1;

wayloop_schemas::closed_enum! {
    /// A budget of the documents of the ledger, under `ledger_budgets` (SPEC-0003, Budgets).
    pub enum LedgerBudgetKey {
        /// A hand-over.
        Handover = "handover",
        /// A session summary.
        Session = "session",
        /// An issue summary.
        Issue = "issue",
        /// A milestone summary.
        Milestone = "milestone",
    }
}

impl LedgerBudgetKey {
    /// The default, in size tokens (SPEC-0003, Budgets; AC60).
    #[must_use]
    pub const fn default_tokens(self) -> u64 {
        match self {
            Self::Handover => 1_200,
            Self::Session => 1_500,
            Self::Issue => 2_000,
            Self::Milestone => 4_000,
        }
    }
}

/// The policy given to `wayloop init`, before it is checked: every member as the person wrote it,
/// a member of the autonomy absent when not given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PolicyConfiguration {
    /// The areas, with their paths and tiers.
    pub areas: Vec<PolicyArea>,
    /// The tiers of the paths that match each pattern.
    pub path_tiers: Vec<PathTier>,
    /// The steps skipped for each tier.
    pub skips: Vec<TierSkip>,
    /// The autonomy profile; absent when not given.
    pub autonomy_profile: Option<AutonomyProfile>,
    /// The overrides that waive gate classes; absent when not given.
    pub waived_gates: Option<Vec<GateOverride>>,
    /// The overrides that keep gate classes; absent when not given.
    pub kept_gates: Option<Vec<GateOverride>>,
    /// The prefixes of the security-sensitive paths; absent when not given.
    pub security_sensitive_paths: Option<Vec<PathPrefix>>,
    /// The names of the required checks.
    pub required_checks: Vec<ToolName>,
    /// The names of the checks of `verify`; empty when not given.
    pub verify_checks: Vec<ToolName>,
}

/// The configuration given to `wayloop init` (R53): the values of the project file and the
/// person who runs the command, read by the person-only command of SPEC-0003, which reads the
/// file and the clock (section The functions of the core).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Configuration {
    /// The person who runs `wayloop init`, the approver of the first revision.
    pub run_by: TrackerHandle,
    /// The key `project.name`; absent when not given.
    pub project_name: Option<String>,
    /// The approvers, as given.
    pub approvers: Vec<TrackerHandle>,
    /// The limits given; a limit not given takes its default.
    pub limits: BTreeMap<LimitKey, u64>,
    /// The token budgets given, in provider tokens.
    pub budgets: BTreeMap<BudgetKey, u64>,
    /// The budgets of the ledger given, in size tokens.
    pub ledger_budgets: BTreeMap<LedgerBudgetKey, u64>,
    /// The policy.
    pub policy: PolicyConfiguration,
}

impl Configuration {
    /// The canonical JSON form of the configuration, whose SHA-256 is the `input_hash` of every
    /// event of `genesis` (R3), and from whose root every pointer of a refusal is written.
    #[must_use]
    pub fn document(&self) -> Value {
        let numbers = |pairs: Vec<(&str, u64)>| -> Value {
            Value::Object(
                pairs
                    .into_iter()
                    .map(|(k, v)| (k.to_owned(), v.into()))
                    .collect(),
            )
        };
        let p = &self.policy;
        let mut policy = json!({
            "areas": p.areas, "path_tiers": p.path_tiers, "skips": p.skips,
            "required_checks": p.required_checks, "verify_checks": p.verify_checks,
        });
        let optional = [
            (AUTONOMY_PROFILE, json!(p.autonomy_profile)),
            (WAIVED_GATES, json!(p.waived_gates)),
            (KEPT_GATES, json!(p.kept_gates)),
            (SECURITY_SENSITIVE_PATHS, json!(p.security_sensitive_paths)),
        ];
        for (key, value) in optional {
            if !value.is_null() {
                set(&mut policy, key, value);
            }
        }
        let mut document = json!({
            "run_by": self.run_by,
            "approvers": self.approvers,
            "limits": numbers(self.limits.iter().map(|(k, v)| (k.id(), *v)).collect()),
            "budgets": numbers(self.budgets.iter().map(|(k, v)| (k.id(), *v)).collect()),
            "ledger_budgets": numbers(self.ledger_budgets.iter().map(|(k, v)| (k.id(), *v)).collect()),
            (POLICY): policy,
        });
        if let Some(name) = &self.project_name {
            set(&mut document, "project_name", json!(name));
        }
        document
    }
}

/// What `genesis` returns: the three finished events and the defaults it applied, for
/// `meta.defaults_applied` of the envelope of `wayloop init` (R53).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Genesis {
    /// `ledger_created`, the first `limits_set` and the first `policy_set`, with `seq` 0 to 2.
    pub events: Vec<Event<EventPayload>>,
    /// The defaults applied, in the order of their pointers in the configuration.
    pub defaults_applied: Vec<DefaultApplied>,
}

/// Sets the member `key` of the object `object` to `value`; nothing for a value that is not an
/// object.
pub(crate) fn set(object: &mut Value, key: &str, value: Value) {
    if let Some(members) = object.as_object_mut() {
        members.insert(key.to_owned(), value);
    }
}

/// The pointer `/<a>/<b>...` from the root of the configuration.
fn at(tokens: &[&str]) -> Pointer {
    tokens.iter().fold(Pointer::root(), |p, t| p.join(t))
}

/// The members of the policy that `genesis` fills with a default when the person gives none,
/// each spelt once (SPEC-0002 R53; review of #56, N-3).
pub(crate) const AUTONOMY_PROFILE: &str = "autonomy_profile";
/// The member of the overrides that waive gate classes.
pub(crate) const WAIVED_GATES: &str = "waived_gates";
/// The member of the overrides that keep gate classes.
pub(crate) const KEPT_GATES: &str = "kept_gates";
/// The member of the prefixes of the security-sensitive paths.
pub(crate) const SECURITY_SENSITIVE_PATHS: &str = "security_sensitive_paths";
/// The section of the policy, the root of the pointers of its members.
pub(crate) const POLICY: &str = "policy";

/// The members of the policy that `genesis` sets when the person gives none, with their
/// defaults under `enabled` (R53): the one source of those defaults, read by `genesis` and by
/// `config show`, which lists them with the source `default` (SPEC-0004 R33; review of #56, S5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PolicyDefaults {
    /// The autonomy profile.
    pub profile: AutonomyProfile,
    /// The overrides that waive gate classes.
    pub waived: Vec<GateOverride>,
    /// The overrides that keep gate classes: none.
    pub kept: Vec<GateOverride>,
    /// The security-sensitive paths, [`DEFAULT_SECURITY_SENSITIVE_PATHS`].
    pub sensitive: Vec<PathPrefix>,
}

impl PolicyDefaults {
    /// The defaults under `enabled`.
    pub(crate) fn of(enabled: &[AutonomyProfile]) -> Self {
        let (profile, waived) = autonomy_defaults(enabled);
        Self {
            profile,
            waived,
            kept: Vec::new(),
            sensitive: DEFAULT_SECURITY_SENSITIVE_PATHS
                .iter()
                .map(|p| PathPrefix::new(*p))
                .collect(),
        }
    }

    /// Each default as the member of the policy it fills, in byte order of the members.
    pub(crate) fn members(&self) -> [(&'static str, Value); 4] {
        [
            (AUTONOMY_PROFILE, json!(self.profile)),
            (KEPT_GATES, json!(self.kept)),
            (SECURITY_SENSITIVE_PATHS, json!(self.sensitive)),
            (WAIVED_GATES, json!(self.waived)),
        ]
    }
}

/// The members of the autonomy and their defaults under `enabled` (R53): `supervised` with the
/// merge of the tier `small` waived while only `supervised` is enabled, `delegated` with nothing
/// waived once the three profiles are.
fn autonomy_defaults(enabled: &[AutonomyProfile]) -> (AutonomyProfile, Vec<GateOverride>) {
    if enabled.contains(&AutonomyProfile::Delegated) {
        (AutonomyProfile::Delegated, Vec::new())
    } else {
        let small = SortedSet::new(vec![RiskTier::Small]).ok();
        let merge = GateOverride {
            kind: GateKind::Merge,
            tiers: small,
            categories: None,
        };
        (AutonomyProfile::Supervised, vec![merge])
    }
}

/// The gate classes an override entry names: its kind, a tier of `merge`, a category of
/// `question`, each with the pointer of the token that names it from `entry`.
fn named_classes(entry: &GateOverride, entry_at: &Pointer) -> Vec<(GateClass, Pointer)> {
    match entry.kind {
        GateKind::Merge => entry
            .tiers
            .iter()
            .flat_map(SortedSet::items)
            .enumerate()
            .map(|(i, t)| (GateClass::Merge(*t), entry_at.join("tiers").join_index(i)))
            .collect(),
        GateKind::Question => entry
            .categories
            .iter()
            .flat_map(SortedSet::items)
            .enumerate()
            .map(|(i, c)| {
                (
                    GateClass::Question(*c),
                    entry_at.join("categories").join_index(i),
                )
            })
            .collect(),
        GateKind::Brief
        | GateKind::CouncilReport
        | GateKind::Roadmap
        | GateKind::RoadmapChange
        | GateKind::Specification
        | GateKind::Configuration => {
            vec![(GateClass::Kind(entry.kind), entry_at.join("kind"))]
        }
    }
}

/// Whether `enabled` enables the profiles wider than `supervised` (R65).
fn wider_enabled(enabled: &[AutonomyProfile]) -> bool {
    enabled.contains(&AutonomyProfile::Critical) && enabled.contains(&AutonomyProfile::Delegated)
}

/// The waivable gate classes under `enabled`, as the ids `expected` lists for the kind of an
/// entry of the floor: the kinds for a kind, the categories for a question.
fn waivable(enabled: &[AutonomyProfile], question: bool) -> Vec<Value> {
    let wider = wider_enabled(enabled);
    let mut out: BTreeSet<&str> = BTreeSet::new();
    for class in super::profiles::classes() {
        if FLOOR.contains(&class) {
            continue;
        }
        let allowed = wider || class == GateClass::Merge(RiskTier::Small);
        if !allowed {
            continue;
        }
        match (class, question) {
            (GateClass::Question(c), true) => {
                out.insert(c.id());
            }
            (GateClass::Question(_) | GateClass::NoCoverageUnit, false)
            | (GateClass::Kind(_) | GateClass::Merge(_) | GateClass::NoCoverageUnit, true) => {}
            (GateClass::Kind(_) | GateClass::Merge(_), false) => {
                out.insert(class.kind().id());
            }
        }
    }
    out.into_iter().map(Value::from).collect()
}

/// The errors of R52 for a policy whose autonomy members are resolved (`profile`, `waived`,
/// `kept`, `sensitive`) under the enabled profiles `enabled`, each in one pass and in the order
/// of R52: the skips, then each entry of `waived_gates` with only its first failing check (floor,
/// R65, conflict with `kept_gates`), the profile, the project file, `verify_checks`, and the order
/// of the merge tiers over the entries that passed. Pointers are written from `/policy`.
#[must_use]
pub fn policy_errors(
    policy: &PolicyConfiguration,
    profile: AutonomyProfile,
    waived: &[GateOverride],
    kept: &[GateOverride],
    sensitive: &[PathPrefix],
    enabled: &[AutonomyProfile],
) -> Vec<Error> {
    let mut errors = Vec::new();
    for (i, skip) in policy.skips.iter().enumerate() {
        for (j, step) in skip.steps.iter().enumerate() {
            if *step != IssueStep::CounterReview {
                errors.push(
                    Error::new(
                        codes::POLICY_SKIP_NOT_ALLOWED,
                        format!("A policy may skip only counter_review, not {}.", step.id()),
                        at(&[POLICY, "skips"])
                            .join_index(i)
                            .join("steps")
                            .join_index(j),
                        Reason::Enum,
                    )
                    .with_expected([IssueStep::CounterReview.id()]),
                );
            }
        }
    }
    errors.extend(overlapping_areas(&policy.areas));
    let waived_at = at(&[POLICY, WAIVED_GATES]);
    let kept_at = at(&[POLICY, KEPT_GATES]);
    let passed = entry_errors(waived, kept, enabled, &mut errors);
    if !enabled.contains(&profile) {
        errors.push(
            Error::new(
                codes::POLICY_WAIVER_NOT_ALLOWED,
                format!(
                    "This version of the engine does not enable the profile {}.",
                    profile.id()
                ),
                at(&[POLICY, AUTONOMY_PROFILE]),
                Reason::Enum,
            )
            .with_expected(enabled.iter().map(|p| p.id())),
        );
    }
    if !sensitive.iter().any(|p| p.as_str() == PROJECT_FILE) {
        errors.push(
            Error::new(
                codes::POLICY_FLOOR_NOT_WAIVABLE,
                "The security-sensitive paths must hold the project file.",
                at(&[POLICY, SECURITY_SENSITIVE_PATHS]),
                Reason::Missing,
            )
            .with_expected([PROJECT_FILE]),
        );
    }
    if policy.verify_checks.is_empty() {
        errors.push(Error::new(
            wayloop_schemas::VERIFY_CHECKS_EMPTY,
            "The policy names no check for verify.",
            at(&[POLICY, "verify_checks"]),
            Reason::Missing,
        ));
    }
    errors.extend(unordered(
        profile, &passed, kept, waived, &waived_at, &kept_at,
    ));
    errors
}

/// R19: the paths of two areas that overlap: for each path inside a path of another area, one
/// `area_paths_overlap` at that path, with the nearest such path of another area and itself in
/// `pointers`. The patterns are prefixes (M1); they are sorted once, and each is
/// compared with the prefixes before it that still contain it, held in a stack, so that the work
/// is linear in the number of paths beyond the sort. Two paths of one area may nest.
fn overlapping_areas(areas: &[PolicyArea]) -> Vec<Error> {
    let mut paths: Vec<(&str, usize, usize)> = areas
        .iter()
        .enumerate()
        .flat_map(|(a, area)| {
            area.paths
                .iter()
                .enumerate()
                .map(move |(p, path)| (path.as_str(), a, p))
        })
        .collect();
    paths.sort_unstable();
    let pointer = |a: usize, p: usize| {
        at(&[POLICY, "areas"])
            .join_index(a)
            .join("paths")
            .join_index(p)
    };
    let mut errors = Vec::new();
    let mut open: Vec<(&str, usize, usize)> = Vec::new();
    for (path, a, p) in paths {
        while open
            .last()
            .is_some_and(|(prefix, _, _)| !path.starts_with(prefix))
        {
            open.pop();
        }
        if let Some((_, oa, op)) = open.iter().rev().find(|(_, oa, _)| *oa != a) {
            errors.push(
                Error::new(
                    codes::AREA_PATHS_OVERLAP,
                    "The paths of two areas overlap, so a changed path has two tiers.",
                    pointer(a, p),
                    Reason::Conflict,
                )
                .with_pointers([pointer(*oa, *op), pointer(a, p)]),
            );
        }
        open.push((path, a, p));
    }
    errors
}

/// The checks of R52 on each entry of `waived_gates`, in order, each entry reporting only its
/// first failing check (floor, R65, conflict with `kept_gates`); the entries that passed.
fn entry_errors(
    waived: &[GateOverride],
    kept: &[GateOverride],
    enabled: &[AutonomyProfile],
    errors: &mut Vec<Error>,
) -> Vec<GateOverride> {
    let waived_at = at(&[POLICY, WAIVED_GATES]);
    let kept_at = at(&[POLICY, KEPT_GATES]);
    let mut passed: Vec<GateOverride> = Vec::new();
    for (i, entry) in waived.iter().enumerate() {
        let entry_at = waived_at.join_index(i);
        let classes = named_classes(entry, &entry_at);
        let question = entry.kind == GateKind::Question;
        if let Some((_, pointer)) = classes.iter().find(|(c, _)| FLOOR.contains(c)) {
            errors.push(
                Error::new(
                    codes::POLICY_FLOOR_NOT_WAIVABLE,
                    "The entry waives a gate class of the floor, which no profile waives.",
                    pointer.clone(),
                    Reason::Enum,
                )
                .with_expected(waivable(enabled, question)),
            );
            continue;
        }
        let not_allowed = !wider_enabled(enabled)
            && classes
                .iter()
                .any(|(c, _)| *c != GateClass::Merge(RiskTier::Small));
        if not_allowed {
            let expected = if entry.kind == GateKind::Merge {
                RiskTier::Small.id()
            } else {
                GateKind::Merge.id()
            };
            errors.push(
                Error::new(
                    codes::POLICY_WAIVER_NOT_ALLOWED,
                    "This version of the engine waives only the merge of the tier small.",
                    entry_at.join("kind"),
                    Reason::Enum,
                )
                .with_expected([expected]),
            );
            continue;
        }
        let conflict = kept
            .iter()
            .enumerate()
            .find(|(_, k)| classes.iter().any(|(c, _)| names(k, *c)));
        if let Some((j, _)) = conflict {
            errors.push(
                Error::new(
                    codes::POLICY_OVERRIDE_CONFLICT,
                    "One gate class is both waived and kept.",
                    entry_at.clone(),
                    Reason::Conflict,
                )
                .with_pointers([entry_at.clone(), kept_at.join_index(j)]),
            );
            continue;
        }
        passed.push(entry.clone());
    }
    passed
}

/// R52: the error of an effective set, computed from the entries that passed, that is not closed
/// upward in the order of the merge tiers.
fn unordered(
    profile: AutonomyProfile,
    passed: &[GateOverride],
    kept: &[GateOverride],
    waived: &[GateOverride],
    waived_at: &Pointer,
    kept_at: &Pointer,
) -> Option<Error> {
    let set = effective_set(profile, passed, kept);
    let order = [RiskTier::Small, RiskTier::Substantial, RiskTier::Contract];
    let unordered = order.windows(2).any(|pair| match pair {
        [low, high] => {
            set.contains(&GateClass::Merge(*low)) && !set.contains(&GateClass::Merge(*high))
        }
        _ => false,
    });
    if !unordered {
        return None;
    }
    let merges = |list: &[GateOverride], base: &Pointer| -> Vec<Pointer> {
        list.iter()
            .enumerate()
            .filter(|(_, e)| e.kind == GateKind::Merge)
            .map(|(i, _)| base.join_index(i))
            .collect()
    };
    let mut pointers = merges(waived, waived_at);
    pointers.extend(merges(kept, kept_at));
    Some(
        Error::new(
            codes::POLICY_MERGE_GATES_UNORDERED,
            "The merge of a tier is a person gate while the merge of a higher tier is waived.",
            at(&[POLICY]),
            Reason::Conflict,
        )
        .with_pointers(pointers),
    )
}

/// The project name and its errors (section Names of a checkout; Q21, N4).
fn project_name(given: Option<&str>) -> Result<ProjectName, Box<Error>> {
    let pointer = at(&["project_name"]);
    let Some(name) = given else {
        return Err(Box::new(Error::new(
            codes::PROJECT_NAME_INVALID,
            "The project file gives no project.name.",
            pointer,
            Reason::Missing,
        )));
    };
    let words = name.split('-').count();
    if accepts(Format::ProjectName, name) && words <= SLUG_MAX_WORDS {
        return Ok(ProjectName::new(name));
    }
    let error = Error::new(
        codes::PROJECT_NAME_INVALID,
        "The project name is not one to five words of [a-z0-9]+ joined by single hyphens.",
        pointer,
        Reason::Syntax,
    );
    Err(Box::new(match slug(name) {
        Some(fix) if fix != EMPTY_SLUG => error.with_fix(fix),
        Some(_) | None => error,
    }))
}

/// The value of `key` in `given`, or its default listed in `defaults`; an error when it is below
/// `minimum`.
fn bounded(
    given: Option<u64>,
    default: Option<u64>,
    minimum: u64,
    pointer: Pointer,
    defaults: &mut Vec<DefaultApplied>,
    errors: &mut Vec<Error>,
) -> Option<u64> {
    let value = match (given, default) {
        (Some(v), _) => v,
        (None, Some(d)) => {
            defaults.extend(DefaultApplied::new(pointer, d, ENGINE_DEFAULT));
            return Some(d);
        }
        (None, None) => return None,
    };
    if value < minimum {
        let found = i64::try_from(value).unwrap_or(i64::MAX);
        errors.push(below_minimum(found, minimum, pointer));
    }
    Some(value)
}

/// The refusal of a limit or a budget `found` below its `minimum`, at `pointer`: one condition,
/// one code, whether `genesis` or the resolution of the configuration finds it (SPEC-0004,
/// section Configuration).
pub(crate) fn below_minimum(found: i64, minimum: u64, pointer: Pointer) -> Error {
    codes::LIMIT_RANGE.error(
        format!("The value is below the minimum of {minimum}."),
        pointer,
        Reason::Range,
        &found,
    )
}

/// The settings of the first `limits_set` as JSON, with the defaults it applied and its errors
/// (R44, R53; SPEC-0003 R37).
fn settings(
    configuration: &Configuration,
    defaults: &mut Vec<DefaultApplied>,
    errors: &mut Vec<Error>,
) -> Value {
    let mut seen: BTreeMap<&TrackerHandle, usize> = BTreeMap::new();
    for (i, handle) in configuration.approvers.iter().enumerate() {
        if let Some(first) = seen.insert(handle, i) {
            errors.push(
                Error::new(
                    codes::APPROVER_DUPLICATE,
                    "The approvers hold one handle twice.",
                    at(&["approvers"]).join_index(i),
                    Reason::Duplicate,
                )
                .with_pointers([at(&["approvers"]).join_index(first)]),
            );
        }
    }
    if configuration.approvers.is_empty() {
        errors.push(Error::new(
            codes::APPROVERS_EMPTY,
            "The configuration names no approver.",
            at(&["approvers"]),
            Reason::Missing,
        ));
    }
    let mut limits = Map::new();
    for key in LimitKey::ALL {
        let (default, minimum) = key.bounds();
        let given = configuration.limits.get(&key).copied();
        let pointer = at(&["limits", key.id()]);
        if let Some(v) = bounded(given, Some(default), minimum, pointer, defaults, errors) {
            limits.insert(key.id().to_owned(), v.into());
        }
    }
    let mut budgets = Map::new();
    let mut missing = Vec::new();
    for key in BudgetKey::ALL {
        let pointer = at(&["budgets", key.id()]);
        let given = configuration.budgets.get(&key).copied();
        match bounded(given, None, BUDGET_MIN, pointer, defaults, errors) {
            Some(v) => {
                budgets.insert(key.id().to_owned(), v.into());
            }
            None => missing.push(key),
        }
    }
    for key in &missing {
        errors.push(
            Error::new(
                codes::BUDGET_MISSING,
                "Every step kind has a token budget, and this one is not given.",
                at(&["budgets", key.id()]),
                Reason::Missing,
            )
            .with_expected(missing.iter().map(|k| k.id())),
        );
    }
    let mut ledger = Map::new();
    let mut valid: BTreeMap<LedgerBudgetKey, u64> = BTreeMap::new();
    for key in LedgerBudgetKey::ALL {
        let pointer = at(&["ledger_budgets", key.id()]);
        let given = configuration.ledger_budgets.get(&key).copied();
        let default = Some(key.default_tokens());
        let minimum = ledger_minimum(key, &valid);
        let before = errors.len();
        if let Some(v) = bounded(given, default, minimum, pointer, defaults, errors) {
            ledger.insert(key.id().to_owned(), v.into());
            if errors.len() == before {
                valid.insert(key, v);
            }
        }
    }
    json!({
        "approvers": configuration.approvers.iter().collect::<BTreeSet<_>>(),
        "limits": limits,
        "budgets": budgets,
        "ledger_budgets": ledger,
    })
}

/// The minimum of a budget of the ledger (SPEC-0003 R37), one bound for each key: 256 size
/// tokens, and for the session and the issue budget the hand-over budget plus 256, for the
/// milestone budget the issue budget, each read only when that budget is itself valid (`valid`),
/// so that one wrong value gives one error.
pub(crate) fn ledger_minimum(key: LedgerBudgetKey, valid: &BTreeMap<LedgerBudgetKey, u64>) -> u64 {
    let of = |k: LedgerBudgetKey| valid.get(&k).copied();
    let floor = match key {
        LedgerBudgetKey::Handover => None,
        LedgerBudgetKey::Session | LedgerBudgetKey::Issue => {
            of(LedgerBudgetKey::Handover).map(|h| h.saturating_add(LEDGER_BUDGET_MIN))
        }
        LedgerBudgetKey::Milestone => of(LedgerBudgetKey::Issue),
    };
    floor.map_or(LEDGER_BUDGET_MIN, |f| f.max(LEDGER_BUDGET_MIN))
}

/// The policy of the first `policy_set` as JSON, with the defaults of its autonomy and its
/// errors (R52, R53, R65).
fn policy(
    configuration: &Configuration,
    enabled: &[AutonomyProfile],
    defaults: &mut Vec<DefaultApplied>,
    errors: &mut Vec<Error>,
) -> Value {
    let p = &configuration.policy;
    let fallback = PolicyDefaults::of(enabled);
    let mut default = |key: &str, value: Value| {
        defaults.extend(DefaultApplied::new(
            at(&[POLICY, key]),
            value,
            ENGINE_DEFAULT,
        ));
    };
    let profile = p.autonomy_profile.unwrap_or_else(|| {
        default(AUTONOMY_PROFILE, json!(fallback.profile));
        fallback.profile
    });
    let waived = p.waived_gates.clone().unwrap_or_else(|| {
        default(WAIVED_GATES, json!(fallback.waived));
        fallback.waived.clone()
    });
    let kept = p.kept_gates.clone().unwrap_or_else(|| {
        default(KEPT_GATES, json!(fallback.kept));
        fallback.kept.clone()
    });
    let sensitive = p.security_sensitive_paths.clone().unwrap_or_else(|| {
        default(SECURITY_SENSITIVE_PATHS, json!(fallback.sensitive));
        fallback.sensitive.clone()
    });
    errors.extend(policy_errors(
        p, profile, &waived, &kept, &sensitive, enabled,
    ));
    json!({
        "areas": p.areas, "path_tiers": p.path_tiers, "skips": p.skips,
        (AUTONOMY_PROFILE): profile, (WAIVED_GATES): waived, (KEPT_GATES): kept,
        (SECURITY_SENSITIVE_PATHS): sensitive,
        "required_checks": p.required_checks, "verify_checks": p.verify_checks,
    })
}

/// The decision of `wayloop init` (R53; section The functions of the core): the configuration
/// checked in one pass (R44, R52, R53, Names of a checkout, SPEC-0003 R37), then `ledger_created`,
/// the first `limits_set` and the first `policy_set`, finished with `seq` 0, 1 and 2, every
/// `recorded_at` equal to `at`, each caused by the `input_hash` of the configuration (R3).
/// `enabled` is [`ENABLED_AUTONOMY_PROFILES`] at the entry point.
///
/// # Errors
///
/// The report of every error of the configuration, and nothing recorded; or a failure of the
/// engine when an event it built is refused by its own contract.
pub fn genesis(
    configuration: &Configuration,
    ledger_id: LedgerId,
    at: &Timestamp,
    enabled: &[AutonomyProfile],
) -> Result<Genesis, Box<ErrorReport>> {
    let mut defaults = Vec::new();
    let mut errors = Vec::new();
    let name = project_name(configuration.project_name.as_deref());
    let settings = settings(configuration, &mut defaults, &mut errors);
    let mut policy = policy(configuration, enabled, &mut defaults, &mut errors);
    let name = match name {
        Ok(name) => Some(name),
        Err(error) => {
            errors.insert(0, *error);
            None
        }
    };
    if let Some(report) = ErrorReport::from_errors(errors) {
        return Err(Box::new(report));
    }
    let Some(name) = name else {
        return Err(internal("A valid project name gave no value."));
    };
    set(&mut policy, "project_name", json!(name));
    let rules: PolicyRules = read(policy)?;
    let revision = Sha256::from_digest(&sha256(canonical_json(&json!(rules)).as_bytes()));
    let input_hash = Sha256::from_digest(&sha256(
        canonical_json(&configuration.document()).as_bytes(),
    ));
    let cause = Cause::Command { input_hash };
    let person = Actor {
        kind: ActorKind::Person,
        id: ActorId::new(configuration.run_by.as_str()),
    };
    let engine = engine_actor();
    let created = LedgerCreated {
        ledger_id,
        format_version: FormatVersion::new(nonzero(FORMAT_VERSION)),
        hash_algorithm: HashAlgorithm::Sha256,
        canonicalization: Canonicalization::Rfc8785,
        line_limit_bytes: LINE_LIMIT,
        min_engine_version: EngineVersion::new(crate::VERSION),
        previous_ledger: None,
    };
    let mut limits_set = settings;
    set(&mut limits_set, "approved_by", json!(configuration.run_by));
    let limits_set: LimitsSet = read(limits_set)?;
    let policy_set = PolicySet {
        policy_revision: revision,
        rules,
        approved_by: configuration.run_by.clone(),
        gate: None,
    };
    let drafts = vec![
        draft::<LedgerCreated>(&engine, &cause, at, &created),
        draft::<LimitsSet>(&person, &cause, at, &limits_set),
        draft::<PolicySet>(&person, &cause, at, &policy_set),
    ];
    let events = finished(drafts, None)?;
    Ok(Genesis {
        events,
        defaults_applied: defaults,
    })
}

/// `n` as a positive integer; 1 for 0, which no constant of the ledger is.
fn nonzero(n: u64) -> core::num::NonZeroU64 {
    core::num::NonZeroU64::new(n).unwrap_or(core::num::NonZeroU64::MIN)
}

/// `value` read as `T`; a failure of the engine otherwise, since the engine built it.
fn read<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, Box<ErrorReport>> {
    serde_json::from_value(value).map_err(|e| {
        internal(&format!(
            "The engine built a value its contract refuses: {e}"
        ))
    })
}

/// A failure of the engine with `message`, as a report.
pub(crate) fn internal(message: &str) -> Box<ErrorReport> {
    Box::new(ErrorReport::single(Error::internal(message)))
}

/// The draft of an event of `P` about no issue and no session.
pub(crate) fn draft<P: Payload + serde::Serialize>(
    actor: &Actor,
    cause: &Cause,
    at: &Timestamp,
    payload: &P,
) -> Map<String, Value> {
    header(
        P::KIND.id(),
        actor,
        None,
        None,
        Some(cause),
        at,
        &json!(payload),
    )
}

/// The draft of an event: its header and its payload, without `seq`, `prev_hash` and `hash`.
pub(crate) fn header(
    kind: &str,
    actor: &Actor,
    session: Option<&wayloop_schemas::value::SessionId>,
    issue: Option<wayloop_schemas::value::IssueNumber>,
    cause: Option<&Cause>,
    at: &Timestamp,
    payload: &Value,
) -> Map<String, Value> {
    // The version of the registered contract of the kind; a kind the registry does not hold has
    // none, and its draft is refused when it is read back.
    let version = wayloop_schemas::contract::EVENTS
        .iter()
        .find(|c| c.name == kind)
        .map(|c| c.version.get());
    let mut event = json!({
        "kind": kind, "schema_version": version, "recorded_at": at, "actor": actor,
        "payload": payload,
    });
    if let Some(session) = session {
        set(&mut event, "session", json!(session));
    }
    if let Some(issue) = issue {
        set(&mut event, "issue", json!(issue));
    }
    if let Some(Value::Object(members)) = cause.map(|c| json!(c)) {
        for (k, v) in members {
            set(&mut event, &k, v);
        }
    }
    if let Value::Object(members) = event {
        members
    } else {
        Map::new()
    }
}

/// `drafts` finished after `last` (R1) and read back through their contracts, so that an event
/// enters the state only after the validation of its payload.
pub(crate) fn finished(
    drafts: Vec<Map<String, Value>>,
    last: Option<&Last>,
) -> Result<Vec<Event<EventPayload>>, Box<ErrorReport>> {
    let limit = LINE_LIMIT;
    let lines = finish(drafts, last, limit)?;
    lines
        .iter()
        .map(|line| {
            serde_json::from_str::<Value>(line.line())
                .map_err(|e| e.to_string())
                .and_then(|v| EventPayload::read(&v).map_err(|e| e.to_string()))
                .map_err(|e| {
                    internal(&format!(
                        "The engine finished an event its contract refuses: {e}"
                    ))
                })
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
