//! The decision of `wayloop init` on its configuration, `genesis` (SPEC-0002 R44, R52, R53, R65,
//! R78; sections The functions of the core, Configuration in the state, Names of a checkout,
//! Limits and budgets, Autonomy profiles; SPEC-0003 R37; task T6a).
//!
//! `genesis` takes the one type of the configuration, [`Configuration`] of `wayloop-schemas`,
//! the type of `wayloop.toml`, with the person who runs the command (review of #56; plan of
//! SPEC-0004, D7; #5): the configuration has no second type in the core.
//!
//! The defaults and minimums of the limits and budgets are one table of the core, [`LimitKey`],
//! [`BudgetKey`] and [`LedgerBudgetKey`]; SPEC-0004 T2 imports it and writes none of its own
//! (plan of SPEC-0004, D7). The policy checks of R52 and R53, the lists made sets with their
//! repeated entries included (#537), are one function, [`checked_policy`], which `genesis` calls
//! and the decision of `run_start_requested` (R45) will call. `wayloop validate` reads the lists
//! `types`, `scopes` and `areas` of the same section with the same functions, through
//! `name_lists`, and applies no other rule of the policy (SPEC-0001 R21; #540). The constant
//! [`ENABLED_AUTONOMY_PROFILES`] is passed as a parameter only at the entry point
//! ([`genesis`]), so that the tests cover both sets without changing it (#372, decided by the
//! maintainer on 2026-11-29, review of #375, item 8).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};
use wayloop_schemas::config::{Configuration, GivenOverride, PolicySection};
use wayloop_schemas::event::kinds::{Canonicalization, HashAlgorithm, LedgerCreated};
use wayloop_schemas::event::machine::{
    GateOverride, LimitsSet, PolicyArea, PolicyRules, PolicySet, TierSkip,
};
use wayloop_schemas::event::values::{FormatVersion, Repeat, SortKey, SortedSet};
use wayloop_schemas::event::{Actor, ActorKind, Cause, Event, EventPayload, Payload};
use wayloop_schemas::hash::Sha256;
use wayloop_schemas::state::{AutonomyProfile, GateKind, RiskTier};
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::validate::Policy;
use wayloop_schemas::value::{
    ActorId, EngineVersion, LedgerId, PathPrefix, PolicyName, ProjectName, ToolName, TrackerHandle,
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
use crate::{Code, Error, ErrorReport, Pointer, Reason};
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

/// The canonical JSON form of the configuration given to `wayloop init`: `configuration` with
/// the person who runs it, `run_by`, at the root. Its SHA-256 is the `input_hash` of every event
/// of `genesis` (R3); every pointer of a refusal is written from the root of `configuration`.
#[must_use]
pub fn given_document(configuration: &Configuration, run_by: &TrackerHandle) -> Value {
    let mut document = json!(configuration);
    set(&mut document, "run_by", json!(run_by));
    document
}

/// What `genesis` returns: the three finished events and the defaults it applied, for
/// `meta.defaults_applied` of the envelope of `wayloop init` (R53).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Genesis {
    /// `ledger_created`, the first `limits_set` and the first `policy_set`, with `seq` 0 to 2.
    pub events: Vec<Event<EventPayload>>,
    /// The drafts of the same events, without `seq`, `prev_hash` and `hash`, which the one writer
    /// finishes and writes in the first segment of the ledger (SPEC-0003 R63).
    pub drafts: Vec<Map<String, Value>>,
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

/// The members of `list`, empty when it is not given: the policy records every list.
fn listed<T: serde::Serialize>(list: Option<&Vec<T>>) -> Value {
    list.map_or_else(|| json!([]), |items| json!(items))
}

/// The set of the list `items`, given at `list` in any order, sorted by key, with the first
/// entry of each key: one helper for every list that the configuration records as a set (R44,
/// R52; #537, decided by the maintainer on 2026-12-27). Each later entry of a key gives one error
/// of `code`, the reason `duplicate`, at its pointer, with the first entry of that key in
/// `pointers`, in the order given; the indices of those entries are returned with the set.
fn set_of<T: SortKey>(
    items: Vec<T>,
    list: &Pointer,
    code: &Code,
    message: &str,
    errors: &mut Vec<Error>,
) -> (SortedSet<T>, Vec<usize>) {
    let (set, repeats) = SortedSet::sorted(items);
    (set, reported(repeats, list, code, message, errors))
}

/// The errors of `repeats`, entries of the list at `list`, each of `code` with the reason
/// `duplicate` at its pointer and the first entry of its key in `pointers`; their indices.
fn reported(
    repeats: Vec<Repeat>,
    list: &Pointer,
    code: &Code,
    message: &str,
    errors: &mut Vec<Error>,
) -> Vec<usize> {
    let repeated = repeats.iter().map(|r| r.index).collect();
    errors.extend(repeats.into_iter().map(|r| {
        Error::new(
            code.clone(),
            message,
            list.join_index(r.index),
            Reason::Duplicate,
        )
        .with_pointers([list.join_index(r.first)])
    }));
    repeated
}

/// Why a repeated entry of a list of the policy is refused, one text for every list.
const ENTRY_DUPLICATE: &str =
    "A list of the policy is a set, and this entry repeats the key of an earlier one.";

/// [`set_of`] for a list of the policy given at `list`: its repeated entries are refused with
/// `policy_entry_duplicate` (R52; #537).
fn policy_set<T: SortKey>(
    items: Vec<T>,
    list: &Pointer,
    errors: &mut Vec<Error>,
) -> (SortedSet<T>, Vec<usize>) {
    set_of(
        items,
        list,
        &codes::POLICY_ENTRY_DUPLICATE,
        ENTRY_DUPLICATE,
        errors,
    )
}

/// The lists of a policy as `policy_set` records them: sets, sorted by key, each key once, the
/// lists nested in an entry included (SPEC-0002 R52, R53; #537, decided by the maintainer on
/// 2026-12-27).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyLists {
    /// The areas, sorted by name, each with its paths sorted.
    pub areas: SortedSet<PolicyArea>,
    /// The skips, sorted by tier, each with its steps sorted.
    pub skips: SortedSet<TierSkip>,
    /// The overrides that waive gate classes, by kind, each with its tiers or categories sorted.
    pub waived_gates: SortedSet<GateOverride>,
    /// The overrides that keep gate classes, by kind, each with its tiers or categories sorted.
    pub kept_gates: SortedSet<GateOverride>,
    /// The prefixes of the security-sensitive paths.
    pub security_sensitive_paths: SortedSet<PathPrefix>,
    /// The names of the required checks.
    pub required_checks: SortedSet<ToolName>,
    /// The names of the checks of `verify`.
    pub verify_checks: SortedSet<ToolName>,
    /// The scopes of commits and pull request titles, which `wayloop validate` reads and
    /// `policy_set` does not record (SPEC-0001 R21; #540, decided by the maintainer on
    /// 2026-12-27).
    pub scopes: SortedSet<PolicyName>,
    /// The types of commits, branches and pull request titles.
    pub types: SortedSet<PolicyName>,
}

/// The set of the list `items` nested in an entry, given at `list`, when it is given, and
/// whether one of its entries repeats (#537).
fn nested_set<T: SortKey + Clone>(
    items: Option<&Vec<T>>,
    list: &Pointer,
    errors: &mut Vec<Error>,
) -> (Option<SortedSet<T>>, bool) {
    items.map_or((None, false), |items| {
        let (set, repeated) = policy_set(items.clone(), list, errors);
        (Some(set), !repeated.is_empty())
    })
}

/// The set of the list `items` of an entry already refused, sorted without a check for repeats:
/// that entry gives one kind of error (#545).
fn unchecked_set<T: SortKey + Clone>(items: Option<&Vec<T>>) -> Option<SortedSet<T>> {
    items.map(|items| SortedSet::sorted(items.clone()).0)
}

/// What an entry of `waived_gates` or `kept_gates` was refused for, so that it gives one kind
/// of error (R52; #537, #545).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    /// The entry is not refused for its shape or a repeat; the checks of its list read it.
    Clean,
    /// A tier or a category of the entry repeats, or the entry repeats the kind of an earlier
    /// one: `policy_entry_duplicate`.
    Repeat,
    /// The entry gives a member that its kind does not take:
    /// `policy_override_member_unexpected`.
    Unexpected,
}

/// The overrides `given` at `list` as the policy records them, each with its tiers and
/// categories made sets (#537): one for each entry given, at its index, with its fault. A
/// member that the kind does not take, `tiers` for a kind other than `merge` or `categories`
/// for a kind other than `question`, is refused with `policy_override_member_unexpected` at the
/// member, the kind in `pointers`, `tiers` before `categories`, and is not recorded; the other
/// lists of that entry are then not checked for repeats, so that the entry gives one kind of
/// error (#545, decided by the maintainer on 2026-12-27).
fn recorded_overrides(
    given: &[GivenOverride],
    list: &Pointer,
    errors: &mut Vec<Error>,
) -> Vec<(GateOverride, Fault)> {
    let mut recorded = Vec::with_capacity(given.len());
    for (i, entry) in given.iter().enumerate() {
        let entry_at = list.join_index(i);
        let takes_tiers = entry.kind == GateKind::Merge;
        let takes_categories = entry.kind == GateKind::Question;
        let unexpected = [
            ("tiers", entry.tiers.is_some() && !takes_tiers),
            (
                "categories",
                entry.categories.is_some() && !takes_categories,
            ),
        ];
        for (member, _) in unexpected.iter().filter(|(_, u)| *u) {
            errors.push(
                Error::new(
                    codes::POLICY_OVERRIDE_MEMBER_UNEXPECTED,
                    format!(
                        "An override of the kind {} does not take {member}.",
                        entry.kind.id()
                    ),
                    entry_at.join(member),
                    Reason::Conflict,
                )
                .with_pointers([entry_at.join("kind")]),
            );
        }
        // The members the kind takes; a member it does not take is not recorded.
        let tiers = entry.tiers.as_ref().filter(|_| takes_tiers);
        let categories = entry.categories.as_ref().filter(|_| takes_categories);
        let (tiers, categories, fault) = if unexpected.iter().any(|(_, u)| *u) {
            (
                unchecked_set(tiers),
                unchecked_set(categories),
                Fault::Unexpected,
            )
        } else {
            let (tiers, tiers_repeat) = nested_set(tiers, &entry_at.join("tiers"), errors);
            let (categories, categories_repeat) =
                nested_set(categories, &entry_at.join("categories"), errors);
            let fault = if tiers_repeat || categories_repeat {
                Fault::Repeat
            } else {
                Fault::Clean
            };
            (tiers, categories, fault)
        };
        let item = GateOverride {
            kind: entry.kind,
            tiers,
            categories,
        };
        recorded.push((item, fault));
    }
    recorded
}

/// The set of the overrides `recorded` of the list at `list`, by kind, and their faults: a
/// repeat of a kind is refused with `policy_entry_duplicate`, except on an entry already refused
/// with `policy_override_member_unexpected` (#545).
fn override_set(
    recorded: Vec<(GateOverride, Fault)>,
    list: &Pointer,
    errors: &mut Vec<Error>,
) -> (SortedSet<GateOverride>, Vec<GateOverride>, Vec<Fault>) {
    let (entries, mut faults): (Vec<GateOverride>, Vec<Fault>) = recorded.into_iter().unzip();
    let (set, repeats) = SortedSet::sorted(entries.clone());
    let repeats: Vec<Repeat> = repeats
        .into_iter()
        .filter(|r| faults.get(r.index) != Some(&Fault::Unexpected))
        .collect();
    let repeated = reported(
        repeats,
        list,
        &codes::POLICY_ENTRY_DUPLICATE,
        ENTRY_DUPLICATE,
        errors,
    );
    for index in repeated {
        if let Some(fault) = faults.get_mut(index) {
            *fault = Fault::Repeat;
        }
    }
    (set, entries, faults)
}

/// The section of the project in the configuration, and its key of the name (SPEC-0002, Names
/// of a checkout; SPEC-0004, section Configuration).
pub(crate) const PROJECT: &str = "project";
/// The key of the name of the project in its section.
pub(crate) const PROJECT_NAME: &str = "name";
/// The section of the token budgets.
pub(crate) const BUDGETS: &str = "budgets";
/// The key of the checks of `verify` in the section of the policy.
pub(crate) const VERIFY_CHECKS: &str = "verify_checks";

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
/// The member of the types of commits, branches and pull request titles (#529).
pub(crate) const TYPES: &str = "types";
/// The member of the scopes of commits and pull request titles (#540).
pub(crate) const SCOPES: &str = "scopes";
/// The member of the areas of the policy.
pub(crate) const AREAS: &str = "areas";
/// The member of the skips of the policy.
pub(crate) const SKIPS: &str = "skips";
/// The member of the required checks of the policy.
pub(crate) const REQUIRED_CHECKS: &str = "required_checks";

/// The section of the policy, the root of the pointers of its members.
pub(crate) const POLICY: &str = "policy";

/// The members of the policy that have a default, with their defaults under `enabled` (R53):
/// the one source of those defaults, read by `genesis` and by `config show`, which lists them
/// with the source `default` (SPEC-0004 R33; review of #56, S5). `scopes` is the one member that
/// `genesis` neither records nor lists: `config show` lists it and `wayloop validate` applies
/// it (SPEC-0001 R21; #540, decided by the maintainer on 2026-12-27).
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
    /// The types of the default policy (SPEC-0021 R1), sorted by code point as the recorded
    /// policy holds them: the list a `branch_type` is checked against at a claim (#529, decided
    /// by the maintainer on 2026-12-26).
    pub types: Vec<PolicyName>,
    /// The scopes of the default policy (SPEC-0021 R1), sorted by code point: not a default of
    /// `genesis` (#540).
    pub scopes: Vec<PolicyName>,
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
            types: crate::policy::default_types(),
            scopes: crate::policy::default_scopes(),
        }
    }

    /// Each default as the member of the policy it fills, in byte order of the members.
    pub(crate) fn members(&self) -> [(&'static str, Value); 6] {
        [
            (AUTONOMY_PROFILE, json!(self.profile)),
            (KEPT_GATES, json!(self.kept)),
            (SCOPES, json!(self.scopes)),
            (SECURITY_SENSITIVE_PATHS, json!(self.sensitive)),
            (TYPES, json!(self.types)),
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
/// `question`, each with the pointer of the token that names it from `entry`, as written (#537).
fn named_classes(entry: &GivenOverride, entry_at: &Pointer) -> Vec<(GateClass, Pointer)> {
    match entry.kind {
        GateKind::Merge => entry
            .tiers
            .iter()
            .flatten()
            .enumerate()
            .map(|(i, t)| (GateClass::Merge(*t), entry_at.join("tiers").join_index(i)))
            .collect(),
        GateKind::Question => entry
            .categories
            .iter()
            .flatten()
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

/// The policy whose autonomy members are resolved (`profile`, `waived`, `kept`, `sensitive`)
/// and whose `types` are resolved, checked under R52 and R53 with the enabled profiles
/// `enabled`, in one pass: the lists made sets in the order of R52, each nested list of an entry
/// just before its list, every repeated entry refused with `policy_entry_duplicate` (#537,
/// decided by the maintainer on 2026-12-27), and every member of an override that its kind does
/// not take refused with `policy_override_member_unexpected` at the place of its entry (#545,
/// decided by the maintainer on 2026-12-27); then the skips, each entry of `waived_gates` refused
/// for neither with only its first failing check (floor, R65, conflict with `kept_gates`),
/// the profile, the project file, `verify_checks`, the order of the merge tiers over the entries
/// that passed, and the types. The scopes are read from `policy` as given, since they have no
/// default at `genesis`, and are only made a set (#540). Pointers are written from `/policy`,
/// to the lists as given. The one function of these rules, which `genesis` calls and the
/// decision of `run_start_requested` will call (R45); it returns the lists as the policy
/// records them, and the errors.
#[must_use]
pub fn checked_policy(
    policy: &PolicySection,
    profile: AutonomyProfile,
    waived: &[GivenOverride],
    kept: &[GivenOverride],
    sensitive: &[PathPrefix],
    types: &[PolicyName],
    enabled: &[AutonomyProfile],
) -> (PolicyLists, Vec<Error>) {
    let mut errors = Vec::new();
    let list = |member: &str| at(&[POLICY, member]);
    let (lists, overrides) = lists_of(policy, waived, kept, sensitive, types, &mut errors);
    for (i, skip) in policy.skips.iter().flatten().enumerate() {
        for (j, step) in skip.steps.iter().enumerate() {
            if *step != IssueStep::CounterReview {
                errors.push(
                    Error::new(
                        codes::POLICY_SKIP_NOT_ALLOWED,
                        format!("A policy may skip only counter_review, not {}.", step.id()),
                        list(SKIPS).join_index(i).join("steps").join_index(j),
                        Reason::Enum,
                    )
                    .with_expected([IssueStep::CounterReview.id()]),
                );
            }
        }
    }
    errors.extend(overlapping_areas(
        policy.areas.as_deref().unwrap_or_default(),
    ));
    let passed = entry_errors(
        waived,
        &overrides.waived,
        &overrides.skipped,
        &overrides.kept,
        enabled,
        &mut errors,
    );
    if !enabled.contains(&profile) {
        errors.push(
            Error::new(
                codes::POLICY_WAIVER_NOT_ALLOWED,
                format!(
                    "This version of the engine does not enable the profile {}.",
                    profile.id()
                ),
                list(AUTONOMY_PROFILE),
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
                list(SECURITY_SENSITIVE_PATHS),
                Reason::Missing,
            )
            .with_expected([PROJECT_FILE]),
        );
    }
    if policy.verify_checks.as_ref().is_none_or(Vec::is_empty) {
        errors.push(Error::new(
            wayloop_schemas::VERIFY_CHECKS_EMPTY,
            "The policy names no check for verify.",
            list(VERIFY_CHECKS),
            Reason::Missing,
        ));
    }
    errors.extend(unordered(
        profile,
        &passed,
        &overrides.kept,
        &overrides.waived,
        &list(WAIVED_GATES),
        &list(KEPT_GATES),
    ));
    errors.extend(types_empty(types));
    (lists, errors)
}

/// The refusal of a policy whose `types` hold no type, at `/policy/types` (R53; #529): one
/// condition, one code, for `wayloop init` and for the policy that `wayloop validate` reads.
fn types_empty(types: &[PolicyName]) -> Option<Error> {
    types.is_empty().then(|| {
        Error::new(
            codes::POLICY_TYPES_EMPTY,
            "The policy names no type of commits and branches.",
            at(&[POLICY, TYPES]),
            Reason::Missing,
        )
    })
}

/// The lists of the policy that `wayloop validate` reads, `areas` with the `paths` of each
/// area, `scopes` and `types`, made sets by [`lists_of`], the function of `wayloop init`, as it
/// is, with their errors in the order of R52: `policy_entry_duplicate` for each repeated entry,
/// then `policy_types_empty` (SPEC-0001 R21, Project policy; #540, decided by the maintainer on
/// 2026-12-27 and 2026-12-28). `scopes` and `types` are the lists in force, given or filled by
/// their default. No other rule of `wayloop init` is applied: the other lists are not read.
#[must_use]
fn name_lists(
    areas: Option<&Vec<PolicyArea>>,
    scopes: &[PolicyName],
    types: &[PolicyName],
) -> (PolicyLists, Vec<Error>) {
    let read = PolicySection {
        areas: areas.cloned(),
        scopes: Some(scopes.to_vec()),
        ..PolicySection::default()
    };
    let mut errors = Vec::new();
    let (lists, _) = lists_of(&read, &[], &[], &[], types, &mut errors);
    errors.extend(types_empty(types));
    (lists, errors)
}

/// The errors of the lists of `policy`, the policy of the input of `wayloop validate`, under
/// the rules of a set: `policy_entry_duplicate` for each repeated area, scope and type, in that
/// order, with the one helper of R52, then `policy_types_empty`, at the pointers of the input,
/// `/policy/<member>/<i>` (SPEC-0001 R21, AC46; #540, decided by the maintainer on 2026-12-28).
/// The lists are not sorted: a policy of the input keeps the order given.
#[must_use]
pub(crate) fn given_policy_errors(policy: &Policy) -> Vec<Error> {
    let mut errors = Vec::new();
    let lists = [
        (AREAS, &policy.areas),
        (SCOPES, &policy.scopes),
        (TYPES, &policy.types),
    ];
    for (member, names) in lists {
        let _ = policy_set(names.clone(), &at(&[POLICY, member]), &mut errors);
    }
    errors.extend(types_empty(&policy.types));
    errors
}

/// The entry of `meta.defaults_applied` of the default `value` of the member `member` of the
/// policy, at `/policy/<member>` with the reason [`ENGINE_DEFAULT`]: the one form of a default
/// of the policy, for `wayloop init` and `wayloop validate` (R53; SPEC-0001 R21); none for null.
fn policy_default(member: &str, value: Value) -> Option<DefaultApplied> {
    DefaultApplied::new(at(&[POLICY, member]), value, ENGINE_DEFAULT)
}

/// The policy of a project as `wayloop validate` reads it, with the defaults it took (SPEC-0001
/// R21; #540).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectPolicy {
    /// The types, the scopes and the names of the areas, each sorted by code point.
    pub(crate) policy: Policy,
    /// The default of each list the project does not give, `scopes` before `types`, each at
    /// `/policy/<member>` with the reason `engine_default`; the areas have no default.
    pub(crate) defaults: Vec<DefaultApplied>,
}

/// The policy of the project whose effective configuration holds `section`, a section `policy`
/// with at least one key given by a layer (SPEC-0001 R21; Project policy, The lists of the
/// project policy; #540, decided by the maintainer on 2026-12-27 and 2026-12-28): `types` and
/// `scopes` as given, or else their default list, reported; the names of `areas`, none when no
/// area is given; each list made a set by the functions of `wayloop init`.
///
/// # Errors
///
/// The errors of the lists, in the order of SPEC-0002 R52: `policy_entry_duplicate` for each
/// repeated path of an area, area, scope and type, then `policy_types_empty`.
pub(crate) fn of_project(section: &PolicySection) -> Result<ProjectPolicy, Vec<Error>> {
    let mut defaults = Vec::new();
    let mut in_force = |given: Option<&Vec<PolicyName>>, member: &str, default: fn() -> Vec<_>| {
        given.cloned().unwrap_or_else(|| {
            let names = default();
            defaults.extend(policy_default(member, json!(names)));
            names
        })
    };
    let scopes = in_force(
        section.scopes.as_ref(),
        SCOPES,
        crate::policy::default_scopes,
    );
    let types = in_force(section.types.as_ref(), TYPES, crate::policy::default_types);
    let (lists, errors) = name_lists(section.areas.as_ref(), &scopes, &types);
    if !errors.is_empty() {
        return Err(errors);
    }
    let areas = lists.areas.into_items().into_iter().map(|a| a.name);
    Ok(ProjectPolicy {
        policy: Policy {
            types: lists.types.into_items(),
            scopes: lists.scopes.into_items(),
            areas: areas.collect(),
        },
        defaults,
    })
}

/// The overrides of a policy entry by entry, at the index given, their lists made sets: what
/// the checks of the entries of R52 read beside the lists as given (#537).
struct Overrides {
    /// The entries of `waived_gates`.
    waived: Vec<GateOverride>,
    /// For each entry of `waived_gates`, whether it is already refused: it repeats a kind, a
    /// tier or a category (#537), or gives a member its kind does not take (#545).
    skipped: Vec<bool>,
    /// The entries of `kept_gates`.
    kept: Vec<GateOverride>,
}

/// The lists of the policy made sets, in the order of R52, each nested list of an entry just
/// before its list, every repeated entry refused with `policy_entry_duplicate` (#537) and every
/// member an override does not take with `policy_override_member_unexpected` (#545); and the
/// overrides entry by entry.
fn lists_of(
    policy: &PolicySection,
    waived: &[GivenOverride],
    kept: &[GivenOverride],
    sensitive: &[PathPrefix],
    types: &[PolicyName],
    errors: &mut Vec<Error>,
) -> (PolicyLists, Overrides) {
    let list = |member: &str| at(&[POLICY, member]);
    let mut areas = Vec::new();
    for (i, area) in policy.areas.iter().flatten().enumerate() {
        let paths_at = list(AREAS).join_index(i).join("paths");
        let (paths, _) = policy_set(area.paths.clone(), &paths_at, errors);
        areas.push(PolicyArea {
            paths: paths.into_items(),
            ..area.clone()
        });
    }
    let (areas, _) = policy_set(areas, &list(AREAS), errors);
    let mut skips = Vec::new();
    for (i, skip) in policy.skips.iter().flatten().enumerate() {
        let steps_at = list(SKIPS).join_index(i).join("steps");
        let (steps, _) = policy_set(skip.steps.clone(), &steps_at, errors);
        skips.push(TierSkip {
            tier: skip.tier,
            steps: steps.into_items(),
        });
    }
    let (skips, _) = policy_set(skips, &list(SKIPS), errors);
    let waived_at = list(WAIVED_GATES);
    let waived_recorded = recorded_overrides(waived, &waived_at, errors);
    let (waived_gates, waived_entries, faults) = override_set(waived_recorded, &waived_at, errors);
    let skipped: Vec<bool> = faults.iter().map(|f| *f != Fault::Clean).collect();
    let kept_at = list(KEPT_GATES);
    let kept_recorded = recorded_overrides(kept, &kept_at, errors);
    let (kept_gates, kept_entries, _) = override_set(kept_recorded, &kept_at, errors);
    let (security_sensitive_paths, _) =
        policy_set(sensitive.to_vec(), &list(SECURITY_SENSITIVE_PATHS), errors);
    let (required_checks, _) = policy_set(
        policy.required_checks.clone().unwrap_or_default(),
        &list(REQUIRED_CHECKS),
        errors,
    );
    let (verify_checks, _) = policy_set(
        policy.verify_checks.clone().unwrap_or_default(),
        &list(VERIFY_CHECKS),
        errors,
    );
    let (scopes, _) = policy_set(
        policy.scopes.clone().unwrap_or_default(),
        &list(SCOPES),
        errors,
    );
    let (types_set, _) = policy_set(types.to_vec(), &list(TYPES), errors);
    let lists = PolicyLists {
        areas,
        skips,
        waived_gates,
        kept_gates,
        security_sensitive_paths,
        required_checks,
        verify_checks,
        scopes,
        types: types_set,
    };
    let overrides = Overrides {
        waived: waived_entries,
        skipped,
        kept: kept_entries,
    };
    (lists, overrides)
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
/// first failing check (floor, R65, conflict with `kept_gates`); the entries that passed. `given`
/// names the tokens where the person wrote them, `recorded` holds the same entries with their
/// lists made sets, and an entry marked in `skipped` has its earlier errors only: one that
/// repeats a kind, a tier or a category, `policy_entry_duplicate` (#537), or one that gives a
/// member its kind does not take, `policy_override_member_unexpected` (#545).
fn entry_errors(
    given: &[GivenOverride],
    recorded: &[GateOverride],
    skipped: &[bool],
    kept: &[GateOverride],
    enabled: &[AutonomyProfile],
    errors: &mut Vec<Error>,
) -> Vec<GateOverride> {
    let waived_at = at(&[POLICY, WAIVED_GATES]);
    let kept_at = at(&[POLICY, KEPT_GATES]);
    let mut passed: Vec<GateOverride> = Vec::new();
    let entries = given.iter().zip(recorded).zip(skipped).enumerate();
    for (i, ((entry, recorded), skip)) in entries {
        if *skip {
            continue;
        }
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
        passed.push(recorded.clone());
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
pub(crate) fn project_name(given: Option<&str>) -> Result<ProjectName, Box<Error>> {
    let pointer = at(&[PROJECT, PROJECT_NAME]);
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
    let given = configuration.approvers.clone().unwrap_or_default();
    let empty = given.is_empty();
    let (approvers, _) = set_of(
        given,
        &at(&["approvers"]),
        &codes::APPROVER_DUPLICATE,
        "The approvers hold one handle twice.",
        errors,
    );
    if empty {
        errors.push(Error::new(
            codes::APPROVERS_EMPTY,
            "The configuration names no approver.",
            at(&["approvers"]),
            Reason::Missing,
        ));
    }
    let (given_limits, given_budgets, given_ledger) = (
        json!(configuration.limits),
        json!(configuration.budgets),
        json!(configuration.ledger_budgets),
    );
    let mut limits = Map::new();
    for key in LimitKey::ALL {
        let (default, minimum) = key.bounds();
        let given = given_limits.get(key.id()).and_then(Value::as_u64);
        let pointer = at(&["limits", key.id()]);
        if let Some(v) = bounded(given, Some(default), minimum, pointer, defaults, errors) {
            limits.insert(key.id().to_owned(), v.into());
        }
    }
    let mut budgets = Map::new();
    let mut missing = Vec::new();
    for key in BudgetKey::ALL {
        let pointer = at(&[BUDGETS, key.id()]);
        let given = given_budgets.get(key.id()).and_then(Value::as_u64);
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
                at(&[BUDGETS, key.id()]),
                Reason::Missing,
            )
            .with_expected(missing.iter().map(|k| k.id())),
        );
    }
    let mut ledger = Map::new();
    let mut valid: BTreeMap<LedgerBudgetKey, u64> = BTreeMap::new();
    for key in LedgerBudgetKey::ALL {
        let pointer = at(&["ledger_budgets", key.id()]);
        let given = given_ledger.get(key.id()).and_then(Value::as_u64);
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
        "approvers": approvers,
        "limits": limits,
        (BUDGETS): budgets,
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
    let p = configuration.policy.clone().unwrap_or_default();
    let p = &p;
    let fallback = PolicyDefaults::of(enabled);
    let mut default = |key: &str, value: Value| defaults.extend(policy_default(key, value));
    let profile = p.autonomy_profile.unwrap_or_else(|| {
        default(AUTONOMY_PROFILE, json!(fallback.profile));
        fallback.profile
    });
    let given = |list: &[GateOverride]| list.iter().map(GivenOverride::from).collect::<Vec<_>>();
    let waived = p.waived_gates.clone().unwrap_or_else(|| {
        default(WAIVED_GATES, json!(fallback.waived));
        given(&fallback.waived)
    });
    let kept = p.kept_gates.clone().unwrap_or_else(|| {
        default(KEPT_GATES, json!(fallback.kept));
        given(&fallback.kept)
    });
    let sensitive = p.security_sensitive_paths.clone().unwrap_or_else(|| {
        default(SECURITY_SENSITIVE_PATHS, json!(fallback.sensitive));
        fallback.sensitive.clone()
    });
    let types = p.types.clone().unwrap_or_else(|| {
        default(TYPES, json!(fallback.types));
        fallback.types.clone()
    });
    let (lists, found) = checked_policy(p, profile, &waived, &kept, &sensitive, &types, enabled);
    errors.extend(found);
    json!({
        (AREAS): lists.areas, "path_tiers": listed(p.path_tiers.as_ref()), (SKIPS): lists.skips,
        (AUTONOMY_PROFILE): profile, (WAIVED_GATES): lists.waived_gates,
        (KEPT_GATES): lists.kept_gates,
        (SECURITY_SENSITIVE_PATHS): lists.security_sensitive_paths,
        (REQUIRED_CHECKS): lists.required_checks, (VERIFY_CHECKS): lists.verify_checks,
        (TYPES): lists.types,
    })
}

/// The decision of `wayloop init` (R53; section The functions of the core): the configuration
/// checked in one pass (R44, R52, R53, Names of a checkout, SPEC-0003 R37), then `ledger_created`,
/// the first `limits_set` and the first `policy_set`, finished with `seq` 0, 1 and 2, every
/// `recorded_at` equal to `at`, each caused by the `input_hash` of the configuration given
/// ([`given_document`], R3). `configuration` is the effective configuration with only the keys a
/// layer gives, so that every key it leaves out takes its default here and is listed;
/// `run_by` is the person who runs the command, the approver of the first revision. `enabled` is
/// [`ENABLED_AUTONOMY_PROFILES`] at the entry point.
///
/// # Errors
///
/// The report of every error of the configuration, and nothing recorded; or a failure of the
/// engine when an event it built is refused by its own contract.
pub fn genesis(
    configuration: &Configuration,
    run_by: &TrackerHandle,
    ledger_id: LedgerId,
    at: &Timestamp,
    enabled: &[AutonomyProfile],
) -> Result<Genesis, Box<ErrorReport>> {
    let mut defaults = Vec::new();
    let mut errors = Vec::new();
    let name = project_name(
        configuration
            .project
            .as_ref()
            .and_then(|p| p.name.as_deref()),
    );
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
        canonical_json(&given_document(configuration, run_by)).as_bytes(),
    ));
    let cause = Cause::Command { input_hash };
    let person = Actor {
        kind: ActorKind::Person,
        id: ActorId::new(run_by.as_str()),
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
    set(&mut limits_set, "approved_by", json!(run_by));
    let limits_set: LimitsSet = read(limits_set)?;
    let policy_set = PolicySet {
        policy_revision: revision,
        rules,
        approved_by: run_by.clone(),
        gate: None,
    };
    let drafts = vec![
        draft::<LedgerCreated>(&engine, &cause, at, &created),
        draft::<LimitsSet>(&person, &cause, at, &limits_set),
        draft::<PolicySet>(&person, &cause, at, &policy_set),
    ];
    let events = finished(drafts.clone(), None)?;
    Ok(Genesis {
        events,
        drafts,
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
