//! The contracts of the kinds of event of the slice (plan of SPEC-0002, Event kinds registered
//! by 0.1.0; SPEC-0003, Payloads and Contracts of the ledger; tasks T2b and T2c):
//!
//! - 44 kinds are registered, none of the catalogue outside the slice; that they are the kinds
//!   the plan lists is checked against `plan.md` by `tests/process/test_event_kinds.py`, since a
//!   test of the core reads no file;
//! - an event of every kind, with every member its payload can carry, is accepted by the
//!   snapshot of its contract, by the interpreter and by the oracle, and reads back into its
//!   type giving the same JSON, with no member written `null`;
//! - the schema of each kind holds its kind and its version as constants;
//! - the rules the specifications state for some members: the sorted checks of AC46, the
//!   reasons of `checkout_released`, `model_turns`, the head of the result of `pull_request`, the
//!   conditional members, and the shape of `found` of `result_head_mismatch`;
//! - the members of the autonomy profiles (ADR 0032; task T2c): the overrides with their tiers
//!   and categories, the profile, the security-sensitive paths in the format `path-prefix`, the
//!   members of `gate_waived` by kind, never the kind `configuration`, its resolution from the
//!   table of R62 and its mark `critical` from the table Profiles, the `waiver` of
//!   `artifact_status_changed` never beside `by`, the holds of a waived question without a
//!   gate, and `limits.waived_roadmap_changes` from 0, also alone in a configuration gate;
//! - every member a payload requires is reported `missing` when left out;
//! - each rule that the subset cannot state is refused by the type with the reason `conflict`
//!   (ADR 0030 G1, as amended on 2026-11-28), one case per rule. The first clause of AC46, on
//!   the fixture of SPEC-0003, is tested by `wayloop-cli`, whose tests read files.
// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;

use serde_json::{Value, json};
use wayloop_core::schema::{Schema, contract_schema};
use wayloop_core::{Code, Error, Pointer, Reason};
use wayloop_schemas::contract::{Area, CONTRACTS, Contract, EVENTS, PULL_REQUEST_RESULT, Part};
use wayloop_schemas::event::kinds::{CheckConclusion, ReleaseReason};
use wayloop_schemas::event::refusal_reason;
use wayloop_schemas::hash::CommitSha;
use wayloop_schemas::{HEAD_UNCHANGED, RESULT_HEAD_MISMATCH};

const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const HASH: &str = "abababababababababababababababababababababababababababababababab";
const GATE: &str = "6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d";
const HEAD: &str = "3f1c2a9b7d4e5f60718293a4b5c6d7e8f9012345";
const PREVIOUS_HEAD: &str = "9a8b7c6d5e4f30211203f4e5d6c7b8a9f0e1d2c3";
const MERGE: &str = "c0ffee1234567890abcdef1234567890abcdef12";
const WAIVER: &str = "7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a";

/// A payload of every kind, with every member its type can carry; the conditional members
/// given where their condition holds.
fn payloads() -> Vec<(&'static str, Value)> {
    let file = json!({"file": format!("wayloop/blobs/{HASH}"), "sha256": HASH});
    let limits = json!({
        "turns_per_issue": 20, "attempts": 3, "same_failure": 2, "executor_retries": 0,
        "lease_minutes": 120, "waived_roadmap_changes": 0
    });
    let budgets = json!({"council": 1, "planning": 500_000, "sprint": 3_000_000, "milestone": 0});
    let ledger_budgets =
        json!({"handover": 1200, "session": 1500, "issue": 2000, "milestone": 4000});
    let areas = json!([{"name": "core", "paths": ["crates/wayloop-core/**"], "tier": "contract"}]);
    let budget =
        json!({"scope": {"kind": "milestone", "id": "M1"}, "budget": 10, "provider_tokens": 12});
    vec![
        (
            "approval_recorded",
            json!({"gate": GATE, "decision": "approve", "by": "@example-owner", "proposal_sha256": HASH}),
        ),
        (
            "artifact_status_changed",
            json!({"artifact": "TASK-0001", "from": "approved", "to": "implementing", "by": "@example-owner"}),
        ),
        (
            "artifact_status_changed",
            json!({"artifact": "SPEC-0009", "from": "draft", "to": "approved", "waiver": WAIVER}),
        ),
        (
            "attempt_failed",
            json!({
                "attempt": 2, "source": "verification", "failing_checks": ["clippy", "unit"],
                "note": {"tried": "A cache.", "failed": "unit", "first_error": "assertion failed", "next": "Drop the cache."}
            }),
        ),
        (
            "attempt_failed",
            json!({
                "attempt": 3, "source": "review", "failing_checks": [],
                "uncovered_units": ["0009/R10/AC1", "0009/R6/AC3"],
                "note": {"tried": "A cache.", "failed": "review", "first_error": "uncovered", "next": "Test AC3."}
            }),
        ),
        (
            "branch_changes_observed",
            json!({
                "branch": "feat/12-record-time-entry", "head_sha": HEAD, "part": 1, "parts": 2,
                "paths": ["crates/a.rs", "docs/b.md", "perch\u{e9}.md"]
            }),
        ),
        ("budget_exhausted", budget),
        (
            "budget_restored",
            json!({"scope": {"kind": "sprint", "id": "S03"}, "budget": 20, "provider_tokens": 12}),
        ),
        (
            "checkout_acquired",
            json!({
                "holder": "agent-lane-1", "executor": "claude_code",
                "branch": "feat/12-record-time-entry", "worktree": "wayloop-12",
                "resumed_from": "HANDOVER-12-1"
            }),
        ),
        (
            "checkout_released",
            json!({"holder": "agent-lane-1", "reason": "lease_expired", "lease_ended_at": "2027-01-15T11:00:05Z"}),
        ),
        (
            "coverage_planned",
            json!({"specification": "SPEC-0009", "units": ["0009/R10/AC1", "0009/R6/AC3"]}),
        ),
        (
            "coverage_verdict",
            json!({
                "unit": "0009/R6/AC3", "lens": "proof", "verdict": "needs_validation",
                "citations": [{"role": "test", "file": "tests/record.rs", "line": 4, "end_line": 9}],
                "missing_fact": "The tracker rate limit.", "commit": HEAD, "dirty": false
            }),
        ),
        (
            "coverage_verdict",
            json!({
                "unit": "0009/R6/AC3", "lens": "presence", "verdict": "uncovered",
                "downgrade": "uncited",
                "citations": [{"role": "code", "file": "src/a.rs", "line": 4, "end_line": 4}],
                "commit": HEAD, "dirty": true
            }),
        ),
        (
            "executor_call_recorded",
            json!({
                "role": "implementer", "executor": "claude_code", "model": "model-a",
                "effort": "high", "step": "build", "phase": "delivery", "model_turns": 3,
                "tokens_in": 30000, "tokens_out": 4000, "duration_ms": 176_000,
                "cost_source": "provider_reported",
                "cost": {"cost_micros": 760_000, "currency": "USD"}
            }),
        ),
        (
            "gate_bypassed",
            json!({"gate": GATE, "merge_commit": MERGE}),
        ),
        (
            "gate_opened",
            json!({
                "kind": "configuration", "subject": "configuration",
                "proposal": file,
                "configuration": {
                    "approvers": ["@a-person", "@example-owner"],
                    "limits": {"lease_minutes": 240, "waived_roadmap_changes": 5},
                    "budgets": {"sprint": 4_000_000},
                    "ledger_budgets": {"issue": 2500},
                    "project_name": "wayloop", "areas": areas,
                    "path_tiers": [{"pattern": "schemas/**", "tier": "contract"}],
                    "skips": [{"tier": "small", "steps": ["counter_review"]}],
                    "autonomy_profile": "delegated",
                    "waived_gates": [{"kind": "merge", "tiers": ["small"]}],
                    "kept_gates": [{"kind": "question", "categories": ["decision", "repeated_failure"]}],
                    "security_sensitive_paths": [".github/", "scripts/", "wayloop.toml"],
                    "required_checks": ["rust"]
                }
            }),
        ),
        (
            "gate_opened",
            json!({
                "kind": "question", "subject": "SPEC-0009",
                "question": {
                    "category": "decision", "text": "Which cache?",
                    "options": ["Memory, no cost.", "Disk, one migration."],
                    "recommendation": "Memory, no cost."
                }
            }),
        ),
        (
            "gate_resolved",
            json!({"gate": GATE, "resolution": "approved", "by": "@example-owner"}),
        ),
        (
            "gate_waived",
            json!({
                "kind": "merge", "tier": "small", "profile": "supervised", "critical": false,
                "policy_revision": HASH, "policy_approved_by": "@example-owner"
            }),
        ),
        (
            "gate_waived",
            json!({
                "kind": "specification", "subject": "SPEC-0009", "profile": "critical",
                "critical": false, "policy_revision": HASH, "policy_approved_by": "@example-owner"
            }),
        ),
        (
            "gate_waived",
            json!({
                "kind": "roadmap_change", "subject": "COUNCIL-0001", "proposal": file,
                "profile": "delegated", "critical": false, "policy_revision": HASH,
                "policy_approved_by": "@example-owner"
            }),
        ),
        (
            "gate_waived",
            json!({
                "kind": "question",
                "question": {
                    "category": "decision", "text": "Which cache?",
                    "options": ["Memory, no cost.", "Disk, one migration."],
                    "recommendation": "Memory, no cost."
                },
                "resolution": "recommendation_taken", "profile": "delegated", "critical": true,
                "policy_revision": HASH, "policy_approved_by": "@example-owner"
            }),
        ),
        (
            "gate_withdrawn",
            json!({"gate": GATE, "reason": "review_left"}),
        ),
        (
            "handover_recorded",
            json!({"record": wayloop_schemas::examples::handover(), "late": true}),
        ),
        (
            "input_ignored",
            json!({"input": "pull_request_synchronized", "code": "head_unchanged", "pointer": "/head_sha", "expected": [HEAD]}),
        ),
        ("issue_blocked", json!({"reason": "question", "gate": GATE})),
        ("issue_blocked", json!({"reason": "stopped_by_policy"})),
        ("issue_blocked", json!({"reason": "awaiting_valid_block"})),
        (
            "issue_done",
            json!({"pull_request": 31, "merge_commit": MERGE}),
        ),
        (
            "issue_unblocked",
            json!({"removed": "executor_failure", "resumed_at": "pull_request"}),
        ),
        ("lease_renewed", json!({})),
        (
            "ledger_created",
            json!({
                "ledger_id": "5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54", "format_version": 1,
                "hash_algorithm": "sha256", "canonicalization": "rfc8785",
                "line_limit_bytes": 65536, "min_engine_version": "0.1.0",
                "previous_ledger": {"ledger_id": "00000000-0000-0000-0000-000000000000", "last_hash": HASH}
            }),
        ),
        (
            "limits_set",
            json!({
                "approvers": ["@example-owner"], "limits": limits, "budgets": budgets,
                "ledger_budgets": ledger_budgets, "approved_by": "@example-owner", "gate": GATE
            }),
        ),
        (
            "min_engine_version_raised",
            json!({"min_engine_version": "0.2.0-rc.1", "kind": "ruling_recorded", "schema_version": 1}),
        ),
        (
            "plan_observed",
            json!({
                "previous_plan_sha256": ZEROS, "plan_sha256": HASH, "part": 1, "parts": 1,
                "items": [
                    {"id": "M1", "type": "milestone", "status": "approved", "council_report": "COUNCIL-0001"},
                    {"id": "GATE-0001", "type": "gate", "status": "draft", "subject": "BRIEF-0001", "issue": 4},
                    {"id": "COUNCIL-0001", "type": "council_report", "status": "approved", "brief": "BRIEF-0001"},
                    {"id": "SPEC-0009", "type": "specification", "status": "approved", "units": ["0009/R6/AC3"]},
                    {
                        "id": "TASK-0001", "type": "task", "status": "approved", "issue": 12,
                        "epic": "EPIC-0001", "milestone": "M1", "story": "STORY-0001",
                        "specification": [{"spec": "SPEC-0009", "requirements": ["R6"]}],
                        "depends_on": [], "area": "core"
                    }
                ],
                "sprint": {"id": "S03", "lanes": [{"name": "lane-a", "paths": ["crates/**"], "issues": [12]}]}
            }),
        ),
        (
            "policy_set",
            json!({
                "policy_revision": HASH, "project_name": "wayloop", "areas": areas,
                "path_tiers": [], "skips": [], "autonomy_profile": "supervised",
                "waived_gates": [{"kind": "merge", "tiers": ["small"]}],
                "kept_gates": [
                    {"kind": "merge", "tiers": ["contract", "substantial"]},
                    {"kind": "question", "categories": ["needs_validation", "repeated_failure"]}
                ],
                "security_sensitive_paths": [".github/", "wayloop.toml"],
                "required_checks": ["docs", "rust"], "approved_by": "@example-owner", "gate": GATE
            }),
        ),
        (
            "pull_request_checks_completed",
            json!({
                "number": 31, "head_sha": HEAD, "suite": "5001",
                "checks": [{"name": "docs", "conclusion": "success"}, {"name": "rust", "conclusion": "timed_out"}]
            }),
        ),
        (
            "pull_request_closed",
            json!({"number": 31, "branch": "feat/12-record-time-entry", "head_sha": HEAD, "closed_at": "2027-01-16T09:44:52Z", "occurrence": 1}),
        ),
        (
            "pull_request_merged",
            json!({
                "number": 31, "branch": "feat/12-record-time-entry", "head_sha": HEAD,
                "merge_commit": MERGE, "merged_at": "2027-01-16T09:44:52Z", "merged_by": "@example-owner"
            }),
        ),
        (
            "pull_request_opened",
            json!({"number": 31, "branch": "feat/12-record-time-entry", "head_sha": HEAD, "title": "feat(core): record a time entry [SPEC-0001 R1]"}),
        ),
        (
            "pull_request_reopened",
            json!({"number": 31, "branch": "feat/12-record-time-entry", "head_sha": HEAD, "reopened_at": "2027-01-16T10:00:00Z", "occurrence": 2}),
        ),
        (
            "pull_request_review_submitted",
            json!({"number": 31, "head_sha": HEAD, "reviewer": "@example-owner", "state": "changes_requested"}),
        ),
        (
            "pull_request_synchronized",
            json!({"number": 31, "branch": "feat/12-record-time-entry", "head_sha": PREVIOUS_HEAD, "previous_head_sha": HEAD}),
        ),
        (
            "question_answered",
            json!({"gate": GATE, "text": "Retry once.", "option": "retry", "question_id": "Q2", "by": "@example-owner"}),
        ),
        (
            "reconciliation_required",
            json!({"subject": "TASK-0001", "code": "status_conflict", "detail": "The tracker shows done."}),
        ),
        (
            "result_rejected",
            json!({
                "step": "reanalysis",
                "errors": [
                    {"code": "result_schema", "pointer": "/summary", "reason": "missing"},
                    {"code": "result_head_mismatch", "pointer": "/head_sha", "reason": "state", "expected": [PREVIOUS_HEAD], "found": HEAD}
                ],
                "errors_omitted": 0, "output": file
            }),
        ),
        (
            "session_ended",
            json!({"outcome": "handed_over", "handover": "HANDOVER-12-1"}),
        ),
        (
            "session_started",
            json!({"holder": "agent-lane-1", "executor": "claude_code", "mode": "unattended"}),
        ),
        (
            "step_completed",
            json!({"step": "pull_request", "outcome": "completed", "skipped": ["merge"], "output": file, "head_sha": HEAD}),
        ),
        (
            "step_failed",
            json!({"step": "build", "cause": "result_rejected", "retries": 0}),
        ),
        (
            "step_retried",
            json!({"step": "council", "error": "timeout", "retries": 1}),
        ),
        (
            "step_started",
            json!({
                "step": "review", "executor": "claude_code", "turn": true,
                "attempt": 1, "lens": "presence",
                "verifier": {"executor": "codex", "holder": "agent-lane-2"}
            }),
        ),
        (
            "step_started",
            json!({"step": "council", "subject": "BRIEF-0001", "executor": "claude_code", "turn": false, "attempt": 1}),
        ),
        (
            "torn_tail_discarded",
            json!({"bytes": 37, "sha256": HASH, "file": format!("wayloop/quarantine/torn-000000000012-{HASH}.bin")}),
        ),
    ]
}

/// An event of `kind` with `payload`, at the version 1 of its contract.
fn event(kind: &str, payload: Value) -> Value {
    let mut event = json!({
        "seq": 12,
        "kind": kind,
        "schema_version": 1,
        "recorded_at": "2027-01-15T09:00:05Z",
        "actor": {"kind": "engine", "id": "wayloop"},
        "session": "session-5b0c7a1e-2027-01-15-01",
        "issue": 12,
        "dispatch": HASH,
        "prev_hash": ZEROS,
        "hash": HASH,
    });
    event["payload"] = payload;
    event
}

/// The contract of the kind `kind`.
fn contract(kind: &str) -> Contract {
    *EVENTS
        .iter()
        .find(|c| c.name == kind)
        .unwrap_or_else(|| panic!("{kind} is not registered"))
}

/// The errors of `document` against the input schema of the contract of `kind`, by the
/// interpreter, after the oracle agreed on the verdict.
fn errors(contract: &Contract, document: &Value) -> Vec<Error> {
    let file = contract.files[0];
    let schema = contract_schema(file.registered, file.direction).unwrap();
    let errors = Schema::load(&schema)
        .unwrap()
        .validate(document, Code::new("event_schema"));
    // In draft 2020-12 a format is an annotation, so the oracle judges every document whose
    // errors are not of a format; the formats have their own oracle in the tests of the core. A
    // member set to null is not given (ADR 0009 C2), which JSON Schema does not say, so a
    // document that holds null is judged by the interpreter alone.
    if errors.iter().all(|e| e.reason() != Reason::Syntax) && !holds_null(document) {
        let oracle = jsonschema::draft202012::new(&schema).unwrap();
        assert_eq!(
            oracle.is_valid(document),
            errors.is_empty(),
            "{}: the oracle disagrees on {document}: {errors:?}",
            contract.name
        );
    }
    errors
}

fn found(errors: &[Error]) -> Vec<(String, Reason)> {
    errors
        .iter()
        .map(|e| (e.pointer().as_str().to_owned(), e.reason()))
        .collect()
}

/// Whether `value` holds `null` anywhere.
fn holds_null(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Array(items) => items.iter().any(holds_null),
        Value::Object(members) => members.values().any(holds_null),
        _ => false,
    }
}

#[test]
fn the_registered_kinds_are_the_44_kinds_of_the_plan() {
    let registered: BTreeSet<String> = EVENTS.iter().map(|c| c.name.to_owned()).collect();
    assert_eq!(registered.len(), 44);
    // A kind of the catalogue outside the slice is not registered.
    for outside in [
        "ruling_recorded",
        "summary_recorded",
        "snapshot_taken",
        "run_started",
        "phase_changed",
        "issue_superseded",
        "coverage_stale",
    ] {
        assert!(!registered.contains(outside), "{outside}");
    }
    // Every kind is a contract of the area `events` at version 1, in the registry.
    for contract in EVENTS {
        assert_eq!(contract.area, Area::Events);
        assert_eq!(contract.version.get(), 1);
        assert_eq!(
            contract.path(Part::Schema, contract.version),
            format!("events/{}/v1.json", contract.name)
        );
        assert!(
            CONTRACTS.iter().any(|c| c.folder() == contract.folder()),
            "{}",
            contract.name
        );
    }
}

#[test]
fn every_payload_of_the_slice_is_accepted_and_reads_back_into_its_type() {
    let payloads = payloads();
    let sampled: BTreeSet<&str> = payloads.iter().map(|(kind, _)| *kind).collect();
    let registered: BTreeSet<&str> = EVENTS.iter().map(|c| c.name).collect();
    assert_eq!(sampled, registered, "one payload per registered kind");
    for (kind, payload) in payloads {
        let contract = contract(kind);
        let document = event(kind, payload);
        assert_eq!(errors(&contract, &document), [], "{kind}");
        let again = (contract.files[0].registered.reread)(&document)
            .unwrap_or_else(|e| panic!("{kind}: does not read back: {e}"));
        assert_eq!(again, document, "{kind}");
        assert!(!holds_null(&again), "{kind}");
        // The schema holds the kind and the version of the contract as constants.
        let mut other = document.clone();
        other["kind"] = json!("ruling_recorded");
        other["schema_version"] = json!(2);
        assert_eq!(
            found(&errors(&contract, &other)),
            [
                ("/kind".to_owned(), Reason::Enum),
                ("/schema_version".to_owned(), Reason::Enum)
            ],
            "{kind}"
        );
    }
}

#[test]
fn an_optional_member_left_out_is_accepted_and_never_written_null() {
    // The smallest payload of a kind with optional members, and the same with them set to null:
    // null is not given (ADR 0009 C2), and it is left out when written again.
    let cases = [
        (
            "checkout_acquired",
            json!({"holder": "a", "executor": "fake", "branch": "feat/1-x", "worktree": "w-1"}),
            "resumed_from",
        ),
        ("gate_bypassed", json!({"merge_commit": MERGE}), "gate"),
        (
            "plan_observed",
            json!({"plan_sha256": HASH, "part": 1, "parts": 1, "items": []}),
            "sprint",
        ),
    ];
    for (kind, payload, optional) in cases {
        let contract = contract(kind);
        let document = event(kind, payload);
        assert_eq!(errors(&contract, &document), [], "{kind}");
        let mut nulled = document.clone();
        nulled["payload"][optional] = Value::Null;
        assert_eq!(errors(&contract, &nulled), [], "{kind}");
        let again = (contract.files[0].registered.reread)(&nulled).unwrap();
        assert_eq!(again, document, "{kind}");
    }
}

fn checks_event(checks: Value) -> Value {
    let mut payload = json!({"number": 31, "head_sha": HEAD, "suite": "5001"});
    payload["checks"] = checks;
    event("pull_request_checks_completed", payload)
}

#[test]
fn ac46_checks_out_of_order_or_repeated_are_refused() {
    // SPEC-0003 AC46: JSON Schema cannot state the order, so the schema accepts the shape and
    // the type refuses the list; the loader reports that refusal with the reason `syntax`.
    let contract = contract("pull_request_checks_completed");
    let read = contract.files[0].registered.reread;
    let sorted = checks_event(json!([
        {"name": "docs", "conclusion": "success"},
        {"name": "rust", "conclusion": "failure"}
    ]));
    assert!(read(&sorted).is_ok());
    for refused in [
        json!([
            {"name": "rust", "conclusion": "failure"},
            {"name": "docs", "conclusion": "success"}
        ]),
        json!([
            {"name": "docs", "conclusion": "success"},
            {"name": "docs", "conclusion": "failure"}
        ]),
    ] {
        let document = checks_event(refused);
        assert_eq!(errors(&contract, &document), []);
        let message = read(&document).unwrap_err().to_string();
        assert!(message.contains("sorted by code point"), "{message}");
    }
    // Code point order: an upper-case letter sorts before a lower-case one.
    let code_points = checks_event(json!([
        {"name": "Zeta", "conclusion": "success"},
        {"name": "alpha", "conclusion": "success"}
    ]));
    assert!(read(&code_points).is_ok());
    // A conclusion outside the four values is refused by the schema.
    let unknown = checks_event(json!([{"name": "rust", "conclusion": "skipped"}]));
    assert_eq!(
        found(&errors(&contract, &unknown)),
        [("/payload/checks/0/conclusion".to_owned(), Reason::Enum)]
    );
    let conclusions: Vec<&str> = CheckConclusion::ALL.iter().map(|c| c.id()).collect();
    assert_eq!(
        conclusions,
        ["success", "failure", "cancelled", "timed_out"]
    );
}

#[test]
fn checkout_released_has_no_reason_awaiting_merge() {
    let reasons: Vec<&str> = ReleaseReason::ALL.iter().map(|r| r.id()).collect();
    assert_eq!(
        reasons,
        [
            "handed_over",
            "awaiting_checks",
            "merged",
            "pull_request_closed",
            "lease_expired",
            "superseded"
        ]
    );
    let contract = contract("checkout_released");
    let document = event(
        "checkout_released",
        json!({"holder": "agent-lane-2", "reason": "awaiting_merge"}),
    );
    assert_eq!(
        found(&errors(&contract, &document)),
        [("/payload/reason".to_owned(), Reason::Enum)]
    );
    // An expired lease gives the end of the lease.
    let expired = event(
        "checkout_released",
        json!({"holder": "agent-lane-2", "reason": "lease_expired"}),
    );
    assert_eq!(
        found(&errors(&contract, &expired)),
        [("/payload/lease_ended_at".to_owned(), Reason::Requires)]
    );
}

#[test]
fn executor_call_recorded_has_model_turns_and_no_turns() {
    let contract = contract("executor_call_recorded");
    let payload = json!({
        "role": "implementer", "executor": "fake", "model": "model-b", "effort": "medium",
        "step": "build", "phase": "delivery", "model_turns": 2, "tokens_in": 21000,
        "tokens_out": 2400, "duration_ms": 198_000, "cost_source": "none"
    });
    assert_eq!(
        errors(&contract, &event("executor_call_recorded", payload.clone())),
        []
    );
    let mut renamed = payload.clone();
    let turns = renamed
        .as_object_mut()
        .unwrap()
        .remove("model_turns")
        .unwrap();
    renamed["turns"] = turns;
    assert_eq!(
        found(&errors(
            &contract,
            &event("executor_call_recorded", renamed)
        )),
        [
            ("/payload/turns".to_owned(), Reason::UnknownField),
            ("/payload/model_turns".to_owned(), Reason::Missing)
        ]
    );
    // A cost source that gives a cost requires it.
    let mut reported = payload;
    reported["cost_source"] = json!("price_table");
    assert_eq!(
        found(&errors(
            &contract,
            &event("executor_call_recorded", reported)
        )),
        [("/payload/cost".to_owned(), Reason::Requires)]
    );
}

#[test]
fn a_result_of_the_step_pull_request_without_a_head_does_not_validate() {
    assert_eq!(PULL_REQUEST_RESULT.folder(), "results/pull_request");
    assert!(
        CONTRACTS
            .iter()
            .any(|c| c.folder() == PULL_REQUEST_RESULT.folder())
    );
    let read = PULL_REQUEST_RESULT.files[0].registered.reread;
    let valid = json!({"schema_version": 1, "number": 31, "head_sha": HEAD});
    assert_eq!(errors(&PULL_REQUEST_RESULT, &valid), []);
    assert_eq!(read(&valid).unwrap(), valid);
    let headless = json!({"schema_version": 1, "number": 31});
    assert_eq!(
        found(&errors(&PULL_REQUEST_RESULT, &headless)),
        [("/head_sha".to_owned(), Reason::Missing)]
    );
    // One error per value (#364): a head that is too short fails its length, not its format.
    let short = json!({"schema_version": 1, "number": 31, "head_sha": "3f1c2a9"});
    assert_eq!(
        found(&errors(&PULL_REQUEST_RESULT, &short)),
        [("/head_sha".to_owned(), Reason::Length)]
    );
    let upper = json!({"schema_version": 1, "number": 31, "head_sha": HEAD.to_uppercase()});
    assert_eq!(
        found(&errors(&PULL_REQUEST_RESULT, &upper)),
        [("/head_sha".to_owned(), Reason::Syntax)]
    );
}

#[test]
fn the_steps_that_name_a_head_require_it() {
    let contract = contract("step_completed");
    for step in ["verify", "pull_request"] {
        let document = event(
            "step_completed",
            json!({"step": step, "outcome": "completed", "skipped": []}),
        );
        assert_eq!(
            found(&errors(&contract, &document)),
            [("/payload/head_sha".to_owned(), Reason::Requires)],
            "{step}"
        );
    }
    let build = event(
        "step_completed",
        json!({"step": "build", "outcome": "completed", "skipped": []}),
    );
    assert_eq!(errors(&contract, &build), []);
}

#[test]
fn the_conditional_members_of_the_payloads_are_required_with_their_condition() {
    let cases = [
        (
            "session_ended",
            json!({"outcome": "handed_over"}),
            vec!["handover"],
        ),
        ("issue_blocked", json!({"reason": "question"}), vec!["gate"]),
        (
            "gate_opened",
            json!({"kind": "question", "subject": "COUNCIL-0001"}),
            vec!["question"],
        ),
        ("gate_opened", json!({"kind": "brief"}), vec!["subject"]),
        (
            "gate_opened",
            json!({"kind": "configuration", "subject": "configuration"}),
            vec!["configuration"],
        ),
        (
            "step_started",
            json!({"step": "review", "turn": true, "attempt": 1}),
            vec!["lens", "verifier"],
        ),
        (
            "step_started",
            json!({"step": "council", "turn": false, "attempt": 1}),
            vec!["subject"],
        ),
        (
            "coverage_verdict",
            json!({"unit": "0009/R6/AC3", "lens": "proof", "verdict": "needs_validation", "citations": [], "commit": HEAD, "dirty": true}),
            vec!["missing_fact"],
        ),
        (
            "result_rejected",
            json!({"step": "build", "errors": [], "errors_omitted": 0}),
            vec!["output_withheld"],
        ),
    ];
    for (kind, payload, members) in cases {
        let document = event(kind, payload);
        let expected: Vec<(String, Reason)> = members
            .iter()
            .map(|m| (format!("/payload/{m}"), Reason::Requires))
            .collect();
        assert_eq!(
            found(&errors(&contract(kind), &document)),
            expected,
            "{kind}: {document}"
        );
    }
    // The flag `late` of a hand-over is only ever `true`.
    let late = event(
        "handover_recorded",
        json!({"record": wayloop_schemas::examples::handover(), "late": false}),
    );
    assert_eq!(
        found(&errors(&contract("handover_recorded"), &late)),
        [("/payload/late".to_owned(), Reason::Enum)]
    );
    // The line limit of a ledger is at least 4,096 bytes.
    let small = event(
        "ledger_created",
        json!({
            "ledger_id": "5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54", "format_version": 1,
            "hash_algorithm": "sha256", "canonicalization": "rfc8785",
            "line_limit_bytes": 4095, "min_engine_version": "0.1.0"
        }),
    );
    assert_eq!(
        found(&errors(&contract("ledger_created"), &small)),
        [("/payload/line_limit_bytes".to_owned(), Reason::Range)]
    );
    // At most 20 errors are listed in a rejected result.
    let error = json!({"code": "result_schema", "pointer": "", "reason": "missing"});
    let many = event(
        "result_rejected",
        json!({"step": "build", "errors": vec![error; 21], "errors_omitted": 3, "output_withheld": "secret_found"}),
    );
    assert_eq!(
        found(&errors(&contract("result_rejected"), &many)),
        [("/payload/errors".to_owned(), Reason::Length)]
    );
    // At least one approver.
    let none = event(
        "limits_set",
        json!({
            "approvers": [], "limits": {"turns_per_issue": 1, "attempts": 1, "same_failure": 1, "executor_retries": 0, "lease_minutes": 1, "waived_roadmap_changes": 0},
            "budgets": {"council": 1, "planning": 1, "sprint": 1, "milestone": 1},
            "ledger_budgets": {"handover": 1, "session": 1, "issue": 1, "milestone": 1},
            "approved_by": "@example-owner"
        }),
    );
    assert_eq!(
        found(&errors(&contract("limits_set"), &none)),
        [("/payload/approvers".to_owned(), Reason::Length)]
    );
}

#[test]
fn the_found_of_result_head_mismatch_is_the_head_the_result_named() {
    assert_eq!(RESULT_HEAD_MISMATCH.code().id(), "result_head_mismatch");
    assert_eq!(HEAD_UNCHANGED.id(), "head_unchanged");
    let head = CommitSha::parse(HEAD).unwrap();
    let error = RESULT_HEAD_MISMATCH.error(
        "The result names a head other than the verified head.",
        Pointer::parse("/head_sha").unwrap(),
        Reason::State,
        &head,
    );
    assert_eq!(error.found(), Some(&json!(HEAD)));
    assert_eq!(error.code(), RESULT_HEAD_MISMATCH.code());
    // Written in the error report as the text of the commit, and read back by the envelope.
    let written = serde_json::to_value(&error).unwrap();
    assert_eq!(written["found"], HEAD);
    // The shape is a commit: an abbreviated name or another case is not one.
    assert_eq!(CommitSha::parse("3f1c2a9"), None);
    assert_eq!(CommitSha::parse(&HEAD.to_uppercase()), None);
}

/// The schema of the payload of the contract of `kind`, its definition in `$defs`.
fn payload_schema(kind: &str) -> Value {
    let file = contract(kind).files[0];
    let schema = contract_schema(file.registered, file.direction).unwrap();
    let reference = schema["properties"]["payload"]["$ref"].as_str().unwrap();
    let name = reference.strip_prefix("#/$defs/").unwrap();
    schema["$defs"][name].clone()
}

#[test]
fn every_member_a_payload_requires_is_missing_when_left_out() {
    for (kind, payload) in payloads() {
        let required = payload_schema(kind)["required"].clone();
        let required = required.as_array().cloned().unwrap_or_default();
        for member in required {
            let member = member.as_str().unwrap();
            let mut without = payload.clone();
            without.as_object_mut().unwrap().remove(member);
            assert_eq!(
                found(&errors(&contract(kind), &event(kind, without))),
                [(format!("/payload/{member}"), Reason::Missing)],
                "{kind}: {member}"
            );
        }
    }
}

/// An event of `kind` with `payload`, without the issue of the header.
fn event_of_no_issue(kind: &str, payload: Value) -> Value {
    let mut event = event(kind, payload);
    event.as_object_mut().unwrap().remove("issue");
    event
}

/// A case of a rule: the kind, the payload, and whether the header gives the issue.
type RuleCase = (&'static str, Value, bool);

/// One case per rule of the payloads of SPEC-0003 (`kinds.rs`): members given only under a
/// condition, and relations between values.
fn kinds_rule_cases() -> Vec<RuleCase> {
    let file = json!({"file": format!("wayloop/blobs/{HASH}"), "sha256": HASH});
    let error = json!({"code": "result_schema", "pointer": "", "reason": "missing"});
    vec![
        (
            "session_ended",
            json!({"outcome": "completed", "handover": "HANDOVER-12-1"}),
            true,
        ),
        (
            "checkout_released",
            json!({"holder": "a", "reason": "handed_over", "lease_ended_at": "2027-01-15T11:00:05Z"}),
            true,
        ),
        (
            "pull_request_synchronized",
            json!({"number": 31, "branch": "feat/12-x", "head_sha": HEAD, "previous_head_sha": HEAD}),
            true,
        ),
        (
            "executor_call_recorded",
            json!({
                "role": "implementer", "executor": "fake", "model": "m", "effort": "high",
                "step": "build", "phase": "delivery", "model_turns": 1, "tokens_in": 1,
                "tokens_out": 1, "duration_ms": 1, "cost_source": "none",
                "cost": {"cost_micros": 1, "currency": "USD"}
            }),
            true,
        ),
        (
            "result_rejected",
            json!({"step": "build", "errors": [error], "errors_omitted": 0, "output": file, "output_withheld": "secret_found"}),
            true,
        ),
        (
            "result_rejected",
            json!({"step": "build", "errors": [error], "errors_omitted": 3, "output": file}),
            true,
        ),
        (
            "coverage_verdict",
            json!({"unit": "0009/R6/AC3", "lens": "proof", "verdict": "covered", "downgrade": "uncited", "citations": [], "commit": HEAD, "dirty": false}),
            true,
        ),
        (
            "coverage_verdict",
            json!({"unit": "0009/R6/AC3", "lens": "proof", "verdict": "uncovered", "missing_fact": "x", "citations": [], "commit": HEAD, "dirty": false}),
            true,
        ),
        (
            "coverage_verdict",
            json!({
                "unit": "0009/R6/AC3", "lens": "proof", "verdict": "covered", "commit": HEAD, "dirty": false,
                "citations": [{"role": "test", "file": "a.rs", "line": 9, "end_line": 4}]
            }),
            true,
        ),
    ]
}

/// One case per rule of the payloads of SPEC-0002 (`machine.rs`).
fn machine_rule_cases() -> Vec<RuleCase> {
    vec![
        (
            "policy_set",
            json!({
                "policy_revision": HASH, "project_name": "wayloop", "areas": [], "path_tiers": [],
                "skips": [], "autonomy_profile": "supervised",
                "waived_gates": [{"kind": "specification", "tiers": ["small"]}], "kept_gates": [],
                "security_sensitive_paths": ["wayloop.toml"], "required_checks": [],
                "approved_by": "@example-owner"
            }),
            true,
        ),
        (
            "plan_observed",
            json!({"plan_sha256": HASH, "part": 2, "parts": 1, "items": []}),
            true,
        ),
        (
            "branch_changes_observed",
            json!({"branch": "feat/12-x", "head_sha": HEAD, "part": 3, "parts": 2, "paths": []}),
            true,
        ),
    ]
}

/// One case per rule of the subject, the question and the configuration of a gate.
fn gate_rule_cases() -> Vec<RuleCase> {
    let question = json!({"category": "decision", "text": "Which?", "options": ["A."]});
    vec![
        (
            "gate_opened",
            json!({"kind": "brief", "subject": "BRIEF-0001", "question": question}),
            true,
        ),
        (
            "gate_opened",
            json!({"kind": "brief", "subject": "BRIEF-0001", "configuration": {"limits": {"lease_minutes": 1}}}),
            true,
        ),
        (
            "gate_opened",
            json!({"kind": "merge", "subject": "TASK-0001"}),
            true,
        ),
        ("gate_opened", json!({"kind": "merge"}), false),
        (
            "gate_opened",
            json!({"kind": "question", "question": question}),
            false,
        ),
        (
            "gate_opened",
            json!({"kind": "brief", "subject": "configuration"}),
            true,
        ),
        (
            "gate_opened",
            json!({"kind": "configuration", "subject": "SPEC-0001", "configuration": {}}),
            true,
        ),
        (
            "gate_opened",
            json!({"kind": "question", "question": {"category": "decision", "text": "Which?", "options": ["A."], "recommendation": "B."}}),
            true,
        ),
        (
            "gate_opened",
            json!({
                "kind": "configuration", "subject": "configuration",
                "configuration": {"waived_gates": [{"kind": "roadmap", "tiers": ["small"]}]}
            }),
            true,
        ),
        (
            "gate_waived",
            json!({"kind": "specification", "subject": "SPEC-0001", "tier": "small", "profile": "supervised", "critical": false, "policy_revision": HASH, "policy_approved_by": "@a"}),
            true,
        ),
        (
            "gate_waived",
            json!({"kind": "merge", "subject": "TASK-0001", "tier": "small", "profile": "supervised", "critical": false, "policy_revision": HASH, "policy_approved_by": "@a"}),
            true,
        ),
        (
            "gate_waived",
            json!({"kind": "merge", "tier": "small", "profile": "supervised", "critical": false, "policy_revision": HASH, "policy_approved_by": "@a"}),
            false,
        ),
    ]
}

/// A `policy_set` whose only override is `entry`, in the list `list`.
fn policy_with(list: &str, entry: Value) -> Value {
    let mut payload = json!({
        "policy_revision": HASH, "project_name": "wayloop", "areas": [], "path_tiers": [],
        "skips": [], "autonomy_profile": "supervised", "waived_gates": [], "kept_gates": [],
        "security_sensitive_paths": ["wayloop.toml"], "required_checks": [],
        "approved_by": "@example-owner"
    });
    payload[list] = Value::Array(vec![entry]);
    payload
}

/// A `gate_waived` of `kind` under the profile `delegated`, with the members `extra`.
fn waived(kind: &str, extra: Value) -> Value {
    let mut payload = json!({
        "kind": kind, "profile": "delegated", "critical": false, "policy_revision": HASH,
        "policy_approved_by": "@example-owner"
    });
    let Value::Object(members) = extra else {
        panic!("the members of a waived gate are an object")
    };
    for (member, value) in members {
        payload[member] = value;
    }
    payload
}

/// One case per rule of the members of the autonomy profiles (ADR 0032; #372, task T2c).
fn autonomy_rule_cases() -> Vec<RuleCase> {
    let question = json!({"category": "decision", "text": "Which?", "options": ["A."], "recommendation": "A."});
    let file = json!({"file": format!("wayloop/blobs/{HASH}"), "sha256": HASH});
    vec![
        // `categories` is given only for the kind `question`, in both lists of overrides and in
        // a configuration gate.
        (
            "policy_set",
            policy_with(
                "waived_gates",
                json!({"kind": "merge", "tiers": ["small"], "categories": ["decision"]}),
            ),
            true,
        ),
        (
            "policy_set",
            policy_with(
                "kept_gates",
                json!({"kind": "brief", "categories": ["decision"]}),
            ),
            true,
        ),
        (
            "policy_set",
            policy_with("kept_gates", json!({"kind": "roadmap", "tiers": ["small"]})),
            true,
        ),
        (
            "gate_opened",
            json!({
                "kind": "configuration", "subject": "configuration",
                "configuration": {"kept_gates": [{"kind": "specification", "categories": ["decision"]}]}
            }),
            true,
        ),
        // A waived gate of a kind other than `question` carries no question and no resolution.
        (
            "gate_waived",
            waived("merge", json!({"tier": "small", "question": question})),
            true,
        ),
        (
            "gate_waived",
            waived("merge", json!({"tier": "small", "resolution": "stop"})),
            true,
        ),
        // A proposal only for `roadmap` and `roadmap_change`.
        (
            "gate_waived",
            waived(
                "specification",
                json!({"subject": "SPEC-0009", "proposal": file}),
            ),
            true,
        ),
        // A transition of a person, or one the engine takes under a waiver, never both.
        (
            "artifact_status_changed",
            json!({"artifact": "SPEC-0009", "from": "draft", "to": "approved", "by": "@example-owner", "waiver": WAIVER}),
            true,
        ),
        // The holds that a waived question leaves carry no gate.
        (
            "issue_blocked",
            json!({"reason": "stopped_by_policy", "gate": GATE}),
            true,
        ),
        (
            "issue_blocked",
            json!({"reason": "awaiting_valid_block", "gate": GATE}),
            true,
        ),
    ]
}

/// One case per rule of the resolution and the mark `critical` of a `gate_waived`, which the
/// type reads from the tables of `wayloop-schemas` (R62, R63; #415, decided by the maintainer on
/// 2026-11-30).
fn waived_rule_cases() -> Vec<RuleCase> {
    let question = json!({"category": "decision", "text": "Which?", "options": ["A."], "recommendation": "A."});
    let repeated =
        json!({"category": "repeated_failure", "text": "Retry?", "options": ["retry", "stop"]});
    let floor = json!({"category": "security_sensitive_action", "text": "Rotate?", "options": ["A."], "recommendation": "A."});
    let unrecommended = json!({"category": "decision", "text": "Which?", "options": ["A.", "B."]});
    let misrecommended = json!({"category": "decision", "text": "Which?", "options": ["A."], "recommendation": "B."});
    vec![
        // The resolution is the one of the category of the question (R62).
        (
            "gate_waived",
            waived(
                "question",
                json!({"question": repeated, "resolution": "recommendation_taken", "critical": true}),
            ),
            true,
        ),
        // A question of a category of the floor is never waived (R61).
        (
            "gate_waived",
            waived(
                "question",
                json!({"question": floor, "resolution": "recommendation_taken", "critical": true}),
            ),
            true,
        ),
        // `recommendation_taken` takes the recommendation, so the question gives one.
        (
            "gate_waived",
            waived(
                "question",
                json!({"question": unrecommended, "resolution": "recommendation_taken", "critical": true}),
            ),
            true,
        ),
        // The question of a waiver keeps the rules of a question: the recommendation is one of
        // its options (`Question::check`).
        (
            "gate_waived",
            waived(
                "question",
                json!({"question": misrecommended, "resolution": "recommendation_taken", "critical": true}),
            ),
            true,
        ),
        // `critical` is true exactly for the gate classes that the profile `critical` keeps
        // (R63, table Profiles).
        (
            "gate_waived",
            waived("merge", json!({"tier": "small", "critical": true})),
            true,
        ),
        (
            "gate_waived",
            waived("merge", json!({"tier": "contract"})),
            true,
        ),
        (
            "gate_waived",
            waived(
                "question",
                json!({"question": question, "resolution": "recommendation_taken"}),
            ),
            true,
        ),
        (
            "gate_waived",
            waived(
                "specification",
                json!({"subject": "SPEC-0009", "critical": true}),
            ),
            true,
        ),
    ]
}

/// One case per rule of the steps, holds, statuses, budgets and reconciliations.
fn step_rule_cases() -> Vec<RuleCase> {
    let note = json!({"tried": "t", "failed": "f", "first_error": "e", "next": "n"});
    vec![
        (
            "step_started",
            json!({"step": "build", "turn": true, "attempt": 1, "lens": "proof"}),
            true,
        ),
        (
            "step_started",
            json!({"step": "build", "subject": "TASK-0001", "turn": true, "attempt": 1}),
            true,
        ),
        (
            "step_started",
            json!({"step": "build", "turn": true, "attempt": 1}),
            false,
        ),
        (
            "step_completed",
            json!({"step": "build", "outcome": "completed", "skipped": [], "head_sha": HEAD}),
            true,
        ),
        (
            "attempt_failed",
            json!({"attempt": 1, "source": "verification", "failing_checks": ["unit"], "uncovered_units": ["0009/R6/AC3"], "note": note}),
            true,
        ),
        (
            "issue_blocked",
            json!({"reason": "turn_limit", "gate": GATE}),
            true,
        ),
        (
            "artifact_status_changed",
            json!({"artifact": "TASK-0001", "from": "approved", "to": "approved"}),
            true,
        ),
        (
            "budget_exhausted",
            json!({"scope": {"kind": "sprint", "id": "S03"}, "budget": 20, "provider_tokens": 12}),
            true,
        ),
        (
            "budget_restored",
            json!({"scope": {"kind": "sprint", "id": "S03"}, "budget": 12, "provider_tokens": 12}),
            true,
        ),
        (
            "reconciliation_required",
            json!({"code": "status_conflict"}),
            false,
        ),
    ]
}

/// One case per member of a plan item that applies to some types only, given for another type.
fn plan_item_rule_cases() -> impl Iterator<Item = RuleCase> {
    let typed = [
        ("brief", json!("BRIEF-0001")),
        ("council_report", json!("COUNCIL-0001")),
        ("subject", json!("BRIEF-0001")),
        ("epic", json!("EPIC-0001")),
        ("milestone", json!("M1")),
        ("story", json!("STORY-0001")),
        ("specification", json!([])),
        ("depends_on", json!([])),
        ("area", json!("core")),
        ("units", json!([])),
    ];
    typed.into_iter().map(|(member, value)| {
        let mut item = json!({"id": "BRIEF-0001", "type": "brief", "status": "draft"});
        item[member] = value;
        let payload = json!({"plan_sha256": HASH, "part": 1, "parts": 1, "items": [item]});
        ("plan_observed", payload, true)
    })
}

#[test]
fn each_rule_the_subset_cannot_state_is_refused_by_the_type_with_conflict() {
    let cases = kinds_rule_cases()
        .into_iter()
        .chain(machine_rule_cases())
        .chain(gate_rule_cases())
        .chain(autonomy_rule_cases())
        .chain(waived_rule_cases())
        .chain(step_rule_cases())
        .chain(plan_item_rule_cases());
    for (kind, payload, with_issue) in cases {
        let document = if with_issue {
            event(kind, payload)
        } else {
            event_of_no_issue(kind, payload)
        };
        let contract = contract(kind);
        assert_eq!(errors(&contract, &document), [], "{kind}: {document}");
        let refused = (contract.files[0].registered.reread)(&document)
            .expect_err(&format!("{kind}: {document}"));
        assert_eq!(
            refusal_reason(&refused.to_string()),
            Some(Reason::Conflict),
            "{kind}: {refused}"
        );
    }
}

#[test]
fn a_list_of_a_payload_with_a_repeated_key_is_refused_with_duplicate() {
    // D6 of #356, decided by the maintainer on 2026-11-28: a repeated key is `duplicate`, a list
    // out of order is `syntax`.
    let contract = contract("pull_request_checks_completed");
    let read = contract.files[0].registered.reread;
    for (checks, reason) in [
        (
            json!([{"name": "docs", "conclusion": "success"}, {"name": "docs", "conclusion": "failure"}]),
            Reason::Duplicate,
        ),
        (
            json!([{"name": "rust", "conclusion": "success"}, {"name": "docs", "conclusion": "failure"}]),
            Reason::Syntax,
        ),
    ] {
        let refused = read(&checks_event(checks)).unwrap_err();
        assert_eq!(refusal_reason(&refused.to_string()), Some(reason));
    }
}

#[test]
fn a_review_that_failed_names_at_least_one_uncovered_unit() {
    let note = json!({"tried": "t", "failed": "f", "first_error": "e", "next": "n"});
    let document = event(
        "attempt_failed",
        json!({"attempt": 1, "source": "review", "failing_checks": [], "uncovered_units": [], "note": note}),
    );
    assert_eq!(
        found(&errors(&contract("attempt_failed"), &document)),
        [("/payload/uncovered_units".to_owned(), Reason::Length)]
    );
}

#[test]
fn the_members_of_the_autonomy_profiles_are_required_with_their_condition() {
    // ADR 0032; SPEC-0002, Events, as amended by #372 (task T2c).
    let question =
        json!({"category": "repeated_failure", "text": "Retry?", "options": ["retry", "stop"]});
    let cases = [
        // `categories` is required for an override of the kind `question`, as `tiers` is for
        // `merge`.
        (
            "policy_set",
            policy_with("waived_gates", json!({"kind": "question"})),
            "/payload/waived_gates/0/categories",
        ),
        (
            "policy_set",
            policy_with("kept_gates", json!({"kind": "question"})),
            "/payload/kept_gates/0/categories",
        ),
        (
            "policy_set",
            policy_with("kept_gates", json!({"kind": "merge"})),
            "/payload/kept_gates/0/tiers",
        ),
        // A waived question carries its question and its resolution.
        (
            "gate_waived",
            waived("question", json!({"resolution": "stop"})),
            "/payload/question",
        ),
        (
            "gate_waived",
            waived("question", json!({"question": question})),
            "/payload/resolution",
        ),
        // A waived roadmap or roadmap change carries its proposal.
        (
            "gate_waived",
            waived("roadmap", json!({"subject": "COUNCIL-0001"})),
            "/payload/proposal",
        ),
        (
            "gate_waived",
            waived("roadmap_change", json!({"subject": "COUNCIL-0001"})),
            "/payload/proposal",
        ),
    ];
    for (kind, payload, pointer) in cases {
        let document = event(kind, payload);
        assert_eq!(
            found(&errors(&contract(kind), &document)),
            [(pointer.to_owned(), Reason::Requires)],
            "{kind}: {document}"
        );
    }
    // A waived question whose members are given is accepted and reads back.
    let contract = contract("gate_waived");
    let document = event(
        "gate_waived",
        waived(
            "question",
            json!({"question": question, "resolution": "stop", "critical": true}),
        ),
    );
    assert_eq!(errors(&contract, &document), []);
    assert_eq!(
        (contract.files[0].registered.reread)(&document).unwrap(),
        document
    );
    // The profile and the resolution take only their values.
    for (member, value) in [("profile", "autonomous"), ("resolution", "retry")] {
        let mut payload = waived(
            "question",
            json!({"question": question, "resolution": "stop"}),
        );
        payload[member] = json!(value);
        assert_eq!(
            found(&errors(&contract, &event("gate_waived", payload))),
            [(format!("/payload/{member}"), Reason::Enum)],
            "{member}"
        );
    }
}

#[test]
fn no_roadmap_change_is_waived_at_the_limit_0() {
    // SPEC-0002, Limits and budgets: `limits.waived_roadmap_changes` is a count from 0, and 0
    // waives none (R67; #372, M3).
    let contract = contract("limits_set");
    let mut payload = payloads()
        .into_iter()
        .find(|(kind, _)| *kind == "limits_set")
        .unwrap()
        .1;
    assert_eq!(payload["limits"]["waived_roadmap_changes"], 0);
    assert_eq!(errors(&contract, &event("limits_set", payload.clone())), []);
    payload["limits"]["waived_roadmap_changes"] = json!(-1);
    assert_eq!(
        found(&errors(&contract, &event("limits_set", payload))),
        [(
            "/payload/limits/waived_roadmap_changes".to_owned(),
            Reason::Range
        )]
    );
}

#[test]
fn a_gate_of_kind_configuration_is_never_waived() {
    // R61: the kind `configuration` is in the floor. The schema of `kind` lists the waivable
    // kinds only; the type keeps the rule for an event built in Rust.
    let contract = contract("gate_waived");
    let document = event(
        "gate_waived",
        waived("configuration", json!({"subject": "configuration"})),
    );
    let errors = errors(&contract, &document);
    assert_eq!(found(&errors), [("/payload/kind".to_owned(), Reason::Enum)]);
    let expected: Vec<&str> = errors[0]
        .expected()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(
        expected,
        [
            "brief",
            "council_report",
            "roadmap",
            "roadmap_change",
            "specification",
            "merge",
            "question"
        ]
    );
    let refused = (contract.files[0].registered.reread)(&document).unwrap_err();
    assert_eq!(
        refusal_reason(&refused.to_string()),
        Some(Reason::Conflict),
        "{refused}"
    );
}

#[test]
fn a_policy_names_a_known_profile_and_sorted_security_sensitive_paths() {
    let contract = contract("policy_set");
    let read = contract.files[0].registered.reread;
    // An unknown profile is refused with `enum` (R60).
    let mut payload = policy_with("kept_gates", json!({"kind": "configuration"}));
    payload["autonomy_profile"] = json!("autonomous");
    assert_eq!(
        found(&errors(&contract, &event("policy_set", payload))),
        [("/payload/autonomy_profile".to_owned(), Reason::Enum)]
    );
    // An empty list is a form the contract accepts: the engine refuses a policy without
    // `wayloop.toml` with `policy_floor_not_waivable` (R52).
    let mut payload = policy_with("kept_gates", json!({"kind": "configuration"}));
    payload["security_sensitive_paths"] = json!([]);
    let document = event("policy_set", payload);
    assert_eq!(errors(&contract, &document), []);
    assert_eq!(read(&document).unwrap(), document);
    // A list out of order is refused with `syntax`, a repeated prefix with `duplicate`.
    for (paths, reason) in [
        (json!(["wayloop.toml", ".github/"]), Reason::Syntax),
        (json!([".github/", ".github/"]), Reason::Duplicate),
    ] {
        let mut payload = policy_with("kept_gates", json!({"kind": "configuration"}));
        payload["security_sensitive_paths"] = paths;
        let refused = read(&event("policy_set", payload)).unwrap_err();
        assert_eq!(refusal_reason(&refused.to_string()), Some(reason));
    }
}

#[test]
fn a_security_sensitive_path_is_a_prefix_of_the_project() {
    // #415, decided by the maintainer on 2026-11-30: relative, `/` separator, no `..`, no `\`,
    // no absolute path, a trailing `/` for a folder.
    let contract = contract("policy_set");
    let with = |path: &str| {
        let mut payload = policy_with("kept_gates", json!({"kind": "configuration"}));
        payload["security_sensitive_paths"] = json!([path]);
        event("policy_set", payload)
    };
    for path in [".github/", "wayloop.toml", "scripts/"] {
        assert_eq!(errors(&contract, &with(path)), [], "{path}");
    }
    for path in ["/.github/", "a//b", "../x", ".github\\"] {
        assert_eq!(
            found(&errors(&contract, &with(path))),
            [(
                "/payload/security_sensitive_paths/0".to_owned(),
                Reason::Syntax
            )],
            "{path}"
        );
    }
}

#[test]
fn a_configuration_gate_may_propose_only_the_limit_of_waived_roadmap_changes() {
    // R45, R67: a configuration gate holds only the keys that loosen.
    let contract = contract("gate_opened");
    let document = event(
        "gate_opened",
        json!({
            "kind": "configuration", "subject": "configuration",
            "configuration": {"limits": {"waived_roadmap_changes": 2}}
        }),
    );
    assert_eq!(errors(&contract, &document), []);
    assert_eq!(
        (contract.files[0].registered.reread)(&document).unwrap(),
        document
    );
}
