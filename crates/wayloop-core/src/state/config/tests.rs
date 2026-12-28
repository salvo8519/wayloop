//! The tests of `genesis` and of the policy checks of R52 (task T6a, Tests first): AC52, AC53,
//! AC62, AC63 (its `wayloop init` clause), AC64 (its `wayloop init` clauses), AC93 (its
//! `genesis` clauses) and AC108 (its `wayloop init` clause). Expected values come from the
//! specification.

use serde_json::{Value, json};
use wayloop_schemas::event::{Cause, EventPayload};
use wayloop_schemas::state::{AutonomyProfile, GateKind, QuestionCategory, RiskTier};
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::{LedgerId, PathPrefix, PolicyName, ToolName, TrackerHandle};

use super::super::profiles::tests as recorded;
use wayloop_schemas::config::GivenOverride;
use wayloop_schemas::config::{Configuration, PolicySection};

use super::{
    BudgetKey, DEFAULT_SECURITY_SENSITIVE_PATHS, ENABLED_AUTONOMY_PROFILES, Genesis,
    LedgerBudgetKey, LimitKey, genesis,
};
use crate::ErrorReport;
use crate::ledger::encode::genesis_prev_hash;

/// Every profile, as the constant of R65 lists them once SPEC-0023 widens it.
const ALL_PROFILES: &[AutonomyProfile] = &[
    AutonomyProfile::Supervised,
    AutonomyProfile::Critical,
    AutonomyProfile::Delegated,
];

/// The override of `merge` with `tiers`, as a person writes it in the section policy (#537).
fn merge(tiers: &[RiskTier]) -> GivenOverride {
    GivenOverride::from(&recorded::merge(tiers))
}

/// The override of `question` with `categories`, as a person writes it.
fn question(categories: &[QuestionCategory]) -> GivenOverride {
    GivenOverride::from(&recorded::question(categories))
}

/// The override of `kind` alone, as a person writes it.
fn kind(kind: GateKind) -> GivenOverride {
    GivenOverride::from(&recorded::kind(kind))
}

fn handle(text: &str) -> TrackerHandle {
    serde_json::from_value(json!(text)).unwrap()
}

fn at() -> Timestamp {
    serde_json::from_value(json!("2027-01-15T09:00:00Z")).unwrap()
}

fn ledger_id() -> LedgerId {
    serde_json::from_value(json!("5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54")).unwrap()
}

/// The person who runs `wayloop init` in these tests, the approver of the first revision.
pub(crate) fn run_by() -> TrackerHandle {
    handle("@salvo8519")
}

/// A valid configuration: approvers, every budget, `verify_checks`, no limit and no member of
/// the autonomy, in the one type of the configuration (plan of SPEC-0004, D7).
pub(crate) fn valid() -> Configuration {
    let budgets: serde_json::Map<String, Value> = BudgetKey::ALL
        .iter()
        .map(|k| (k.id().to_owned(), json!(1_000_000)))
        .collect();
    Configuration {
        project: serde_json::from_value(json!({"name": "wayloop"})).unwrap(),
        approvers: Some(vec![run_by()]),
        budgets: serde_json::from_value(Value::Object(budgets)).unwrap(),
        policy: Some(PolicySection {
            verify_checks: Some(vec![ToolName::new("rust")]),
            ..PolicySection::default()
        }),
        ..Configuration::default()
    }
}

/// `c` with the key `section.key` set to `value`, through the JSON form of the configuration, so
/// that the tests name a key by its spelling, the one of the table of the core.
pub(crate) fn with_key(c: &Configuration, section: &str, key: &str, value: u64) -> Configuration {
    let mut document = json!(c);
    let members = document.as_object_mut().unwrap();
    let section = members
        .entry(section.to_owned())
        .or_insert_with(|| json!({}));
    section
        .as_object_mut()
        .unwrap()
        .insert(key.to_owned(), json!(value));
    serde_json::from_value(document).unwrap()
}

fn run(c: &Configuration) -> Result<Genesis, Box<ErrorReport>> {
    genesis(c, &run_by(), ledger_id(), &at(), ENABLED_AUTONOMY_PROFILES)
}

fn run_with(c: &Configuration, enabled: &[AutonomyProfile]) -> Result<Genesis, Box<ErrorReport>> {
    genesis(c, &run_by(), ledger_id(), &at(), enabled)
}

/// The errors of a refusal as `(code, reason, pointer)`.
fn refused(result: Result<Genesis, Box<ErrorReport>>) -> Vec<(String, String, String)> {
    let report = result.expect_err("the configuration is refused");
    let value = serde_json::to_value(&report).unwrap();
    value["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["code"].as_str().unwrap().to_owned(),
                e["reason"].as_str().unwrap().to_owned(),
                e["pointer"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// The code, the pointer and the pointers of each error of a refusal.
fn located(errors: &[Value]) -> Vec<(Value, Value, Value)> {
    errors
        .iter()
        .map(|e| {
            (
                e["code"].clone(),
                e["pointer"].clone(),
                e["pointers"].clone(),
            )
        })
        .collect()
}

/// The errors of a refusal as JSON.
fn report_of(result: Result<Genesis, Box<ErrorReport>>) -> Vec<Value> {
    let report = result.expect_err("the configuration is refused");
    serde_json::to_value(&report).unwrap()["errors"]
        .as_array()
        .unwrap()
        .clone()
}

fn payload(g: &Genesis, index: usize) -> Value {
    let event = &g.events[index];
    serde_json::to_value(&event.payload).unwrap()
}

fn defaults(g: &Genesis) -> Vec<String> {
    g.defaults_applied
        .iter()
        .map(|d| {
            serde_json::to_value(d).unwrap()["pointer"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

fn with_policy(change: impl FnOnce(&mut PolicySection)) -> Configuration {
    let mut c = valid();
    change(c.policy.get_or_insert_with(PolicySection::default));
    c
}

#[test]
fn ac53_genesis_returns_three_chained_events_with_the_cause_of_the_configuration() {
    let g = run(&valid()).unwrap();
    let kinds: Vec<&str> = g.events.iter().map(|e| e.kind.id()).collect();
    assert_eq!(kinds, ["ledger_created", "limits_set", "policy_set"]);
    let seqs: Vec<u64> = g.events.iter().map(|e| e.seq.get()).collect();
    assert_eq!(seqs, [0, 1, 2]);
    assert_eq!(g.events[0].prev_hash, genesis_prev_hash());
    assert_eq!(g.events[1].prev_hash, g.events[0].hash);
    assert_eq!(g.events[2].prev_hash, g.events[1].hash);
    let causes: Vec<&Option<Cause>> = g.events.iter().map(|e| &e.cause).collect();
    assert!(matches!(causes[0], Some(Cause::Command { .. })));
    assert!(causes.iter().all(|c| *c == causes[0]));
    assert!(g.events.iter().all(|e| e.recorded_at == at()));
    assert!(matches!(g.events[2].payload, EventPayload::PolicySet(_)));
}

#[test]
fn ac53_every_limit_not_given_takes_its_default_and_is_listed() {
    let g = run(&valid()).unwrap();
    let limits = &payload(&g, 1)["limits"];
    assert_eq!(
        limits,
        &json!({"turns_per_issue": 20, "attempts": 3, "same_failure": 2, "executor_retries": 2,
            "lease_minutes": 120, "waived_roadmap_changes": 3, "questions_per_issue": 3,
            "question_min_redo_turns": 3, "checks_wait_minutes": 60})
    );
    let listed = defaults(&g);
    for key in LimitKey::ALL {
        assert!(
            listed.contains(&format!("/limits/{}", key.id())),
            "{}",
            key.id()
        );
    }
}

#[test]
fn ac53_a_given_limit_is_recorded_and_not_listed() {
    let c = with_key(&valid(), "limits", LimitKey::TurnsPerIssue.id(), 7);
    let g = run(&c).unwrap();
    assert_eq!(payload(&g, 1)["limits"]["turns_per_issue"], json!(7));
    assert!(!defaults(&g).contains(&"/limits/turns_per_issue".to_owned()));
}

#[test]
fn ac53_a_budget_not_given_is_refused_with_budget_missing() {
    let mut c = valid();
    let mut budgets = json!(c.budgets);
    budgets
        .as_object_mut()
        .unwrap()
        .remove(BudgetKey::Sprint.id());
    c.budgets = serde_json::from_value(budgets).unwrap();
    let errors = report_of(run(&c));
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["code"], "budget_missing");
    assert_eq!(errors[0]["reason"], "missing");
    assert_eq!(errors[0]["pointer"], "/budgets/sprint");
}

#[test]
fn ac62_retries_of_zero_pass() {
    // A limit or a budget below its minimum cannot be held by the one type of the configuration
    // (its members are positive integers): the resolution of the layers refuses it with
    // `limit_range` before `genesis` runs, which the tests of the command `init` check (#5).
    let c = with_key(&valid(), "limits", LimitKey::ExecutorRetries.id(), 0);
    assert!(run(&c).is_ok());
}

#[test]
fn ac60_of_spec_0003_the_budgets_of_the_ledger_take_their_defaults() {
    let g = run(&valid()).unwrap();
    assert_eq!(
        payload(&g, 1)["ledger_budgets"],
        json!({"handover": 1200, "session": 1500, "issue": 2000, "milestone": 4000})
    );
    let c = with_key(
        &valid(),
        "ledger_budgets",
        LedgerBudgetKey::Issue.id(),
        3_000,
    );
    let g = run(&c).unwrap();
    assert_eq!(payload(&g, 1)["ledger_budgets"]["issue"], json!(3000));
    assert!(!defaults(&g).contains(&"/ledger_budgets/issue".to_owned()));
}

#[test]
fn ac63_an_approver_given_twice_is_refused_with_approver_duplicate() {
    let mut c = valid();
    c.approvers = Some(vec![handle("@maintainer"), handle("@maintainer")]);
    assert_eq!(
        refused(run(&c)),
        [(
            "approver_duplicate".into(),
            "duplicate".into(),
            "/approvers/1".into()
        )]
    );
}

#[test]
fn ac64_a_missing_or_invalid_project_name_is_refused_with_project_name_invalid() {
    let mut c = valid();
    c.project = None;
    assert_eq!(
        refused(run(&c)),
        [(
            "project_name_invalid".into(),
            "missing".into(),
            "/project/name".into()
        )]
    );
    c.project = serde_json::from_value(json!({"name": "Way Loop"})).unwrap();
    let errors = report_of(run(&c));
    assert_eq!(errors[0]["code"], "project_name_invalid");
    assert_eq!(errors[0]["reason"], "syntax");
    assert_eq!(errors[0]["fix"], "way-loop");
    c.project = serde_json::from_value(json!({"name": "---"})).unwrap();
    let errors = report_of(run(&c));
    assert_eq!(errors[0]["reason"], "syntax");
    assert!(errors[0].get("fix").is_none());
}

#[test]
fn ac64_the_project_name_is_recorded_by_the_first_policy_set() {
    let g = run(&valid()).unwrap();
    assert_eq!(payload(&g, 2)["project_name"], "wayloop");
}

#[test]
fn r53_the_types_not_given_are_those_of_the_default_policy_recorded_and_listed() {
    // #529, decided by the maintainer on 2026-12-26: `wayloop init` writes the types of the
    // policy in the first `policy_set`; not given, the types of the default policy (SPEC-0021
    // R1), sorted by code point, listed in `meta.defaults_applied` with `engine_default`.
    let g = run(&valid()).unwrap();
    let mut expected: Vec<&str> = crate::policy::TYPES.to_vec();
    expected.sort_unstable();
    assert_eq!(payload(&g, 2)["types"], json!(expected));
    let listed: Vec<Value> = g
        .defaults_applied
        .iter()
        .map(|d| serde_json::to_value(d).unwrap())
        .filter(|d| d["pointer"] == "/policy/types")
        .collect();
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["reason"], "engine_default");
    assert_eq!(listed[0]["value"], json!(expected));
}

#[test]
fn r53_given_types_are_recorded_and_not_listed() {
    let c = with_policy(|p| {
        p.types = Some(vec![PolicyName::new("feat"), PolicyName::new("fix")]);
    });
    let g = run(&c).unwrap();
    assert_eq!(payload(&g, 2)["types"], json!(["feat", "fix"]));
    assert!(!defaults(&g).contains(&"/policy/types".to_owned()));
}

#[test]
fn r53_a_policy_with_no_type_is_refused_with_policy_types_empty() {
    // #529, decided by the maintainer on 2026-12-26: the types hold at least one type, as
    // `verify_checks` holds one check, refused with a code of their own.
    let c = with_policy(|p| p.types = Some(Vec::new()));
    assert_eq!(
        refused(run(&c)),
        [(
            "policy_types_empty".into(),
            "missing".into(),
            "/policy/types".into()
        )]
    );
}

#[test]
fn ac108_a_policy_without_verify_checks_is_refused() {
    let c = with_policy(|p| p.verify_checks = Some(Vec::new()));
    assert_eq!(
        refused(run(&c)),
        [(
            "verify_checks_empty".into(),
            "missing".into(),
            "/policy/verify_checks".into()
        )]
    );
}

#[test]
fn ac93_genesis_records_the_defaults_of_the_autonomy_of_supervised() {
    let g = run(&valid()).unwrap();
    let policy = payload(&g, 2);
    assert_eq!(policy["autonomy_profile"], "supervised");
    assert_eq!(
        policy["waived_gates"],
        json!([{"kind": "merge", "tiers": ["small"]}])
    );
    assert_eq!(policy["kept_gates"], json!([]));
    let paths = policy["security_sensitive_paths"].as_array().unwrap();
    for required in ["AGENTS.md", "Cargo.toml", "scripts/", "wayloop.toml"] {
        assert!(paths.contains(&json!(required)), "{required}");
    }
    let listed = defaults(&g);
    for pointer in [
        "/policy/autonomy_profile",
        "/policy/waived_gates",
        "/policy/kept_gates",
        "/policy/security_sensitive_paths",
    ] {
        assert_eq!(
            listed.iter().filter(|p| *p == pointer).count(),
            1,
            "{pointer}"
        );
    }
}

#[test]
fn ac93_the_profile_critical_is_refused_while_only_supervised_is_enabled() {
    let c = with_policy(|p| p.autonomy_profile = Some(AutonomyProfile::Critical));
    let errors = report_of(run(&c));
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["code"], "policy_waiver_not_allowed");
    assert_eq!(errors[0]["pointer"], "/policy/autonomy_profile");
}

#[test]
fn ac93_with_the_three_profiles_enabled_the_default_is_delegated_with_nothing_waived() {
    let g = run_with(&valid(), ALL_PROFILES).unwrap();
    let policy = payload(&g, 2);
    assert_eq!(policy["autonomy_profile"], "delegated");
    assert_eq!(policy["waived_gates"], json!([]));
    assert!(defaults(&g).contains(&"/policy/autonomy_profile".to_owned()));
}

#[test]
fn the_default_security_sensitive_paths_are_sorted_each_once_and_hold_the_project_file() {
    assert!(
        DEFAULT_SECURITY_SENSITIVE_PATHS
            .windows(2)
            .all(|w| w[0] < w[1])
    );
    assert!(DEFAULT_SECURITY_SENSITIVE_PATHS.contains(&super::PROJECT_FILE));
}

#[test]
fn ac52_a_skip_of_review_is_refused_with_counter_review_expected() {
    let c = with_policy(|p| {
        p.skips = Some(vec![
            serde_json::from_value(json!({"tier": "substantial", "steps": ["review"]})).unwrap(),
        ]);
    });
    let errors = report_of(run(&c));
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["code"], "policy_skip_not_allowed");
    assert_eq!(errors[0]["reason"], "enum");
    assert_eq!(errors[0]["expected"], json!(["counter_review"]));
}

#[test]
fn ac52_a_waiver_other_than_the_merge_of_small_is_refused_under_supervised_only() {
    let c = with_policy(|p| p.waived_gates = Some(vec![merge(&[RiskTier::Substantial])]));
    let errors = report_of(run(&c));
    assert_eq!(errors[0]["code"], "policy_waiver_not_allowed");
    assert_eq!(errors[0]["reason"], "enum");
    assert_eq!(errors[0]["expected"], json!(["small"]));
    let c = with_policy(|p| p.waived_gates = Some(vec![kind(GateKind::Specification)]));
    assert_eq!(errors_of(&c)[0]["code"], "policy_waiver_not_allowed");
    let c = with_policy(|p| p.autonomy_profile = Some(AutonomyProfile::Delegated));
    assert_eq!(errors_of(&c)[0]["code"], "policy_waiver_not_allowed");
}

fn errors_of(c: &Configuration) -> Vec<Value> {
    report_of(run(c))
}

#[test]
fn ac52_a_waiver_of_the_floor_is_refused_with_the_waivable_classes_under_every_constant() {
    for enabled in [ENABLED_AUTONOMY_PROFILES, ALL_PROFILES] {
        let c = with_policy(|p| p.waived_gates = Some(vec![kind(GateKind::Configuration)]));
        let errors = report_of(run_with(&c, enabled));
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0]["code"], "policy_floor_not_waivable");
        assert_eq!(errors[0]["reason"], "enum");
        assert_eq!(errors[0]["pointer"], "/policy/waived_gates/0/kind");
        if enabled == ENABLED_AUTONOMY_PROFILES {
            assert_eq!(errors[0]["expected"], json!(["merge"]));
        }
        let c = with_policy(|p| {
            p.waived_gates = Some(vec![question(&[QuestionCategory::SecuritySensitiveAction])]);
        });
        let errors = report_of(run_with(&c, enabled));
        assert_eq!(errors.len(), 1, "one error per entry, the floor first");
        assert_eq!(errors[0]["code"], "policy_floor_not_waivable");
        assert_eq!(errors[0]["pointer"], "/policy/waived_gates/0/categories/0");
        if enabled == ENABLED_AUTONOMY_PROFILES {
            assert!(errors[0].get("expected").is_none_or(|e| e == &json!([])));
        }
    }
}

#[test]
fn ac52_accepted_overrides_and_conflicts() {
    let c = with_policy(|p| {
        p.waived_gates = Some(vec![question(&[QuestionCategory::NeedsValidation])]);
    });
    assert!(run_with(&c, ALL_PROFILES).is_ok());
    let c = with_policy(|p| p.kept_gates = Some(vec![kind(GateKind::Configuration)]));
    assert!(run(&c).is_ok());
    let c = with_policy(|p| {
        p.waived_gates = Some(vec![merge(&[RiskTier::Small])]);
        p.kept_gates = Some(vec![merge(&[RiskTier::Small])]);
    });
    let errors = report_of(run(&c));
    assert_eq!(errors[0]["code"], "policy_override_conflict");
    assert_eq!(
        errors[0]["pointers"],
        json!(["/policy/waived_gates/0", "/policy/kept_gates/0"])
    );
}

#[test]
fn ac52_a_policy_without_the_project_file_in_the_sensitive_paths_is_refused() {
    let c = with_policy(|p| p.security_sensitive_paths = Some(vec![PathPrefix::new(".github/")]));
    let errors = report_of(run(&c));
    assert_eq!(errors[0]["code"], "policy_floor_not_waivable");
    assert_eq!(errors[0]["reason"], "missing");
    assert_eq!(errors[0]["expected"], json!(["wayloop.toml"]));
}

#[test]
fn ac52_merge_gates_out_of_the_order_of_tiers_are_refused() {
    let c = with_policy(|p| {
        p.autonomy_profile = Some(AutonomyProfile::Supervised);
        p.waived_gates = Some(vec![merge(&[RiskTier::Contract])]);
    });
    let errors = report_of(run_with(&c, ALL_PROFILES));
    assert_eq!(errors[0]["code"], "policy_merge_gates_unordered");
    assert_eq!(errors[0]["reason"], "conflict");
    let c = with_policy(|p| {
        p.autonomy_profile = Some(AutonomyProfile::Delegated);
        p.kept_gates = Some(vec![merge(&[RiskTier::Small])]);
    });
    let errors = report_of(run_with(&c, ALL_PROFILES));
    assert_eq!(errors[0]["code"], "policy_merge_gates_unordered");
    assert_eq!(errors[0]["pointers"], json!(["/policy/kept_gates/0"]));
}

#[test]
fn ac52_every_error_is_reported_in_one_pass() {
    let c = with_policy(|p| {
        p.verify_checks = Some(Vec::new());
        p.waived_gates = Some(vec![kind(GateKind::Configuration)]);
    });
    let c = with_key(&c, "ledger_budgets", LedgerBudgetKey::Handover.id(), 255);
    let codes: Vec<String> = refused(run(&c)).into_iter().map(|e| e.0).collect();
    assert_eq!(
        codes,
        [
            "limit_range",
            "policy_floor_not_waivable",
            "verify_checks_empty"
        ]
    );
}

#[test]
fn r37_of_spec_0003_a_session_budget_below_the_hand_over_plus_256_is_one_error() {
    let c = with_key(
        &valid(),
        "ledger_budgets",
        LedgerBudgetKey::Handover.id(),
        1_200,
    );
    let c = with_key(&c, "ledger_budgets", LedgerBudgetKey::Session.id(), 1_300);
    let errors = report_of(run(&c));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0]["code"], "limit_range");
    assert_eq!(errors[0]["pointer"], "/ledger_budgets/session");
    assert_eq!(errors[0]["found"], 1300);
}

#[test]
fn r37_of_spec_0003_the_milestone_budget_is_not_compared_with_an_invalid_issue_budget() {
    let c = with_key(&valid(), "ledger_budgets", LedgerBudgetKey::Issue.id(), 100);
    let c = with_key(&c, "ledger_budgets", LedgerBudgetKey::Milestone.id(), 300);
    let pointers: Vec<String> = refused(run(&c)).into_iter().map(|e| e.2).collect();
    assert_eq!(pointers, ["/ledger_budgets/issue"]);
    let c = with_key(
        &valid(),
        "ledger_budgets",
        LedgerBudgetKey::Issue.id(),
        3_000,
    );
    let c = with_key(&c, "ledger_budgets", LedgerBudgetKey::Milestone.id(), 2_500);
    let pointers: Vec<String> = refused(run(&c)).into_iter().map(|e| e.2).collect();
    assert_eq!(pointers, ["/ledger_budgets/milestone"]);
}

#[test]
fn r37_of_spec_0003_a_budget_below_256_tokens_is_refused() {
    let c = with_key(
        &valid(),
        "ledger_budgets",
        LedgerBudgetKey::Handover.id(),
        255,
    );
    let pointers: Vec<String> = refused(run(&c)).into_iter().map(|e| e.2).collect();
    assert_eq!(pointers, ["/ledger_budgets/handover"]);
}

#[test]
fn r19_two_areas_whose_paths_overlap_are_refused_with_area_paths_overlap() {
    let area = |name: &str, paths: &[&str]| {
        serde_json::from_value(json!({"name": name, "paths": paths, "tier": "small"})).unwrap()
    };
    let c = with_policy(|p| {
        p.areas = Some(vec![
            area("core", &["src/", "tests/"]),
            area("docs", &["docs/"]),
            area("engine", &["src/state/"]),
        ]);
    });
    let errors = report_of(run(&c));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0]["code"], "area_paths_overlap");
    assert_eq!(errors[0]["reason"], "conflict");
    assert_eq!(
        errors[0]["pointers"],
        json!(["/policy/areas/0/paths/0", "/policy/areas/2/paths/0"])
    );
    let c = with_policy(|p| {
        p.areas = Some(vec![
            area("core", &["src/", "src/state/"]),
            area("docs", &["docs/"]),
        ]);
    });
    assert!(run(&c).is_ok(), "the paths of one area may nest");
}

/// `valid()` with the members `members` of the policy, given in their JSON form, so that a test
/// writes each list as a person writes it in the project file.
fn with_policy_members(members: &Value) -> Configuration {
    let mut document = json!(valid());
    let policy = document["policy"].as_object_mut().unwrap();
    for (key, value) in members.as_object().unwrap() {
        policy.insert(key.clone(), value.clone());
    }
    serde_json::from_value(document).unwrap()
}

#[test]
fn r53_every_list_of_the_policy_given_out_of_order_is_recorded_sorted() {
    // #537, decided by the maintainer on 2026-12-27: the lists of the policy are sets; the
    // engine sorts them itself, since their order carries no meaning.
    let c = with_policy_members(&json!({
        "required_checks": ["rust", "docs"],
        "verify_checks": ["rust", "docs"],
        "security_sensitive_paths": ["wayloop.toml", ".github/"],
        "areas": [
            {"name": "docs", "paths": ["docs/"], "tier": "small"},
            {"name": "core", "paths": ["src/"], "tier": "substantial"}
        ],
        "skips": [
            {"tier": "substantial", "steps": ["counter_review"]},
            {"tier": "small", "steps": ["counter_review"]}
        ],
        "waived_gates": [
            {"kind": "question", "categories": ["needs_validation"]},
            {"kind": "merge", "tiers": ["small"]}
        ],
        "kept_gates": [{"kind": "specification"}, {"kind": "configuration"}],
        "types": ["fix", "feat"]
    }));
    let g = run_with(&c, ALL_PROFILES).unwrap();
    let policy = payload(&g, 2);
    assert_eq!(policy["required_checks"], json!(["docs", "rust"]));
    assert_eq!(policy["verify_checks"], json!(["docs", "rust"]));
    assert_eq!(
        policy["security_sensitive_paths"],
        json!([".github/", "wayloop.toml"])
    );
    assert_eq!(
        policy["areas"],
        json!([
            {"name": "core", "paths": ["src/"], "tier": "substantial"},
            {"name": "docs", "paths": ["docs/"], "tier": "small"}
        ])
    );
    assert_eq!(
        policy["skips"],
        json!([
            {"tier": "small", "steps": ["counter_review"]},
            {"tier": "substantial", "steps": ["counter_review"]}
        ])
    );
    assert_eq!(
        policy["waived_gates"],
        json!([
            {"kind": "merge", "tiers": ["small"]},
            {"kind": "question", "categories": ["needs_validation"]}
        ])
    );
    assert_eq!(
        policy["kept_gates"],
        json!([{"kind": "configuration"}, {"kind": "specification"}])
    );
    assert_eq!(policy["types"], json!(["feat", "fix"]));
}

#[test]
fn r52_an_entry_given_twice_in_any_list_of_the_policy_is_refused_with_policy_entry_duplicate() {
    // #537, decided by the maintainer on 2026-12-27: an entry given twice, two entries of one
    // key, is refused at the pointer of the later entry, the earlier one in `pointers`, in the
    // one pass of R52; never `internal_error`.
    let area = |name: &str, path: &str| json!({"name": name, "paths": [path], "tier": "small"});
    let skip = |tier: &str| json!({"tier": tier, "steps": ["counter_review"]});
    let cases = [
        ("required_checks", json!(["rust", "docs", "rust"])),
        ("verify_checks", json!(["rust", "docs", "rust"])),
        (
            "security_sensitive_paths",
            json!(["wayloop.toml", ".github/", "wayloop.toml"]),
        ),
        (
            "areas",
            json!([
                area("core", "src/"),
                area("docs", "docs/"),
                area("core", "lib/")
            ]),
        ),
        (
            "skips",
            json!([skip("small"), skip("substantial"), skip("small")]),
        ),
        (
            "waived_gates",
            json!([
                {"kind": "merge", "tiers": ["small"]},
                {"kind": "question", "categories": ["needs_validation"]},
                {"kind": "merge", "tiers": ["small"]}
            ]),
        ),
        (
            "kept_gates",
            json!([
                {"kind": "specification"},
                {"kind": "configuration"},
                {"kind": "specification"}
            ]),
        ),
        ("types", json!(["feat", "fix", "feat"])),
    ];
    for (member, list) in cases {
        let c = with_policy_members(&json!({ member: list }));
        let errors = report_of(run_with(&c, ALL_PROFILES));
        assert_eq!(errors.len(), 1, "{member}: {errors:?}");
        assert_eq!(errors[0]["code"], "policy_entry_duplicate", "{member}");
        assert_eq!(errors[0]["reason"], "duplicate", "{member}");
        assert_eq!(
            errors[0]["pointer"],
            format!("/policy/{member}/2"),
            "{member}"
        );
        assert_eq!(
            errors[0]["pointers"],
            json!([format!("/policy/{member}/0")]),
            "{member}"
        );
    }
}

#[test]
fn r52_every_repeated_entry_is_reported_in_one_pass_with_the_other_errors_of_the_policy() {
    // #537: each later entry of a key gives one error, in the order given, and the checks of
    // R52 still run in the same pass.
    let c = with_policy_members(&json!({
        "types": ["feat", "feat", "fix", "feat"],
        "skips": [{"tier": "small", "steps": ["review"]}]
    }));
    assert_eq!(
        refused(run(&c)),
        [
            (
                "policy_entry_duplicate".into(),
                "duplicate".into(),
                "/policy/types/1".into()
            ),
            (
                "policy_entry_duplicate".into(),
                "duplicate".into(),
                "/policy/types/3".into()
            ),
            (
                "policy_skip_not_allowed".into(),
                "enum".into(),
                "/policy/skips/0/steps/0".into()
            ),
        ]
    );
}

#[test]
fn r53_the_tiers_and_categories_of_an_override_given_out_of_order_are_recorded_sorted() {
    // #537, decided by the maintainer on 2026-12-27: the nested lists of an override are sets
    // too, sorted by the engine.
    let c = with_policy_members(&json!({
        "kept_gates": [
            {"kind": "question", "categories": ["security_sensitive_action", "decision"]},
            {"kind": "merge", "tiers": ["substantial", "contract"]}
        ]
    }));
    let g = run(&c).unwrap();
    assert_eq!(
        payload(&g, 2)["kept_gates"],
        json!([
            {"kind": "merge", "tiers": ["contract", "substantial"]},
            {"kind": "question", "categories": ["decision", "security_sensitive_action"]}
        ])
    );
}

#[test]
fn r52_a_tier_or_a_category_given_twice_in_an_override_is_refused_with_policy_entry_duplicate() {
    // #537: a repeated tier or category is refused at its pointer, the first in `pointers`.
    let c = with_policy_members(&json!({
        "kept_gates": [
            {"kind": "merge", "tiers": ["contract", "substantial", "contract"]},
            {"kind": "question", "categories": ["decision", "decision"]}
        ]
    }));
    let errors = report_of(run(&c));
    let found = located(&errors);
    assert_eq!(
        found,
        [
            (
                json!("policy_entry_duplicate"),
                json!("/policy/kept_gates/0/tiers/2"),
                json!(["/policy/kept_gates/0/tiers/0"])
            ),
            (
                json!("policy_entry_duplicate"),
                json!("/policy/kept_gates/1/categories/1"),
                json!(["/policy/kept_gates/1/categories/0"])
            ),
        ]
    );
    assert!(
        errors.iter().all(|e| e["reason"] == "duplicate"),
        "{errors:?}"
    );
}

#[test]
fn r52_the_checks_of_an_override_point_to_its_entries_as_written() {
    // Review of #543, S5: the lists are sorted for the record, but every pointer of R52 names
    // the entry and the token where the person wrote them.
    let c = with_policy_members(&json!({
        "waived_gates": [{"kind": "merge", "tiers": ["small"]}, {"kind": "configuration"}]
    }));
    assert_eq!(
        refused(run(&c)),
        [(
            "policy_floor_not_waivable".into(),
            "enum".into(),
            "/policy/waived_gates/1/kind".into()
        )]
    );
    let c = with_policy_members(&json!({
        "waived_gates": [
            {"kind": "question", "categories": ["security_sensitive_action", "decision"]}
        ]
    }));
    let pointers: Vec<String> = refused(run_with(&c, ALL_PROFILES))
        .into_iter()
        .map(|e| e.2)
        .collect();
    assert_eq!(pointers, ["/policy/waived_gates/0/categories/0"]);
}

#[test]
fn r52_the_paths_of_an_area_and_the_steps_of_a_skip_are_sets() {
    // #537, decided by the maintainer on 2026-12-27 (review of #543, S6): `areas[].paths` and
    // `skips[].steps` are sorted by the engine, and a repeated entry is refused at its pointer.
    let c = with_policy_members(&json!({
        "areas": [{"name": "core", "paths": ["tests/", "src/"], "tier": "small"}]
    }));
    let g = run(&c).unwrap();
    assert_eq!(
        payload(&g, 2)["areas"],
        json!([{"name": "core", "paths": ["src/", "tests/"], "tier": "small"}])
    );
    let c = with_policy_members(&json!({
        "areas": [{"name": "core", "paths": ["src/", "docs/", "src/"], "tier": "small"}],
        "skips": [{"tier": "small", "steps": ["counter_review", "counter_review"]}]
    }));
    let errors = report_of(run(&c));
    let found = located(&errors);
    assert_eq!(
        found,
        [
            (
                json!("policy_entry_duplicate"),
                json!("/policy/areas/0/paths/2"),
                json!(["/policy/areas/0/paths/0"])
            ),
            (
                json!("policy_entry_duplicate"),
                json!("/policy/skips/0/steps/1"),
                json!(["/policy/skips/0/steps/0"])
            ),
        ]
    );
}

#[test]
fn r52_an_override_with_a_repeat_gets_only_its_duplicate_errors() {
    // Review of #543, N8: one error per entry of `waived_gates`; an entry that repeats a kind, or
    // holds a repeated tier or category, gets only `policy_entry_duplicate`, and the checks
    // that follow read the other entries (proposed by the orchestrator on 2026-12-27).
    let c = with_policy_members(&json!({
        "waived_gates": [{"kind": "configuration"}, {"kind": "configuration"}]
    }));
    assert_eq!(
        refused(run(&c)),
        [
            (
                "policy_entry_duplicate".into(),
                "duplicate".into(),
                "/policy/waived_gates/1".into()
            ),
            (
                "policy_floor_not_waivable".into(),
                "enum".into(),
                "/policy/waived_gates/0/kind".into()
            ),
        ]
    );
    let c = with_policy_members(&json!({
        "waived_gates": [{
            "kind": "question",
            "categories": ["security_sensitive_action", "security_sensitive_action"]
        }]
    }));
    assert_eq!(
        refused(run(&c)),
        [(
            "policy_entry_duplicate".into(),
            "duplicate".into(),
            "/policy/waived_gates/0/categories/1".into()
        )]
    );
}

#[test]
fn r52_a_member_that_the_kind_of_an_override_does_not_take_is_refused() {
    // #545, decided by the maintainer on 2026-12-27: `tiers` on a kind other than `merge`, or
    // `categories` on a kind other than `question`, is refused with
    // `policy_override_member_unexpected` at the member, the reason `conflict` and the kind in
    // `pointers`, never `internal_error`.
    let c = with_policy_members(&json!({
        "kept_gates": [
            {"kind": "specification", "tiers": ["small"]},
            {"kind": "merge", "tiers": ["contract"], "categories": ["decision"]}
        ]
    }));
    let errors = report_of(run(&c));
    assert_eq!(
        located(&errors),
        [
            (
                json!("policy_override_member_unexpected"),
                json!("/policy/kept_gates/0/tiers"),
                json!(["/policy/kept_gates/0/kind"])
            ),
            (
                json!("policy_override_member_unexpected"),
                json!("/policy/kept_gates/1/categories"),
                json!(["/policy/kept_gates/1/kind"])
            ),
        ]
    );
    assert!(
        errors.iter().all(|e| e["reason"] == "conflict"),
        "{errors:?}"
    );
}

#[test]
fn r52_an_override_with_a_member_its_kind_does_not_take_gets_only_that_error() {
    // #545: one kind of error per entry. The entry is reported only with
    // `policy_override_member_unexpected`: its lists are not checked for repeats, a repeat of its
    // kind is not reported on it, and the checks of the entries of `waived_gates` skip it.
    let c = with_policy_members(&json!({
        "waived_gates": [
            {"kind": "merge", "tiers": ["small"]},
            {"kind": "merge", "tiers": ["small", "small"], "categories": ["decision"]},
            {"kind": "configuration", "tiers": ["small"]}
        ]
    }));
    assert_eq!(
        refused(run(&c)),
        [
            (
                "policy_override_member_unexpected".into(),
                "conflict".into(),
                "/policy/waived_gates/1/categories".into()
            ),
            (
                "policy_override_member_unexpected".into(),
                "conflict".into(),
                "/policy/waived_gates/2/tiers".into()
            ),
        ]
    );
}

#[test]
fn r52_the_combinations_of_an_unexpected_member_with_the_other_errors_of_its_list() {
    // Review of #549, S1: the combinations that R52 declares for an entry refused for a member
    // its kind does not take (#545, decided by the maintainer on 2026-12-27).
    let unexpected = |pointer: &str, kind: &str| {
        (
            json!("policy_override_member_unexpected"),
            json!(pointer),
            json!([kind]),
        )
    };
    let duplicate = |pointer: &str, first: &str| {
        (
            json!("policy_entry_duplicate"),
            json!(pointer),
            json!([first]),
        )
    };
    // Two members that the kind does not take: two errors, `tiers` then `categories`.
    let c = with_policy_members(&json!({
        "kept_gates": [{"kind": "specification", "tiers": ["small"], "categories": ["decision"]}]
    }));
    assert_eq!(
        located(&report_of(run(&c))),
        [
            unexpected("/policy/kept_gates/0/tiers", "/policy/kept_gates/0/kind"),
            unexpected(
                "/policy/kept_gates/0/categories",
                "/policy/kept_gates/0/kind"
            ),
        ]
    );
    // The refused entry is the first of its kind: a later entry of that kind is still a
    // repeat, which points to the refused one; the member error, at the place of its entry,
    // comes before the repeats of the list.
    let c = with_policy_members(&json!({
        "kept_gates": [
            {"kind": "specification", "tiers": ["small"]},
            {"kind": "specification"}
        ]
    }));
    assert_eq!(
        located(&report_of(run(&c))),
        [
            unexpected("/policy/kept_gates/0/tiers", "/policy/kept_gates/0/kind"),
            duplicate("/policy/kept_gates/1", "/policy/kept_gates/0"),
        ]
    );
    // A repeat in `kept_gates` before a refused entry of the same kind: the refused entry
    // gets its member error only, the repeat is not reported on it.
    let c = with_policy_members(&json!({
        "kept_gates": [
            {"kind": "configuration"},
            {"kind": "specification"},
            {"kind": "specification", "categories": ["decision"]},
            {"kind": "configuration"}
        ]
    }));
    assert_eq!(
        located(&report_of(run(&c))),
        [
            unexpected(
                "/policy/kept_gates/2/categories",
                "/policy/kept_gates/2/kind"
            ),
            duplicate("/policy/kept_gates/3", "/policy/kept_gates/0"),
        ]
    );
}

#[test]
fn r52_a_kept_override_refused_for_a_member_still_counts_without_it() {
    // Review of #549, N3: an entry of `kept_gates` refused for a member its kind does not take
    // still counts, without that member, in the conflict with `waived_gates`.
    let c = with_policy_members(&json!({
        "kept_gates": [{"kind": "merge", "tiers": ["small"], "categories": ["decision"]}]
    }));
    assert_eq!(
        refused(run(&c)),
        [
            (
                "policy_override_member_unexpected".into(),
                "conflict".into(),
                "/policy/kept_gates/0/categories".into()
            ),
            (
                "policy_override_conflict".into(),
                "conflict".into(),
                "/policy/waived_gates/0".into()
            ),
        ]
    );
}

#[test]
fn r52_scopes_stand_just_before_types_and_are_neither_recorded_nor_listed() {
    // #540, decided by the maintainer on 2026-12-27 and 2026-12-28: `policy.scopes` is a list
    // of R52, just before `types`, so a repeated scope is refused before a repeated type; it
    // is not a member of `policy_set`, and `genesis` lists no default for it.
    let c = with_policy_members(&json!({
        "types": ["feat", "feat"],
        "scopes": ["api", "web", "api"],
    }));
    let pointers: Vec<String> = refused(run(&c)).into_iter().map(|(_, _, p)| p).collect();
    assert_eq!(pointers, ["/policy/scopes/2", "/policy/types/1"]);
    for scopes in [None, Some(json!(["web", "api"]))] {
        let c = with_policy(|p| {
            p.scopes = scopes.map(|s| serde_json::from_value(s).unwrap());
        });
        let g = run(&c).unwrap();
        assert_eq!(payload(&g, 2).get("scopes"), None);
        assert!(!defaults(&g).contains(&"/policy/scopes".to_owned()));
    }
}

#[test]
fn the_lists_validate_reads_are_those_genesis_records_for_the_same_section() {
    // #540, decided by the maintainer on 2026-12-27: one file gives one answer from
    // `wayloop init` and `wayloop validate`, since both read the lists with the same
    // functions. Given out of order, the types and the names of the areas that `validate`
    // reads equal those of the first `policy_set`; with the types not given, both take the
    // default list.
    let sections = [
        json!({
            "types": ["fix", "docs", "feat"],
            "scopes": ["web", "api"],
            "areas": [
                {"name": "web", "paths": ["web/", "assets/"], "tier": "small"},
                {"name": "api", "paths": ["src/"], "tier": "substantial"}
            ],
        }),
        json!({"scopes": ["api"]}),
    ];
    for members in sections {
        let c = with_policy_members(&members);
        let recorded = payload(&run(&c).unwrap(), 2);
        let read = crate::state::config::of_project(c.policy.as_ref().unwrap()).unwrap();
        assert_eq!(json!(read.policy.types), recorded["types"], "{members}");
        let names: Vec<&Value> = recorded["areas"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| &a["name"])
            .collect();
        assert_eq!(json!(read.policy.areas), json!(names), "{members}");
        let mut scopes: Vec<&str> = members["scopes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect();
        scopes.sort_unstable();
        assert_eq!(json!(read.policy.scopes), json!(scopes), "{members}");
    }
    // The errors of a list are the same errors, at the same pointers, from both.
    let c = with_policy_members(&json!({
        "areas": [
            {"name": "api", "paths": ["a/", "a/"], "tier": "small"},
            {"name": "api", "paths": ["b/"], "tier": "small"}
        ],
        "scopes": ["x", "x"],
        "types": ["feat", "feat"],
    }));
    let of_init: Vec<Value> = report_of(run(&c));
    let of_validate: Vec<Value> = crate::state::config::of_project(c.policy.as_ref().unwrap())
        .unwrap_err()
        .iter()
        .map(|e| serde_json::to_value(e).unwrap())
        .collect();
    assert_eq!(of_validate.len(), 4);
    assert_eq!(of_validate, of_init);
}

#[test]
fn a_project_policy_takes_the_default_of_each_list_it_does_not_give_and_no_area() {
    // SPEC-0001 R21, AC42 (#540, decided by the maintainer on 2026-12-27): `scopes` and
    // `types` take their default list on their own, sorted by code point and reported at
    // `/policy/<member>`, `scopes` first; the areas have no default.
    let section = |members: serde_json::Value| -> wayloop_schemas::config::PolicySection {
        serde_json::from_value(members).unwrap()
    };
    let read = super::of_project(&section(json!({"verify_checks": ["unit"]}))).unwrap();
    let (mut types, mut scopes) = (
        crate::policy::TYPES.to_vec(),
        crate::policy::SCOPES.to_vec(),
    );
    types.sort_unstable();
    scopes.sort_unstable();
    assert_eq!(json!(read.policy.types), json!(types));
    assert_eq!(json!(read.policy.scopes), json!(scopes));
    assert_eq!(read.policy.areas, []);
    let listed: Vec<serde_json::Value> = read.defaults.iter().map(|d| json!(d)).collect();
    assert_eq!(
        listed,
        [
            json!({"pointer": "/policy/scopes", "value": scopes, "reason": "engine_default"}),
            json!({"pointer": "/policy/types", "value": types, "reason": "engine_default"}),
        ]
    );
    // A list given is read sorted and is not a default; an empty list of scopes is kept.
    let given = json!({"types": ["fix", "feat"], "scopes": []});
    let read = super::of_project(&section(given)).unwrap();
    assert_eq!(json!(read.policy.types), json!(["feat", "fix"]));
    assert_eq!(read.policy.scopes, []);
    assert_eq!(read.defaults, []);
    // No type is refused as `wayloop init` refuses it.
    let errors = super::of_project(&section(json!({"types": []}))).unwrap_err();
    let [error] = &errors[..] else {
        panic!("{errors:?}");
    };
    assert_eq!(error.code().id(), "policy_types_empty");
    assert_eq!(error.pointer().as_str(), "/policy/types");
}
