//! The contracts of the kinds of event of the slice (plan of SPEC-0002, Event kinds registered
//! by 0.1.0; SPEC-0003, Payloads and Contracts of the ledger; tasks T2b, T2c and T2d):
//!
//! - 49 kinds are registered, none of the catalogue outside the slice; that they are the kinds
//!   the plan lists is checked against `plan.md` by `tests/process/test_event_kinds.py`, since a
//!   test of the core reads no file;
//! - an event of every kind, with every member its payload can carry, is accepted by the
//!   snapshot of its contract, by the interpreter and by the oracle, and reads back into its
//!   type giving the same JSON, with no member written `null`;
//! - the schema of each kind holds its kind and its version as constants;
//! - the rules the specifications state for some members: the sorted checks of AC46, the
//!   reasons of `checkout_released`, `model_turns`, the head of the result of `pull_request`, the
//!   conditional members, and the shape of `found` of `result_head_mismatch`;
//! - the issues a pull request closes (`closing_issues` of `pull_request_opened`, (o) of T7a and
//!   Q1 of #515): sorted by number, each once, at most two;
//! - the members of the autonomy profiles (ADR 0032; task T2c): the overrides with their tiers
//!   and categories, the profile, the security-sensitive paths in the format `path-prefix`, the
//!   members of `gate_waived` by kind, never the kind `configuration`, its resolution from the
//!   table of R62 and its mark `critical` from the table Profiles, the `waiver` of
//!   `artifact_status_changed` never beside `by`, the holds of a waived question without a
//!   gate, and `limits.waived_roadmap_changes` from 0, also alone in a configuration gate;
//! - the members of verifiable checklists and of the pattern audit (#376; task T2d): the
//!   checklist kinds and `ruling_recorded`, `verify_checks` never empty, the new limits and the
//!   budget of an issue, `redo_turns` of the questions of `decision` and `methodology_choice`,
//!   the status changes of a head, the acceptance of a status change without a gate, the items
//!   due of `review` and the verifier of `counter_review`, never a member `context`, the
//!   identifiers of items in the format `item-id` and their targets in one member of the item
//!   per evidence kind, a requirement in the format `requirement-ref` (#393), and the rules of SPEC-0003 R64 across the checklist events of an issue (AC73);
//! - the results of the issue cycle (#426; task T2e-1): the result of each executor step, its
//!   checklist part, its rulings, its question of an agent and the facts of `verify`, each form
//!   accepted and read back, each invalid form refused with its reason; the lists of the
//!   dispatch of `verify` in `step_started`, and `ruling_recorded` without a question;
//! - every member a payload requires is reported `missing` when left out;
//! - each rule that the subset cannot state is refused by the type with the reason `conflict`
//!   (ADR 0030 G1, as amended on 2026-11-28), one case per rule. The first clause of AC46, on
//!   the fixture of SPEC-0003, is tested by `wayloop-cli`, whose tests read files.
// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;

use serde_json::{Value, json};
use wayloop_core::ledger::EVENT_SCHEMA;
use wayloop_core::ledger::checklist::Checklist;
use wayloop_core::schema::{Schema, contract_schema};
use wayloop_core::{Error, Pointer, Reason};
use wayloop_schemas::artifact::RULINGS_MAX;
use wayloop_schemas::contract::{
    Area, BUILD_RESULT, CHECKLIST_RESULT, CONTRACTS, COUNTER_REVIEW_RESULT, Contract, EVENTS,
    HANDOVER, PULL_REQUEST_RESULT, Part, REANALYSIS_RESULT, REVIEW_RESULT, VERIFY_RESULT,
};
use wayloop_schemas::event::checklist::ISSUE_ITEMS_MAX;
use wayloop_schemas::event::checklist::{
    ChecklistItemChecked, ChecklistItemConfirmed, ChecklistItemRefuted, ChecklistItemsDefined,
    ItemId,
};
use wayloop_schemas::event::kinds::{CheckConclusion, REJECTED_POINTERS_MAX, ReleaseReason};
use wayloop_schemas::event::machine::FIRST_ERROR_MAX_CHARS;
use wayloop_schemas::event::refusal_reason;
use wayloop_schemas::event::values::{ItemCount, Questions, RedoTurns};
use wayloop_schemas::hash::CommitSha;
use wayloop_schemas::state::QuestionCategory;
use wayloop_schemas::{
    CHECK_UNEXPECTED, CHECKLIST_CONFIRMATION_MISSING, CHECKLIST_ITEM_INVALID,
    CHECKLIST_ITEMS_UNCHECKED, CHECKS_INCOMPLETE, CONTEXT_NOT_FRESH, ENTRY_CHECKLIST_INCOMPLETE,
    HEAD_UNCHANGED, QUESTION_BELOW_THRESHOLD, QUESTION_LIMIT, RESULT_HEAD_MISMATCH,
    VERIFY_CHECKS_EMPTY,
};

const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const HASH: &str = "abababababababababababababababababababababababababababababababab";
const GATE: &str = "6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d6d";
const HEAD: &str = "3f1c2a9b7d4e5f60718293a4b5c6d7e8f9012345";
const PREVIOUS_HEAD: &str = "9a8b7c6d5e4f30211203f4e5d6c7b8a9f0e1d2c3";
const MERGE: &str = "c0ffee1234567890abcdef1234567890abcdef12";
const WAIVER: &str = "7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a";
const RED: &str = "1d2e3f405162738495a6b7c8d9e0f1a2b3c4d5e6";

/// A payload of every kind, with every member its type can carry; the conditional members
/// given where their condition holds.
fn payloads() -> Vec<(&'static str, Value)> {
    let file = json!({"file": format!("wayloop/blobs/{HASH}"), "sha256": HASH});
    let limits = json!({
        "turns_per_issue": 20, "attempts": 3, "same_failure": 2, "executor_retries": 0,
        "lease_minutes": 120, "waived_roadmap_changes": 0, "questions_per_issue": 3,
        "question_min_redo_turns": 3, "checks_wait_minutes": 60
    });
    let budgets = json!({
        "council": 1, "planning": 500_000, "sprint": 3_000_000, "milestone": 0, "issue": 400_000
    });
    let ledger_budgets =
        json!({"handover": 1200, "session": 1500, "issue": 2000, "milestone": 4000});
    let areas = json!([{"name": "core", "paths": ["crates/wayloop-core/**"], "tier": "contract"}]);
    let budget =
        json!({"scope": {"kind": "milestone", "id": "M1"}, "budget": 10, "provider_tokens": 12});
    vec![
        (
            "approval_recorded",
            json!({"approves": "gate", "gate": GATE, "decision": "approve", "by": "@example-owner", "proposal_sha256": HASH}),
        ),
        (
            "approval_recorded",
            json!({
                "approves": "status_change", "decision": "approve", "by": "@example-owner",
                "status_change": {"artifact": "SPEC-0009", "from": "draft", "to": "approved"}
            }),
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
                "passing_checks": ["docs"],
                "failing_items": ["C3", "C10"],
                "note": {"tried": "A cache.", "failed": "unit", "first_error": "assertion failed", "next": "Drop the cache."}
            }),
        ),
        (
            "attempt_failed",
            json!({
                "attempt": 3, "source": "review", "failing_checks": [], "passing_checks": [], "failing_items": [],
                "uncovered_units": ["0009/R10/AC1", "0009/R6/AC3"],
                "note": {"tried": "A cache.", "failed": "review", "first_error": "uncovered", "next": "Test AC3."}
            }),
        ),
        (
            "attempt_failed",
            json!({
                "attempt": 4, "source": "pull_request_checks", "failing_checks": ["rust"],
                "passing_checks": ["docs"],
                "failing_items": ["C6"],
                "note": {"tried": "A cache.", "failed": "rust", "first_error": "timeout", "next": "Retry."}
            }),
        ),
        (
            "attempt_failed",
            json!({
                "attempt": 1, "source": "checklist", "failing_checks": [], "passing_checks": [], "failing_items": [],
                "note": {"tried": "A cache.", "failed": "C4 refuted", "first_error": "no test", "next": "Add it."}
            }),
        ),
        (
            "attempt_failed",
            json!({
                "attempt": 1, "source": "lane_overlap", "failing_checks": [], "passing_checks": [], "failing_items": [],
                "note": {"tried": "A cache.", "failed": "lane", "first_error": "crates/b/x.rs", "next": "Rebuild."}
            }),
        ),
        (
            "attempt_failed",
            json!({
                "attempt": 2, "source": "lease_expired", "failing_checks": [], "passing_checks": [], "failing_items": [],
                "note": {"tried": "A cache.", "failed": "lease", "first_error": "no heartbeat", "next": "Claim again."}
            }),
        ),
        (
            "branch_changes_observed",
            json!({
                "branch": "feat/12-record-time-entry", "head_sha": HEAD, "part": 1, "parts": 2,
                "paths": ["crates/a.rs", "docs/b.md", "perch\u{e9}.md"], "status_changes": []
            }),
        ),
        (
            "branch_changes_observed",
            json!({
                "branch": "feat/12-record-time-entry", "head_sha": HEAD, "part": 2, "parts": 2,
                "paths": ["specs/0009-x/spec.md"],
                "status_changes": [
                    {"artifact": "SPEC-0009", "from": "draft", "to": "approved"},
                    {"artifact": "TASK-0001", "from": "approved", "to": "done"}
                ]
            }),
        ),
        ("budget_exhausted", budget),
        (
            "budget_exhausted",
            json!({"scope": {"kind": "issue", "id": "TASK-0001"}, "budget": 10, "provider_tokens": 10}),
        ),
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
            "checkout_released",
            json!({"holder": "agent-lane-1", "reason": "held"}),
        ),
        (
            "checklist_item_checked",
            json!({"item": "C2", "step": "build", "by": {"executor": "claude_code", "holder": "agent-lane-1"}, "evidence": {"form": "red_commit", "red_commit": RED}}),
        ),
        (
            "checklist_item_checked",
            json!({"item": "C3", "step": "build", "by": {"executor": "claude_code", "holder": "agent-lane-1"}, "evidence": {"form": "head_sha", "head_sha": HEAD}}),
        ),
        (
            "checklist_item_checked",
            json!({
                "item": "C1", "step": "reanalysis", "by": {"executor": "claude_code", "holder": "agent-lane-1"},
                "evidence": {"form": "citations", "citations": [{"role": "code", "file": "src/a.rs", "line": 4, "end_line": 9}]}
            }),
        ),
        (
            "checklist_item_checked",
            json!({"item": "C6", "step": "pull_request", "evidence": {"form": "head_sha", "head_sha": HEAD}}),
        ),
        (
            "checklist_item_confirmed",
            json!({"item": "C3", "source": "engine", "head_sha": HEAD}),
        ),
        (
            "checklist_item_confirmed",
            json!({"item": "C1", "source": "agent", "by": {"executor": "codex", "holder": "agent-lane-2"}}),
        ),
        (
            "checklist_item_refuted",
            json!({"item": "C1", "by": {"executor": "codex", "holder": "agent-lane-2"}, "reason": "The cited lines do not record an entry."}),
        ),
        (
            "checklist_items_defined",
            json!({
                "items": [
                    {"id": "C9", "phase": "development", "kind": "test", "test": {"file": "tests/record.rs", "name": "records_a_time_entry"}, "covers": ["0002/R70/AC1", "0002/R70/AC2"]},
                    {"id": "C10", "phase": "development", "kind": "command", "check": "rust"},
                    {"id": "C11", "phase": "development", "kind": "file", "path": "crates/a.rs"},
                    {"id": "C12", "phase": "exploration", "kind": "requirement", "requirement": "0009/R6"},
                    {"id": "C13", "phase": "review", "kind": "requirement", "requirement": "0009/R6/AC3"}
                ]
            }),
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
                    "required_checks": ["rust"], "verify_checks": ["docs", "rust"]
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
                    "recommendation": "Memory, no cost.", "redo_turns": 4
                }
            }),
        ),
        (
            "gate_opened",
            json!({
                "kind": "question",
                "question": {
                    "category": "lane_overlap", "text": "crates/b/x.rs is in lane B.",
                    "options": ["proceed", "rebuild", "wait"],
                    "lane": "lane-b", "paths": ["crates/b/x.rs"]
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
                    "category": "methodology_choice", "text": "Which cache?",
                    "options": ["Memory, no cost.", "Disk, one migration."],
                    "recommendation": "Memory, no cost.", "redo_turns": 0
                },
                "resolution": "recommendation_taken", "profile": "delegated", "critical": true,
                "policy_revision": HASH, "policy_approved_by": "@example-owner"
            }),
        ),
        (
            "gate_waived",
            json!({
                "kind": "question",
                "question": {
                    "category": "lane_overlap", "text": "crates/b/x.rs is in lane B.",
                    "options": ["proceed", "rebuild", "wait"],
                    "lane": "lane-b", "paths": ["crates/b/x.rs"]
                },
                "resolution": "rebuild", "profile": "delegated", "critical": true,
                "policy_revision": HASH, "policy_approved_by": "@example-owner"
            }),
        ),
        (
            "gate_waived",
            json!({
                "kind": "question",
                "question": {
                    "category": "lane_overlap", "text": "crates/b/x.rs is in lane B.",
                    "options": ["proceed", "wait"],
                    "lane": "lane-b", "paths": ["crates/b/x.rs"]
                },
                "resolution": "wait", "profile": "delegated", "critical": true,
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
            "hold_removed",
            json!({"reason": "question", "gate": GATE, "issue_state": "review"}),
        ),
        (
            "hold_removed",
            json!({"reason": "executor_failure", "issue_state": "build"}),
        ),
        ("issue_unblocked", json!({"resumed_at": "pull_request"})),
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
                        "id": "TASK-0001", "type": "task", "status": "approved", "issue": 12, "title": "Record a time entry",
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
                "required_checks": ["docs", "rust"], "verify_checks": ["clippy", "unit"],
                "types": ["docs", "feat", "fix"], "approved_by": "@example-owner", "gate": GATE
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
            json!({"number": 31, "branch": "feat/12-record-time-entry", "head_sha": HEAD, "title": "feat(core): record a time entry [SPEC-0001 R1]", "closing_issues": [12]}),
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
            "ruling_recorded",
            json!({
                "decision": "Keep the cache in memory.", "reason": "One process reads it.",
                "cost_if_wrong": "One migration, about two turns."
            }),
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
                "verifier": {"executor": "codex", "holder": "agent-lane-2"},
                "items_due": ["C1", "C12"]
            }),
        ),
        (
            "step_started",
            json!({
                "step": "counter_review", "executor": "codex", "turn": true, "attempt": 1,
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
        .validate(document, EVENT_SCHEMA)
        .kept()
        .to_vec();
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
fn the_registered_kinds_are_the_50_kinds_of_the_plan() {
    let registered: BTreeSet<String> = EVENTS.iter().map(|c| c.name.to_owned()).collect();
    assert_eq!(registered.len(), 50);
    // #48, decided by the maintainer on 2026-12-19: every removal of a hold is recorded.
    assert!(registered.contains("hold_removed"));
    // SPEC-0003 R65, AC74: 0.1.0 registers `ruling_recorded` and the four checklist kinds, so
    // that no ledger needs `min_engine_version_raised` for them.
    for kind in [
        "ruling_recorded",
        "checklist_items_defined",
        "checklist_item_checked",
        "checklist_item_confirmed",
        "checklist_item_refuted",
    ] {
        assert!(registered.contains(kind), "{kind}");
    }
    // A kind of the catalogue outside the slice is not registered.
    for outside in [
        "subject_stopped",
        "loop_paused",
        "loop_resumed",
        "counter_review_recorded",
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
        other["kind"] = json!("loop_paused");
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
        assert!(message.contains("sorted by its key"), "{message}");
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
            "held",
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

/// Each payload of `cases` is refused with `requires` at each of its members, in order: the
/// members its condition requires and it leaves out.
fn assert_required_with_their_condition<const N: usize>(cases: [(&str, Value, Vec<&str>); N]) {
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
            "hold_removed",
            json!({"reason": "question", "issue_state": "review"}),
            vec!["gate"],
        ),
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
            vec!["lens", "items_due", "verifier"],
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
    assert_required_with_their_condition(cases);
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
            "approvers": [],
            "limits": {
                "turns_per_issue": 1, "attempts": 1, "same_failure": 1, "executor_retries": 0,
                "lease_minutes": 1, "waived_roadmap_changes": 0, "questions_per_issue": 0,
                "question_min_redo_turns": 0, "checks_wait_minutes": 1
            },
            "budgets": {"council": 1, "planning": 1, "sprint": 1, "milestone": 1, "issue": 1},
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
fn the_members_of_the_pattern_audit_are_required_with_their_condition() {
    // SPEC-0002, Events, as amended by #376 (task T2d): the verifier of `counter_review`, the
    // `redo_turns` of `decision` and `methodology_choice`, the member that an approval approves,
    // the member of the form of an evidence, and the agent or the head of a confirmation.
    let cases = [
        (
            "step_started",
            json!({"step": "counter_review", "turn": true, "attempt": 1}),
            vec!["verifier"],
        ),
        (
            "gate_opened",
            json!({"kind": "question", "question": {"category": "decision", "text": "Which?", "options": []}}),
            vec!["question/redo_turns"],
        ),
        (
            "gate_opened",
            json!({"kind": "question", "question": {"category": "methodology_choice", "text": "Which?", "options": []}}),
            vec!["question/redo_turns"],
        ),
        // R85 (#48, decided by the maintainer on 2026-12-19): a `lane_overlap` names its lane
        // and its overlapping paths.
        (
            "gate_opened",
            json!({"kind": "question", "question": {"category": "lane_overlap", "text": "Overlap.", "options": ["proceed", "rebuild", "wait"]}}),
            vec!["question/lane", "question/paths"],
        ),
        // ADR 0009 C4: a choice is a discriminant and the member it names (#393, decided by
        // the maintainer on 2026-11-30).
        (
            "approval_recorded",
            json!({"approves": "status_change", "decision": "approve", "by": "@example-owner"}),
            vec!["status_change"],
        ),
        (
            "approval_recorded",
            json!({"approves": "gate", "decision": "approve", "by": "@example-owner"}),
            vec!["gate"],
        ),
        (
            "checklist_item_checked",
            json!({"item": "C1", "step": "build", "by": agent("a"), "evidence": {"form": "head_sha"}}),
            vec!["evidence/head_sha"],
        ),
        (
            "checklist_item_checked",
            json!({"item": "C1", "step": "build", "by": agent("a"), "evidence": {"form": "red_commit"}}),
            vec!["evidence/red_commit"],
        ),
        (
            "checklist_item_checked",
            json!({"item": "C1", "step": "build", "by": agent("a"), "evidence": {"form": "citations"}}),
            vec!["evidence/citations"],
        ),
        (
            "checklist_item_confirmed",
            json!({"item": "C1", "source": "agent"}),
            vec!["by"],
        ),
        (
            "checklist_item_confirmed",
            json!({"item": "C1", "source": "engine"}),
            vec!["head_sha"],
        ),
    ];
    assert_required_with_their_condition(cases);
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
            policy_with(
                "waived_gates",
                json!({"kind": "specification", "tiers": ["small"]}),
            ),
            true,
        ),
        (
            "plan_observed",
            json!({"plan_sha256": HASH, "part": 2, "parts": 1, "items": []}),
            true,
        ),
        (
            "branch_changes_observed",
            json!({"branch": "feat/12-x", "head_sha": HEAD, "part": 3, "parts": 2, "paths": [], "status_changes": []}),
            true,
        ),
    ]
}

/// One case per rule of the subject, the question and the configuration of a gate.
fn gate_rule_cases() -> Vec<RuleCase> {
    let question =
        json!({"category": "decision", "redo_turns": 3, "text": "Which?", "options": ["A."]});
    vec![
        (
            "gate_opened",
            json!({"kind": "brief", "subject": "BRIEF-0001", "question": question}),
            true,
        ),
        // R85 (#48, decided by the maintainer on 2026-12-19): the lane and the paths only for
        // `lane_overlap`, and at least one path.
        (
            "gate_opened",
            json!({"kind": "question", "question": {"category": "decision", "redo_turns": 3,
                "text": "Which?", "options": ["A."], "lane": "lane-b", "paths": ["a.rs"]}}),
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
            json!({"kind": "question", "question": {"category": "decision", "redo_turns": 3, "text": "Which?", "options": ["A."], "recommendation": "B."}}),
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
            waived(
                "specification",
                json!({"subject": "SPEC-0001", "tier": "small"}),
            ),
            true,
        ),
        (
            "gate_waived",
            waived("merge", json!({"subject": "TASK-0001", "tier": "small"})),
            true,
        ),
        (
            "gate_waived",
            waived("merge", json!({"tier": "small"})),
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
        "types": ["feat", "fix"], "verify_checks": ["rust"], "approved_by": "@example-owner"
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
    let question = json!({"category": "decision", "redo_turns": 3, "text": "Which?", "options": ["A."], "recommendation": "A."});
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
    let question = json!({"category": "decision", "redo_turns": 3, "text": "Which?", "options": ["A."], "recommendation": "A."});
    let repeated =
        json!({"category": "repeated_failure", "text": "Retry?", "options": ["retry", "stop"]});
    let floor = json!({"category": "security_sensitive_action", "text": "Rotate?", "options": ["A."], "recommendation": "A."});
    let unrecommended =
        json!({"category": "decision", "redo_turns": 3, "text": "Which?", "options": ["A.", "B."]});
    let misrecommended = json!({"category": "decision", "redo_turns": 3, "text": "Which?", "options": ["A."], "recommendation": "B."});
    let overlap = |options: Value| {
        json!({"category": "lane_overlap", "text": "crates/b/x.rs is in lane B.", "options": options,
            "lane": "lane-b", "paths": ["crates/b/x.rs"]})
    };
    let all = overlap(json!(["proceed", "rebuild", "wait"]));
    let proceed = overlap(json!(["proceed"]));
    vec![
        // A waived `lane_overlap` takes `rebuild` when its question offers it, else `wait` when
        // it offers that, else it is not waived (Q4 and Q5 of #515, decided by the maintainer
        // on 2026-12-24).
        (
            "gate_waived",
            waived(
                "question",
                json!({"question": all, "resolution": "wait", "critical": true}),
            ),
            true,
        ),
        (
            "gate_waived",
            waived(
                "question",
                json!({"question": overlap(json!(["proceed", "wait"])), "resolution": "rebuild", "critical": true}),
            ),
            true,
        ),
        (
            "gate_waived",
            waived(
                "question",
                json!({"question": proceed, "resolution": "wait", "critical": true}),
            ),
            true,
        ),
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
            json!({"attempt": 1, "source": "verification", "failing_checks": ["unit"], "passing_checks": [], "failing_items": [], "uncovered_units": ["0009/R6/AC3"], "note": note}),
            true,
        ),
        (
            "issue_blocked",
            json!({"reason": "turn_limit", "gate": GATE}),
            true,
        ),
        // #48, decided by the maintainer on 2026-12-19: a removed hold names its gate only for a
        // question, as the hold it removes.
        (
            "hold_removed",
            json!({"reason": "turn_limit", "gate": GATE, "issue_state": "build"}),
            true,
        ),
        (
            "hold_removed",
            json!({"reason": "turn_limit", "issue_state": "build"}),
            false,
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
        ("title", json!("Record a time entry")),
        ("branch_type", json!("fix")),
    ];
    typed.into_iter().map(|(member, value)| {
        let mut item = json!({"id": "BRIEF-0001", "type": "brief", "status": "draft"});
        item[member] = value;
        let payload = json!({"plan_sha256": HASH, "part": 1, "parts": 1, "items": [item]});
        ("plan_observed", payload, true)
    })
}

#[test]
fn a_task_item_of_the_plan_carries_its_title() {
    // #48, decided by the maintainer on 2026-12-19: the branch of a claim derives from the plan.
    let item = json!({"id": "TASK-0001", "type": "task", "status": "approved", "issue": 12,
        "title": "Record a time entry", "specification": [], "depends_on": []});
    let payload = json!({"plan_sha256": HASH, "part": 1, "parts": 1, "items": [item]});
    let document = event_of_no_issue("plan_observed", payload);
    let contract = contract("plan_observed");
    assert_eq!(errors(&contract, &document), [], "{document}");
    let read = (contract.files[0].registered.reread)(&document);
    assert!(read.is_ok(), "{read:?}");
    // The title is required for a task (#48, decided by the orchestrator on 2026-12-20, approved by the maintainer on 2026-12-20, pending
    // the maintainer's approval of the pull request): a tracker task always has one.
    let mut untitled = document.clone();
    if let Some(item) = untitled["payload"]["items"][0].as_object_mut() {
        item.remove("title");
    }
    let found = errors(&contract, &untitled);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].pointer().as_str(), "/payload/items/0/title");
}

#[test]
fn a_task_item_of_the_plan_carries_its_branch_type_beside_its_artifact_type() {
    // SPEC-0002 T13 (#529): `branch_type` names the type of the branch, so `type` keeps the
    // artifact type of the item (B10); it is optional, and its absence is the task without one.
    let item = json!({"id": "TASK-0001", "type": "task", "status": "approved", "issue": 12,
        "title": "Record a time entry", "specification": [], "depends_on": [],
        "branch_type": "fix"});
    let payload = json!({"plan_sha256": HASH, "part": 1, "parts": 1, "items": [item]});
    let document = event_of_no_issue("plan_observed", payload);
    let contract = contract("plan_observed");
    assert_eq!(errors(&contract, &document), [], "{document}");
    let read = (contract.files[0].registered.reread)(&document);
    assert!(read.is_ok(), "{read:?}");
    let read: wayloop_schemas::event::machine::PlanObserved =
        serde_json::from_value(document["payload"].clone()).unwrap();
    let task = &read.items[0];
    assert_eq!(task.kind, wayloop_schemas::artifact::ArtifactKind::Task);
    assert_eq!(
        task.branch_type
            .as_ref()
            .map(wayloop_schemas::value::PolicyName::as_str),
        Some("fix")
    );
    // A branch type out of the form of a name of the policy is refused by the schema.
    let mut wrong = document.clone();
    wrong["payload"]["items"][0]["branch_type"] = json!("Fix");
    let found = errors(&contract, &wrong);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].pointer().as_str(), "/payload/items/0/branch_type");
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
        .chain(checklist_rule_cases())
        .chain(audit_rule_cases())
        .chain(passing_checks_rule_cases())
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

fn opened_event(closing: Value) -> Value {
    let mut payload =
        json!({"number": 31, "branch": "feat/12-x", "head_sha": HEAD, "title": "feat(core): x"});
    payload["closing_issues"] = closing;
    event("pull_request_opened", payload)
}

#[test]
fn the_issues_a_pull_request_closes_are_sorted_by_number_and_at_most_two() {
    // SPEC-0003 Payloads, SPEC-0002 I15 ((o) of T7a, decided by the maintainer on 2026-12-23; its
    // form, Q1 (a) of #515, decided by the maintainer on 2026-12-24): `closing_issues` is
    // required, `[]` when the body closes none, sorted by number (`#9` before `#10`), each once,
    // and holds at most the two that the reading of SPEC-0001 R10 keeps.
    let contract = contract("pull_request_opened");
    let read = contract.files[0].registered.reread;
    for accepted in [json!([]), json!([12]), json!([9, 10])] {
        let document = opened_event(accepted);
        assert_eq!(errors(&contract, &document), []);
        assert!(read(&document).is_ok());
    }
    for (closing, reason) in [
        (json!([12, 12]), Reason::Duplicate),
        (json!([10, 9]), Reason::Syntax),
    ] {
        let document = opened_event(closing);
        assert_eq!(errors(&contract, &document), []);
        let refused = read(&document).unwrap_err();
        assert_eq!(refusal_reason(&refused.to_string()), Some(reason));
    }
    assert_eq!(
        found(&errors(&contract, &opened_event(json!([1, 2, 3])))),
        [("/payload/closing_issues".to_owned(), Reason::Length)]
    );
    assert_eq!(
        found(&errors(&contract, &opened_event(json!([0])))),
        [("/payload/closing_issues/0".to_owned(), Reason::Range)]
    );
}

#[test]
fn a_lane_overlap_names_at_least_one_path() {
    // R85 (#48, decided by the maintainer on 2026-12-19): the schema refuses `paths: []` with
    // `length`, as it refuses an empty list of uncovered units.
    let document = event(
        "gate_opened",
        json!({"kind": "question", "question": {"category": "lane_overlap", "text": "Overlap.",
            "options": ["proceed", "rebuild", "wait"], "lane": "lane-b", "paths": []}}),
    );
    assert_eq!(
        found(&errors(&contract("gate_opened"), &document)),
        [("/payload/question/paths".to_owned(), Reason::Length)]
    );
}

#[test]
fn a_review_that_failed_names_at_least_one_uncovered_unit() {
    let note = json!({"tried": "t", "failed": "f", "first_error": "e", "next": "n"});
    let document = event(
        "attempt_failed",
        json!({"attempt": 1, "source": "review", "failing_checks": [], "passing_checks": [], "failing_items": [], "uncovered_units": [], "note": note}),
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

/// The agent of a check, a confirmation or a refutation.
fn agent(holder: &str) -> Value {
    json!({"executor": "claude_code", "holder": holder})
}

/// One case per rule of one checklist event that the subset cannot state (SPEC-0003, Payloads;
/// #376): the identifiers of a definition in the order the engine assigns them, the target of
/// the kind of each item, the member of the form of the evidence and no other, a citation in
/// order, the agent of an agent confirmation only, the head of an engine confirmation only, and
/// the issue of the header always, for the checklist events and for `ruling_recorded`.
fn checklist_rule_cases() -> Vec<RuleCase> {
    let item =
        |id: &str| json!({"id": id, "phase": "development", "kind": "command", "check": "rust"});
    let checked = json!({
        "item": "C1", "step": "build", "by": agent("a"),
        "evidence": {"form": "head_sha", "head_sha": HEAD}
    });
    vec![
        // Identifiers from the next free one, in order, each once: `C<k>` then `C<k+1>`.
        (
            "checklist_items_defined",
            json!({"items": [item("C2"), item("C1")]}),
            true,
        ),
        (
            "checklist_items_defined",
            json!({"items": [item("C1"), item("C3")]}),
            true,
        ),
        (
            "checklist_items_defined",
            json!({"items": [item("C1"), item("C1")]}),
            true,
        ),
        // The issue of the header is always given.
        (
            "checklist_items_defined",
            json!({"items": [item("C1")]}),
            false,
        ),
        // Only the target member of the kind of the item is given (#393, decided by the
        // maintainer on 2026-11-30).
        (
            "checklist_items_defined",
            json!({"items": [{"id": "C1", "phase": "development", "kind": "command", "check": "rust", "path": "a.rs"}]}),
            true,
        ),
        (
            "checklist_items_defined",
            json!({"items": [{"id": "C1", "phase": "development", "kind": "file", "path": "a.rs", "requirement": "0002/R70/AC1"}]}),
            true,
        ),
        (
            "checklist_items_defined",
            json!({"items": [{"id": "C1", "phase": "development", "kind": "requirement", "requirement": "0002/R70/AC1", "test": {"file": "a.rs", "name": "t"}}]}),
            true,
        ),
        ("checklist_item_checked", checked, false),
        // The member of the form of the evidence and no other (ADR 0009 C4; #393, decided by
        // the maintainer on 2026-11-30).
        (
            "checklist_item_checked",
            json!({"item": "C1", "step": "build", "by": agent("a"), "evidence": {"form": "head_sha", "head_sha": HEAD, "red_commit": RED}}),
            true,
        ),
        (
            "checklist_item_checked",
            json!({
                "item": "C1", "step": "build", "by": agent("a"),
                "evidence": {
                    "form": "red_commit", "red_commit": RED,
                    "citations": [{"role": "code", "file": "a.rs", "line": 1, "end_line": 1}]
                }
            }),
            true,
        ),
        // The last line of a citation is not before its first.
        (
            "checklist_item_checked",
            json!({
                "item": "C1", "step": "reanalysis", "by": agent("a"),
                "evidence": {"form": "citations", "citations": [{"role": "code", "file": "a.rs", "line": 9, "end_line": 4}]}
            }),
            true,
        ),
        // An engine confirmation names no agent, an agent confirmation no head.
        (
            "checklist_item_confirmed",
            json!({"item": "C1", "source": "engine", "head_sha": HEAD, "by": agent("a")}),
            true,
        ),
        (
            "checklist_item_confirmed",
            json!({"item": "C1", "source": "agent", "by": agent("a"), "head_sha": HEAD}),
            true,
        ),
        (
            "checklist_item_refuted",
            json!({"item": "C1", "by": agent("a"), "reason": "No test."}),
            false,
        ),
        (
            "ruling_recorded",
            json!({"decision": "Keep it.", "reason": "One reader.", "cost_if_wrong": "One turn."}),
            false,
        ),
    ]
}

/// One case per rule of the passing checks of `attempt_failed` (R27; #505, decided by the
/// maintainer on 2026-12-22): only the sources that run checks name them, and a check is never
/// both failing and passing.
fn passing_checks_rule_cases() -> Vec<RuleCase> {
    let note = json!({"tried": "t", "failed": "f", "first_error": "e", "next": "n"});
    let failed = |source: &str, failing: Value, passing: Value| {
        json!({"attempt": 1, "source": source, "failing_checks": failing,
            "passing_checks": passing, "failing_items": [], "note": note})
    };
    vec![
        (
            "attempt_failed",
            failed("lane_overlap", json!([]), json!(["rust"])),
            true,
        ),
        (
            "attempt_failed",
            failed("verification", json!(["docs", "rust"]), json!(["rust"])),
            true,
        ),
        (
            "attempt_failed",
            failed(
                "pull_request_checks",
                json!(["rust"]),
                json!(["docs", "rust"]),
            ),
            true,
        ),
    ]
}

/// One case per rule of the members of the pattern audit in the payloads of SPEC-0002 (#376).
fn audit_rule_cases() -> Vec<RuleCase> {
    let change = json!({"artifact": "SPEC-0009", "from": "draft", "to": "approved"});
    let note = json!({"tried": "t", "failed": "f", "first_error": "e", "next": "n"});
    let failed = |source: &str| json!({"attempt": 1, "source": source, "failing_checks": [], "passing_checks": [], "failing_items": ["C1"], "note": note});
    vec![
        // `redo_turns` is a member of the questions of `decision` and `methodology_choice` only.
        (
            "gate_opened",
            json!({"kind": "question", "question": {"category": "broken_plan", "text": "Which?", "options": [], "redo_turns": 2}}),
            true,
        ),
        // `approval_recorded` gives the member that `approves` names and not the other, and a
        // status change is accepted by an approval only.
        (
            "approval_recorded",
            json!({"approves": "status_change", "gate": GATE, "decision": "approve", "by": "@example-owner", "status_change": change}),
            true,
        ),
        (
            "approval_recorded",
            json!({"approves": "gate", "gate": GATE, "decision": "approve", "by": "@example-owner", "status_change": change}),
            true,
        ),
        (
            "approval_recorded",
            json!({"approves": "status_change", "decision": "reject", "by": "@example-owner", "status_change": change}),
            true,
        ),
        (
            "approval_recorded",
            json!({"approves": "status_change", "decision": "approve", "by": "@example-owner", "status_change": change, "proposal_sha256": HASH}),
            true,
        ),
        // A status change changes the status, and only the last part of a head carries them.
        (
            "branch_changes_observed",
            json!({
                "branch": "feat/12-x", "head_sha": HEAD, "part": 2, "parts": 2, "paths": [],
                "status_changes": [{"artifact": "SPEC-0009", "from": "draft", "to": "draft"}]
            }),
            true,
        ),
        (
            "branch_changes_observed",
            json!({"branch": "feat/12-x", "head_sha": HEAD, "part": 1, "parts": 2, "paths": [], "status_changes": [change]}),
            true,
        ),
        // The items due only for `review`; the verifier only for `review` and `counter_review`.
        (
            "step_started",
            json!({"step": "build", "turn": true, "attempt": 1, "items_due": []}),
            true,
        ),
        (
            "step_started",
            json!({"step": "build", "turn": true, "attempt": 1, "verifier": agent("a")}),
            true,
        ),
        (
            "step_started",
            json!({"step": "counter_review", "turn": true, "attempt": 1, "verifier": agent("a"), "lens": "proof"}),
            true,
        ),
        // A failed review names its uncovered units, with the new sources too.
        (
            "attempt_failed",
            json!({"attempt": 1, "source": "checklist", "failing_checks": [], "passing_checks": [], "failing_items": [], "uncovered_units": ["0009/R6/AC3"], "note": note}),
            true,
        ),
        // Only the checks name failing items (#393, decided by the maintainer on 2026-11-30).
        ("attempt_failed", failed("checklist"), true),
        ("attempt_failed", failed("lane_overlap"), true),
        ("attempt_failed", failed("merge_rejected"), true),
        // An expired lease names no failing item either (#359, decided by the maintainer on
        // 2026-12-19).
        ("attempt_failed", failed("lease_expired"), true),
    ]
}

#[test]
fn a_definition_holds_at_least_one_item() {
    // SPEC-0003, Payloads: `items` of `checklist_items_defined` holds at least one item (#393,
    // decided by the maintainer on 2026-11-30).
    let document = event("checklist_items_defined", json!({"items": []}));
    assert_eq!(
        found(&errors(&contract("checklist_items_defined"), &document)),
        [("/payload/items".to_owned(), Reason::Length)]
    );
}

#[test]
fn verify_checks_are_never_empty() {
    // SPEC-0002 R78: `verify_checks`, sorted, each once, at least one.
    let mut policy = policy_with(
        "kept_gates",
        json!({"kind": "merge", "tiers": ["contract"]}),
    );
    policy["verify_checks"] = json!([]);
    assert_eq!(
        found(&errors(
            &contract("policy_set"),
            &event("policy_set", policy.clone())
        )),
        [("/payload/verify_checks".to_owned(), Reason::Length)]
    );
    policy["verify_checks"] = json!(["rust", "docs"]);
    let refused = (contract("policy_set").files[0].registered.reread)(&event("policy_set", policy))
        .unwrap_err();
    assert_eq!(refusal_reason(&refused.to_string()), Some(Reason::Syntax));
    // A configuration gate that proposes them proposes at least one.
    let proposed = event(
        "gate_opened",
        json!({"kind": "configuration", "subject": "configuration", "configuration": {"verify_checks": []}}),
    );
    assert_eq!(
        found(&errors(&contract("gate_opened"), &proposed)),
        [(
            "/payload/configuration/verify_checks".to_owned(),
            Reason::Length
        )]
    );
}

#[test]
fn the_new_limits_have_their_units_and_minimums() {
    // SPEC-0002, Limits and budgets: questions and the threshold from 0, the wait for checks
    // from 1 minute. The budget of an issue is in provider tokens, as the other budgets, whose
    // minimum the engine checks when it records them (R53, `limit_range`).
    let contract = contract("limits_set");
    let mut payload = payloads()
        .into_iter()
        .find(|(kind, _)| *kind == "limits_set")
        .unwrap()
        .1;
    payload["limits"]["questions_per_issue"] = json!(0);
    payload["limits"]["question_min_redo_turns"] = json!(0);
    assert_eq!(errors(&contract, &event("limits_set", payload.clone())), []);
    payload["limits"]["checks_wait_minutes"] = json!(0);
    payload["budgets"]["issue"] = json!(-1);
    assert_eq!(
        found(&errors(&contract, &event("limits_set", payload))),
        [
            ("/payload/budgets/issue".to_owned(), Reason::Range),
            (
                "/payload/limits/checks_wait_minutes".to_owned(),
                Reason::Range
            )
        ]
    );
}

#[test]
fn ruling_recorded_keeps_cost_if_wrong_as_text() {
    // SPEC-0002 R83: `redo_turns` is a member of a question only; the cost of a ruling stays a
    // text (SPEC-0003 R5).
    let contract = contract("ruling_recorded");
    let schema = payload_schema("ruling_recorded");
    assert_eq!(schema["properties"]["cost_if_wrong"]["type"], "string");
    assert!(schema["properties"].get("redo_turns").is_none());
    let document = event(
        "ruling_recorded",
        json!({"decision": "Keep it.", "reason": "One reader.", "cost_if_wrong": 2}),
    );
    assert_eq!(
        found(&errors(&contract, &document)),
        [("/payload/cost_if_wrong".to_owned(), Reason::Type)]
    );
    // The ruling of a hand-over names no question; the issue of the header is given.
    let plain = event(
        "ruling_recorded",
        json!({"decision": "Keep it.", "reason": "One reader.", "cost_if_wrong": "One turn."}),
    );
    assert_eq!(errors(&contract, &plain), []);
    let mut no_issue = plain;
    no_issue.as_object_mut().unwrap().remove("issue");
    let refused = (contract.files[0].registered.reread)(&no_issue).unwrap_err();
    assert_eq!(refusal_reason(&refused.to_string()), Some(Reason::Conflict));
}

#[test]
fn step_started_names_no_context() {
    // SPEC-0002 R84, critic finding 4: the context of a dispatch is the hash of its
    // `step_started`, so no member names it.
    let document = event(
        "step_started",
        json!({"step": "build", "turn": true, "attempt": 1, "context": HASH}),
    );
    assert_eq!(
        found(&errors(&contract("step_started"), &document)),
        [("/payload/context".to_owned(), Reason::UnknownField)]
    );
}

/// A definition of one item `C1` of `development` of the evidence kind `kind`, with the members
/// `targets`.
fn item_with(kind: &str, targets: &Value) -> Value {
    let mut item = targets.clone();
    item["id"] = json!("C1");
    item["phase"] = json!("development");
    item["kind"] = json!(kind);
    // A `test` item names the coverage units it verifies (R97; #426).
    if kind == "test" && item.get("covers").is_none() {
        item["covers"] = json!(["0002/R70/AC1"]);
    }
    event("checklist_items_defined", json!({"items": [item]}))
}

/// The one error of `document`, as its pointer, its reason and its fix.
fn only_error(contract: &Contract, document: &Value) -> (String, Reason, Option<Value>) {
    let errors = errors(contract, document);
    let [error] = errors.as_slice() else {
        panic!("one error expected for {document}: {errors:?}");
    };
    (
        error.pointer().as_str().to_owned(),
        error.reason(),
        error.fix().cloned(),
    )
}

#[test]
fn the_target_of_an_item_is_the_member_of_its_kind() {
    // SPEC-0002, Items; SPEC-0003, Payloads: one member of the item per evidence kind, each with
    // one meaning and one form: `check` the name of a check as the policy names it, `path` a
    // project path, `test` the file and the name of a test, `requirement` a requirement or one of
    // its acceptance criteria. The member of the kind is required by the schema, and every other
    // is refused by the type (#393, decided by the maintainer on 2026-11-30).
    let contract = contract("checklist_items_defined");
    let read = contract.files[0].registered.reread;
    for (kind, targets) in [
        ("command", json!({"check": "rust"})),
        // Any name the policy accepts for a check, whatever its spelling.
        ("command", json!({"check": "CI / rust (ubuntu)"})),
        ("command", json!({"check": "lint\\windows"})),
        ("file", json!({"path": "crates/wayloop-core/src/lib.rs"})),
        (
            "test",
            json!({"test": {"file": "tests/a.rs", "name": "a_case"}}),
        ),
        ("requirement", json!({"requirement": "0002/R70"})),
        ("requirement", json!({"requirement": "0002/R70/AC100"})),
    ] {
        let document = item_with(kind, &targets);
        assert_eq!(errors(&contract, &document), [], "{kind} {targets}");
        assert_eq!(read(&document).unwrap(), document, "{kind} {targets}");
    }
    // The member of the kind is required by the schema.
    let item = "/payload/items/0";
    for (kind, member) in [
        ("command", "check"),
        ("file", "path"),
        ("test", "test"),
        ("requirement", "requirement"),
    ] {
        let (at, reason, _) = only_error(&contract, &item_with(kind, &json!({})));
        assert_eq!(
            (at, reason),
            (format!("{item}/{member}"), Reason::Requires),
            "{kind}"
        );
    }
}

#[test]
fn each_target_member_is_checked_in_its_form() {
    // #393, decided by the maintainer on 2026-11-30: each member in its format, with a fix only
    // when a value that can be written exists; the test is `{file, name}`, closed; no member
    // `evidence` or `target` remains.
    let contract = contract("checklist_items_defined");
    let item = "/payload/items/0";
    for (kind, targets, pointer, fix) in [
        (
            "file",
            json!({"path": "src\\lib.rs"}),
            "path",
            Some(json!("src/lib.rs")),
        ),
        ("file", json!({"path": "/etc/passwd"}), "path", None),
        ("file", json!({"path": "../a.rs"}), "path", None),
        (
            "test",
            json!({"test": {"file": "tests\\a.rs", "name": "t"}}),
            "test/file",
            Some(json!("tests/a.rs")),
        ),
        (
            "test",
            json!({"test": {"file": "/a.rs", "name": "t"}}),
            "test/file",
            None,
        ),
        (
            "requirement",
            json!({"requirement": "0002/r70"}),
            "requirement",
            Some(json!("0002/R70")),
        ),
        (
            "requirement",
            json!({"requirement": "SPEC-0002/R70/ac3"}),
            "requirement",
            Some(json!("0002/R70/AC3")),
        ),
        (
            "requirement",
            json!({"requirement": "0002/R70/AC0"}),
            "requirement",
            None,
        ),
        (
            "requirement",
            json!({"requirement": "crates/a.rs"}),
            "requirement",
            None,
        ),
    ] {
        assert_eq!(
            only_error(&contract, &item_with(kind, &targets)),
            (format!("{item}/{pointer}"), Reason::Syntax, fix),
            "{targets}"
        );
    }
    // The test is `{file, name}`, closed.
    for (targets, pointer, reason) in [
        (
            json!({"test": {"file": "tests/a.rs"}}),
            "test/name",
            Reason::Missing,
        ),
        (
            json!({"test": {"file": "tests/a.rs", "name": "t", "line": 3}}),
            "test/line",
            Reason::UnknownField,
        ),
    ] {
        let (at, found_reason, _) = only_error(&contract, &item_with("test", &targets));
        assert_eq!(
            (at, found_reason),
            (format!("{item}/{pointer}"), reason),
            "{targets}"
        );
    }
    // No member `evidence` or `target` remains.
    for member in ["evidence", "target"] {
        let mut targets = json!({"check": "rust"});
        targets[member] = json!("rust");
        let (at, reason, _) = only_error(&contract, &item_with("command", &targets));
        assert_eq!(
            (at, reason),
            (format!("{item}/{member}"), Reason::UnknownField)
        );
    }
}

#[test]
fn an_item_is_identified_in_the_format_item_id() {
    // `C` and a number from 1 without a leading zero, in the format `item-id` (#393, decided by
    // the maintainer on 2026-11-30): the interpreter refuses another form with `syntax`, with a
    // fix only when an identifier can be written from it, and the type refuses it too.
    let contract = contract("checklist_items_defined");
    let read = contract.files[0].registered.reread;
    let with = |id: &str| {
        event(
            "checklist_items_defined",
            json!({"items": [{"id": id, "phase": "development", "kind": "command", "check": "rust"}]}),
        )
    };
    for id in ["C1", "C9", "C10"] {
        assert_eq!(errors(&contract, &with(id)), [], "{id}");
    }
    for (id, fix) in [
        ("c1", Some("C1")),
        ("C01", Some("C1")),
        ("C-1", Some("C1")),
        ("C0", None),
        ("Q1", None),
        ("C", None),
        ("C1a", None),
    ] {
        assert_eq!(
            only_error(&contract, &with(id)),
            (
                "/payload/items/0/id".to_owned(),
                Reason::Syntax,
                fix.map(|f| json!(f))
            ),
            "{id}"
        );
        let refused = read(&with(id)).expect_err(id);
        assert_eq!(
            refusal_reason(&refused.to_string()),
            Some(Reason::Syntax),
            "{id}"
        );
    }
    // The lists of identifiers carry the format on each element.
    let started = self::contract("step_started").files[0];
    let schema = contract_schema(started.registered, started.direction).unwrap();
    let due = &schema["$defs"]["StepStarted"]["properties"]["items_due"];
    assert_eq!(due["items"]["format"], "item-id", "{due}");
}

#[test]
fn the_lists_of_items_are_sorted_by_the_number_of_their_identifiers() {
    // The identifiers are assigned in order from C1 (SPEC-0002 Q39), so `C10` follows `C9`.
    let read = contract("step_started").files[0].registered.reread;
    let due = |items: Value| {
        event(
            "step_started",
            json!({
                "step": "review", "turn": true, "attempt": 1, "lens": "proof",
                "verifier": agent("b"), "items_due": items
            }),
        )
    };
    assert!(read(&due(json!(["C9", "C10"]))).is_ok());
    for (items, reason) in [
        (json!(["C10", "C9"]), Reason::Syntax),
        (json!(["C9", "C9"]), Reason::Duplicate),
    ] {
        let refused = read(&due(items)).unwrap_err();
        assert_eq!(refusal_reason(&refused.to_string()), Some(reason));
    }
}

/// The payload of `kind`, read from `payload` into its type.
fn read<T: serde::de::DeserializeOwned>(payload: Value) -> T {
    serde_json::from_value(payload).unwrap()
}

/// A definition of the items `ids`, each a `requirement` of `exploration`.
fn defined(ids: &[&str]) -> ChecklistItemsDefined {
    let items: Vec<Value> = ids
        .iter()
        .map(|id| json!({"id": id, "phase": "exploration", "kind": "requirement", "requirement": "0009/R6"}))
        .collect();
    read(json!({"items": items}))
}

/// A check of `item` with citations, the evidence of a `requirement`.
fn checked(item: &str) -> ChecklistItemChecked {
    read(json!({
        "item": item, "step": "reanalysis", "by": agent("a"),
        "evidence": {"form": "citations", "citations": [{"role": "code", "file": "src/a.rs", "line": 1, "end_line": 2}]}
    }))
}

/// An agent confirmation of `item`.
fn confirmed(item: &str) -> ChecklistItemConfirmed {
    read(json!({"item": item, "source": "agent", "by": agent("b")}))
}

/// A refutation of `item`.
fn refuted(item: &str) -> ChecklistItemRefuted {
    read(json!({"item": item, "by": agent("b"), "reason": "The lines do not do it."}))
}

#[test]
fn ac73_each_rule_of_r64_refuses_its_case_across_the_events_of_an_issue() {
    // SPEC-0003 AC73: given C1 (`exploration`, `requirement`) defined for issue 12.
    let start = || {
        let mut checklist = Checklist::default();
        checklist.define(&defined(&["C1"])).unwrap();
        checklist
    };
    // A check of an item not defined.
    assert!(start().check(&checked("C2")).is_err());
    // A confirmation before the check.
    assert!(start().confirm(&confirmed("C1")).is_err());
    // Evidence of another kind: a red commit for a `requirement`.
    let red: ChecklistItemChecked = read(
        json!({"item": "C1", "step": "reanalysis", "by": agent("a"), "evidence": {"form": "red_commit", "red_commit": RED}}),
    );
    assert!(start().check(&red).is_err());
    // A second definition of C1, or C3 while C2 is the next free identifier.
    assert!(start().define(&defined(&["C1"])).is_err());
    assert!(start().define(&defined(&["C3"])).is_err());
    // A definition refused at its second item adds none of its items: C2 stays the next free
    // identifier (#393, decided by the maintainer on 2026-11-30).
    let mut half = start();
    assert!(half.define(&defined(&["C2", "C4"])).is_err());
    assert_eq!(half, start());
    assert_eq!(half.next_id(), ItemId::from_number(2));
    // A refutation of an item neither checked nor confirmed.
    assert!(start().refute(&refuted("C1")).is_err());
    // A refutation of an item confirmed in the current pass validates.
    let mut checklist = start();
    checklist.check(&checked("C1")).unwrap();
    checklist.confirm(&confirmed("C1")).unwrap();
    checklist.refute(&refuted("C1")).unwrap();
    // An item reopened by `apply` (SPEC-0002 R71) is no longer checked in the current pass.
    checklist.reopen(ItemId::from_number(1).unwrap());
    assert!(checklist.confirm(&confirmed("C1")).is_err());
    assert!(checklist.refute(&refuted("C1")).is_err());
    checklist.check(&checked("C1")).unwrap();
    // A return to `verify` without an attempt sets a confirmed item back to checked (SPEC-0002,
    // Later passes): it is confirmed again, and can still be refuted in between.
    let one = ItemId::from_number(1).unwrap();
    let only_checked = checklist.clone();
    checklist.confirm(&confirmed("C1")).unwrap();
    assert_ne!(checklist, only_checked);
    checklist.unconfirm(one);
    assert_eq!(checklist, only_checked);
    checklist.refute(&refuted("C1")).unwrap();
    checklist.confirm(&confirmed("C1")).unwrap();
    // A dropped item is left as it is by a return.
    let mut kept = start();
    kept.drop_item(one);
    let dropped_before = kept.clone();
    kept.unconfirm(one);
    kept.reopen(one);
    assert_eq!(kept, dropped_before);
    // An item dropped under SPEC-0002 R87 is never checked, confirmed or refuted again.
    let mut dropped = start();
    dropped.drop_item(ItemId::from_number(1).unwrap());
    assert!(dropped.check(&checked("C1")).is_err());
    assert!(dropped.confirm(&confirmed("C1")).is_err());
    assert!(dropped.refute(&refuted("C1")).is_err());
    // The four kinds in a valid order; the next definition starts at C2.
    let mut valid = start();
    valid.define(&defined(&["C2", "C3"])).unwrap();
    valid.check(&checked("C3")).unwrap();
    valid.confirm(&confirmed("C3")).unwrap();
    assert_eq!(valid.next_id(), ItemId::from_number(4));
    // A command item of the phase `review` is the only item the engine checks without an agent.
    let unchecked_by: ChecklistItemChecked = read(
        json!({"item": "C1", "step": "build", "evidence": {"form": "citations", "citations": [{"role": "code", "file": "a.rs", "line": 1, "end_line": 1}]}}),
    );
    assert!(start().check(&unchecked_by).is_err());
}

#[test]
fn the_codes_of_the_checklist_and_of_the_audit_have_their_found_shapes() {
    // SPEC-0002, Errors (#376): one constant per code; only the two codes of the questions and
    // `checklist_item_invalid` for the reason `length` (#426, decided by the maintainer on
    // 2026-12-21, Q71, critic N3) carry `found`, an integer.
    let plain = [
        (&CHECKLIST_ITEMS_UNCHECKED, "checklist_items_unchecked"),
        (
            &CHECKLIST_CONFIRMATION_MISSING,
            "checklist_confirmation_missing",
        ),
        (&ENTRY_CHECKLIST_INCOMPLETE, "entry_checklist_incomplete"),
        (&VERIFY_CHECKS_EMPTY, "verify_checks_empty"),
        (&CHECKS_INCOMPLETE, "checks_incomplete"),
        (&CHECK_UNEXPECTED, "check_unexpected"),
        (&CONTEXT_NOT_FRESH, "context_not_fresh"),
    ];
    for (code, id) in plain {
        assert_eq!(code.id(), id);
    }
    assert_eq!(
        QUESTION_BELOW_THRESHOLD.code().id(),
        "question_below_threshold"
    );
    assert_eq!(QUESTION_LIMIT.code().id(), "question_limit");
    let at = Pointer::parse("/question/redo_turns").unwrap();
    let below =
        QUESTION_BELOW_THRESHOLD.error("Below.", at.clone(), Reason::Range, &RedoTurns::new(2));
    assert_eq!(below.found(), Some(&json!(2)));
    let limit = QUESTION_LIMIT.error("Limit.", at, Reason::Range, &Questions::new(3));
    assert_eq!(limit.found(), Some(&json!(3)));
    assert_eq!(CHECKLIST_ITEM_INVALID.code().id(), "checklist_item_invalid");
    let declared = Pointer::parse("/declared").unwrap();
    let length = CHECKLIST_ITEM_INVALID.error(
        "Beyond the items of an issue.",
        declared,
        Reason::Length,
        &ItemCount::new(1_025),
    );
    assert_eq!(length.found(), Some(&json!(1_025)));
}

#[test]
fn issue_unblocked_does_not_repeat_the_reason_of_the_last_hold_removed() {
    // #48, decided by the orchestrator on 2026-12-19: the reason of the last hold is in its
    // `hold_removed`, the one source of every removal, so `issue_unblocked` has no `removed`.
    let document = event(
        "issue_unblocked",
        json!({"removed": "executor_failure", "resumed_at": "build"}),
    );
    assert_eq!(
        found(&errors(&contract("issue_unblocked"), &document)),
        [("/payload/removed".to_owned(), Reason::UnknownField)]
    );
}

// The results of the issue cycle (SPEC-0002 R92 to R97; #426, decided by the maintainer on
// 2026-12-21, Q56 to Q78): each form is accepted by the snapshot of its contract, by the
// interpreter and by the oracle, and reads back into its type giving the same JSON; each invalid
// form is refused, by the schema with the reason of the interpreter, or by the type with the
// reason of its rule.

/// A full step report: a declared item checked at once, one declared item left open, the three
/// marks in the order of their items, a ruling and a question of an agent.
fn step_report() -> Value {
    json!({
        "schema_version": 1,
        "context": HASH,
        "rulings": [{"decision": "Keep the cache.", "reason": "One reader.", "cost_if_wrong": "One migration."}],
        "declared": [
            {"phase": "exploration", "kind": "file", "path": "docs/en/notes/scope.md",
             "evidence": {"form": "head_sha", "head_sha": HEAD}},
            {"phase": "development", "kind": "test",
             "test": {"file": "crates/wayloop-core/tests/state_table.rs", "name": "ac126_declared_and_checked"},
             "covers": ["0002/R92/AC126"]}
        ],
        "marks": [
            {"item": "C4", "mark": "checked", "evidence": {"form": "red_commit", "red_commit": RED}},
            {"item": "C7", "mark": "refuted", "reason": "The test asserts the wrong code."},
            {"item": "C9", "mark": "confirmed"}
        ],
        "question": {"category": "decision", "text": "Which store?", "options": ["Memory, cheap.", "Disk, slow."],
                     "recommendation": "Memory, cheap.", "redo_turns": 4}
    })
}

/// The results of the executor steps, by contract, each with a valid document.
fn step_results() -> Vec<(Contract, Value)> {
    let mut counter_review = step_report();
    counter_review["objections"] = json!([
        {"text": "The cache is not bounded.", "ruling": {"decision": "Bound it at 64.", "reason": "Memory.", "cost_if_wrong": "A resize."}},
        {"text": "The key is not unique."}
    ]);
    vec![
        (REANALYSIS_RESULT, step_report()),
        (CHECKLIST_RESULT, step_report()),
        (BUILD_RESULT, step_report()),
        (REVIEW_RESULT, step_report()),
        (COUNTER_REVIEW_RESULT, counter_review),
        (VERIFY_RESULT, verification()),
    ]
}

/// A verification of the checks `clippy` and `unit`, a `file` item and a `test` item.
fn verification() -> Value {
    json!({
        "schema_version": 1,
        "head_sha": HEAD,
        "checks": [{"name": "clippy", "conclusion": "success"}, {"name": "unit", "conclusion": "success"}],
        "items": [
            {"item": "C5", "kind": "file", "present": true},
            {"item": "C6", "kind": "test", "red_commit_ancestor_of_head": true,
             "red_commit_ancestor_of_base": false, "at_red_commit": "failed", "at_head": "passed"}
        ]
    })
}

/// The reason of the refusal of `document` by the type of `contract`, which its schema accepts.
fn refused_by_type(contract: &Contract, document: &Value) -> Option<Reason> {
    assert_eq!(
        errors(contract, document),
        [],
        "{}: {document}",
        contract.name
    );
    let read = (contract.files[0].registered.reread)(document);
    assert!(read.is_err(), "{}: {document}", contract.name);
    refusal_reason(&read.unwrap_err().to_string())
}

/// A change of a case: its name, the pointer it changes, and the value written there, or
/// `None` to remove the member.
type Change = (&'static str, &'static str, Option<Value>);

/// `document` with `change` applied.
fn changed(document: &Value, (_, pointer, value): &Change) -> Value {
    let mut document = document.clone();
    let (parent, member) = pointer.rsplit_once('/').unwrap();
    let parent = document.pointer_mut(parent).unwrap();
    match (parent, value) {
        (Value::Array(items), Some(value)) => {
            items[member.parse::<usize>().unwrap()] = value.clone();
        }
        (Value::Object(members), Some(value)) => {
            members.insert(member.to_owned(), value.clone());
        }
        (Value::Object(members), None) => {
            members.remove(member);
        }
        (other, _) => panic!("{pointer} in {other}"),
    }
    document
}

/// Each change of `cases` applied to `document` gives the one schema error at its pointer with
/// its reason.
fn refused_by_schema(contract: &Contract, document: &Value, cases: &[(Change, &str, Reason)]) {
    for (change, pointer, reason) in cases {
        assert_eq!(
            found(&errors(contract, &changed(document, change))),
            [((*pointer).to_owned(), *reason)],
            "{}",
            change.0
        );
    }
}

/// Each change of `cases` applied to `document` is accepted by the schema and refused by the
/// type with its reason.
fn refused_by_rule(contract: &Contract, document: &Value, cases: &[(Change, Reason)]) {
    for (change, reason) in cases {
        assert_eq!(
            refused_by_type(contract, &changed(document, change)),
            Some(*reason),
            "{}",
            change.0
        );
    }
}

#[test]
fn the_result_of_each_executor_step_is_a_contract_of_the_area_results() {
    // Q73: one contract per step, named after it, distinct from the project result of P17.
    let folders: Vec<String> = step_results().iter().map(|(c, _)| c.folder()).collect();
    assert_eq!(
        folders,
        [
            "results/reanalysis",
            "results/checklist",
            "results/build",
            "results/review",
            "results/counter_review",
            "results/verify"
        ]
    );
    for (contract, _) in step_results() {
        assert!(CONTRACTS.iter().any(|c| c.folder() == contract.folder()));
        assert_eq!(contract.area, Area::Results);
    }
    assert!(!CONTRACTS.iter().any(|c| c.name == "counter_review_report"));
}

#[test]
fn every_form_of_a_result_is_accepted_and_reads_back_into_its_type() {
    for (contract, document) in step_results() {
        assert_eq!(errors(&contract, &document), [], "{}", contract.name);
        let read = contract.files[0].registered.reread;
        assert_eq!(read(&document).unwrap(), document, "{}", contract.name);
        // The one optional member of the root of a step result left out: no question. The
        // members left out of an objection and of a verification are read by the cases below.
        let mut minimal = document.clone();
        if let Some(members) = minimal.as_object_mut() {
            members.remove("question");
        }
        assert_eq!(read(&minimal).unwrap(), minimal, "{}", contract.name);
    }
    let mut failed = verification();
    failed["first_error"] = json!("error[E0308]: mismatched types");
    failed["items"][1]["at_red_commit"] = json!("not_found");
    assert_eq!(errors(&VERIFY_RESULT, &failed), []);
    assert_eq!(
        (VERIFY_RESULT.files[0].registered.reread)(&failed).unwrap(),
        failed
    );
}

#[test]
fn the_step_report_sits_at_the_root_within_four_levels_of_objects() {
    // ADR 0009 C4, Q73: root, entry, evidence or test, entry of citations.
    let mut report = step_report();
    report["marks"][0] = json!({"item": "C4", "mark": "checked", "evidence": {"form": "citations",
        "citations": [{"role": "code", "file": "src/lib.rs", "line": 1, "end_line": 2}]}});
    assert_eq!(errors(&BUILD_RESULT, &report), []);
    let schema = payload_schema_of(&BUILD_RESULT);
    for member in ["schema_version", "context", "rulings", "declared", "marks"] {
        assert!(
            schema["required"]
                .as_array()
                .unwrap()
                .contains(&json!(member)),
            "{member}"
        );
    }
    assert!(
        !schema["required"]
            .as_array()
            .unwrap()
            .contains(&json!("question"))
    );
    assert_eq!(schema["properties"]["rulings"]["maxItems"], 64);
    assert_eq!(schema["properties"]["declared"]["maxItems"], 1_024);
    assert_eq!(schema["properties"]["marks"]["maxItems"], 1_024);
}

/// The input schema of `contract`.
fn payload_schema_of(contract: &Contract) -> Value {
    let file = contract.files[0];
    contract_schema(file.registered, file.direction).unwrap()
}

#[test]
fn an_invalid_form_of_the_checklist_part_is_refused_by_its_schema() {
    // AC126 and AC129 at the level of the contract: the schema refuses with the reasons of the
    // interpreter.
    refused_by_schema(
        &BUILD_RESULT,
        &step_report(),
        &[
            (
                (
                    "refuted without reason",
                    "/marks/1",
                    Some(json!({"item": "C7", "mark": "refuted"})),
                ),
                "/marks/1/reason",
                Reason::Requires,
            ),
            (
                (
                    "checked without evidence",
                    "/marks/0",
                    Some(json!({"item": "C4", "mark": "checked"})),
                ),
                "/marks/0/evidence",
                Reason::Requires,
            ),
            (
                ("a test item without covers", "/declared/1/covers", None),
                "/declared/1/covers",
                Reason::Requires,
            ),
            (
                ("covers empty", "/declared/1/covers", Some(json!([]))),
                "/declared/1/covers",
                Reason::Length,
            ),
            (
                (
                    "not a coverage unit",
                    "/declared/1/covers",
                    Some(json!(["0002/R92"])),
                ),
                "/declared/1/covers/0",
                Reason::Syntax,
            ),
            (
                ("an unknown mark", "/marks/2/mark", Some(json!("dropped"))),
                "/marks/2/mark",
                Reason::Enum,
            ),
            (
                ("no context", "/context", None),
                "/context",
                Reason::Missing,
            ),
            (
                (
                    "a reason too long",
                    "/marks/1/reason",
                    Some(json!("x".repeat(2_001))),
                ),
                "/marks/1/reason",
                Reason::Length,
            ),
        ],
    );
}

#[test]
fn an_invalid_form_of_the_checklist_part_is_refused_by_its_type() {
    // AC126 and AC129 at the level of the contract: the type refuses with `syntax`, `duplicate`
    // and `conflict` (Q72).
    let confirmed = |item: &str| json!({"item": item, "mark": "confirmed"});
    refused_by_rule(
        &BUILD_RESULT,
        &step_report(),
        &[
            (
                (
                    "marks out of order",
                    "/marks",
                    Some(json!([confirmed("C9"), confirmed("C4")])),
                ),
                Reason::Syntax,
            ),
            (
                (
                    "a mark repeated",
                    "/marks",
                    Some(json!([confirmed("C4"), confirmed("C4")])),
                ),
                Reason::Duplicate,
            ),
            (
                (
                    "C10 before C9",
                    "/marks",
                    Some(json!([confirmed("C10"), confirmed("C9")])),
                ),
                Reason::Syntax,
            ),
            (
                (
                    "covers out of order",
                    "/declared/1/covers",
                    Some(json!(["0002/R92/AC2", "0002/R92/AC1"])),
                ),
                Reason::Syntax,
            ),
            (
                (
                    "a file item with covers",
                    "/declared/0/covers",
                    Some(json!(["0002/R92/AC1"])),
                ),
                Reason::Conflict,
            ),
            (
                (
                    "a confirmation with evidence",
                    "/marks/2/evidence",
                    Some(json!({"form": "head_sha", "head_sha": HEAD})),
                ),
                Reason::Conflict,
            ),
            (
                (
                    "a check with a reason",
                    "/marks/0/reason",
                    Some(json!("Why.")),
                ),
                Reason::Conflict,
            ),
            (
                (
                    "a refutation with evidence",
                    "/marks/1/evidence",
                    Some(json!({"form": "head_sha", "head_sha": HEAD})),
                ),
                Reason::Conflict,
            ),
            (
                (
                    "a declared item with two targets",
                    "/declared/0/check",
                    Some(json!("unit")),
                ),
                Reason::Conflict,
            ),
            (
                (
                    "evidence with a member of another form",
                    "/declared/0/evidence/red_commit",
                    Some(json!(RED)),
                ),
                Reason::Conflict,
            ),
            (
                (
                    "a recommendation outside the options",
                    "/question/recommendation",
                    Some(json!("Neither.")),
                ),
                Reason::Conflict,
            ),
        ],
    );
}

#[test]
fn the_pointers_of_an_error_of_a_rejected_result_are_bounded() {
    // SPEC-0003 Payloads: at most REJECTED_POINTERS_MAX pointers, the bound of the objections
    // whose pointers objection_unruled lists (RULINGS_MAX, SPEC-0002 R94); 64 accepted, 65
    // refused with `length` (#48, decided by the maintainer on 2026-12-22).
    let pointed = |n: usize| {
        let pointers: Vec<String> = (0..n).map(|i| format!("/objections/{i}")).collect();
        let error = json!({"code": "objection_unruled", "pointer": "/objections",
            "pointers": pointers, "reason": "missing"});
        event(
            "result_rejected",
            json!({"step": "counter_review", "errors": [error], "errors_omitted": 0,
                "output_withheld": "secret_found"}),
        )
    };
    assert_eq!(REJECTED_POINTERS_MAX, RULINGS_MAX);
    assert_eq!(
        errors(
            &contract("result_rejected"),
            &pointed(REJECTED_POINTERS_MAX)
        ),
        []
    );
    assert_eq!(
        found(&errors(
            &contract("result_rejected"),
            &pointed(REJECTED_POINTERS_MAX + 1)
        )),
        [("/payload/errors/0/pointers".to_owned(), Reason::Length)]
    );
}

#[test]
fn the_lists_of_a_result_are_bounded_by_one_constant_each() {
    // Q64 and Q71: RULINGS_MAX for every list of rulings and for the objections, ISSUE_ITEMS_MAX
    // for the declared items and the marks.
    let ruling = json!({"decision": "D.", "reason": "R.", "cost_if_wrong": "C."});
    let mut rulings = step_report();
    rulings["rulings"] = json!(vec![ruling.clone(); RULINGS_MAX + 1]);
    assert_eq!(
        found(&errors(&BUILD_RESULT, &rulings)),
        [("/rulings".to_owned(), Reason::Length)]
    );
    let mut objections = step_results().remove(4).1;
    objections["objections"] = json!(vec![json!({"text": "T."}); RULINGS_MAX + 1]);
    assert_eq!(
        found(&errors(&COUNTER_REVIEW_RESULT, &objections)),
        [("/objections".to_owned(), Reason::Length)]
    );
    let item = json!({"phase": "development", "kind": "file", "path": "a.rs"});
    let mut declared = step_report();
    declared["declared"] = json!(vec![item; ISSUE_ITEMS_MAX + 1]);
    assert_eq!(
        found(&errors(&BUILD_RESULT, &declared)),
        [("/declared".to_owned(), Reason::Length)]
    );
    // The marks of a result and the entries of a verification: at the bound accepted, one
    // beyond refused with `length`. Identifiers from C1, so that each list is sorted.
    let marks = |n: usize| -> Value {
        (1..=n)
            .map(|k| json!({"item": format!("C{k}"), "mark": "confirmed"}))
            .collect()
    };
    let mut at_bound = step_report();
    at_bound["marks"] = marks(ISSUE_ITEMS_MAX);
    assert_eq!(errors(&BUILD_RESULT, &at_bound), []);
    let mut beyond = step_report();
    beyond["marks"] = marks(ISSUE_ITEMS_MAX + 1);
    assert_eq!(
        found(&errors(&BUILD_RESULT, &beyond)),
        [("/marks".to_owned(), Reason::Length)]
    );
    let entries = |n: usize| -> Value {
        (1..=n)
            .map(|k| json!({"item": format!("C{k}"), "kind": "file", "present": true}))
            .collect()
    };
    let mut at_bound = verification();
    at_bound["items"] = entries(ISSUE_ITEMS_MAX);
    assert_eq!(errors(&VERIFY_RESULT, &at_bound), []);
    let mut beyond = verification();
    beyond["items"] = entries(ISSUE_ITEMS_MAX + 1);
    assert_eq!(
        found(&errors(&VERIFY_RESULT, &beyond)),
        [("/items".to_owned(), Reason::Length)]
    );
    let handover = json!({
        "schema_version": 1, "step": "build", "files_touched": [], "not_done": [],
        "open_questions": [], "rulings": vec![ruling; RULINGS_MAX + 1], "next_step": "Go on."
    });
    let schema =
        contract_schema(HANDOVER.files[1].registered, HANDOVER.files[1].direction).unwrap();
    let errors = Schema::load(&schema)
        .unwrap()
        .validate(&handover, EVENT_SCHEMA)
        .kept()
        .to_vec();
    assert_eq!(found(&errors), [("/rulings".to_owned(), Reason::Length)]);
}

#[test]
fn a_result_raises_only_a_question_of_an_agent() {
    // R95, Q65: the categories of the engine are refused by the schema with `enum` and the
    // categories of the agents in `expected`; the members of the engine, `lane` and `paths`, are
    // unknown to a result.
    let expected: Vec<&str> = QuestionCategory::ALL
        .into_iter()
        .filter(|c| c.raised_by_agent())
        .map(QuestionCategory::id)
        .collect();
    assert_eq!(
        expected,
        [
            "decision",
            "irreversible_action",
            "security_sensitive_action",
            "outside_worktree",
            "broken_plan",
            "methodology_choice"
        ]
    );
    for category in QuestionCategory::ALL
        .into_iter()
        .filter(|c| !c.raised_by_agent())
    {
        let mut document = step_report();
        document["question"] = json!({"category": category.id(), "text": "Q?", "options": []});
        let errors = errors(&BUILD_RESULT, &document);
        let [error] = errors.as_slice() else {
            panic!("{category:?}: {errors:?}");
        };
        assert_eq!(
            (error.pointer().as_str(), error.reason()),
            ("/question/category", Reason::Enum)
        );
        let accepted: Vec<Value> = expected.iter().map(|c| json!(c)).collect();
        assert_eq!(error.expected(), Some(accepted.as_slice()), "{category:?}");
    }
    let mut lane = step_report();
    lane["question"]["lane"] = json!("core");
    assert_eq!(
        found(&errors(&BUILD_RESULT, &lane)),
        [("/question/lane".to_owned(), Reason::UnknownField)]
    );
    let mut without = step_report();
    without["question"]
        .as_object_mut()
        .unwrap()
        .remove("redo_turns");
    assert_eq!(
        found(&errors(&BUILD_RESULT, &without)),
        [("/question/redo_turns".to_owned(), Reason::Requires)]
    );
    let mut redo = step_report();
    redo["question"] =
        json!({"category": "broken_plan", "text": "Q?", "options": [], "redo_turns": 2});
    assert_eq!(
        refused_by_type(&BUILD_RESULT, &redo),
        Some(Reason::Conflict)
    );
}

#[test]
fn an_objection_holds_its_ruling() {
    // R24 as amended, Q63: the ruling sits inside its objection; one without a ruling is a
    // form the contract accepts, which the engine judges with the outcome of the result.
    let (contract, document) = step_results().remove(4);
    let schema = payload_schema_of(&contract);
    assert_eq!(schema["properties"]["objections"]["maxItems"], 64);
    let mut extra = document.clone();
    extra["objections"][0]["rulings"] = json!([]);
    assert_eq!(
        found(&errors(&contract, &extra)),
        [("/objections/0/rulings".to_owned(), Reason::UnknownField)]
    );
    let mut untexted = document;
    untexted["objections"][1] =
        json!({"ruling": {"decision": "D.", "reason": "R.", "cost_if_wrong": "C."}});
    assert_eq!(
        found(&errors(&contract, &untexted)),
        [("/objections/1/text".to_owned(), Reason::Missing)]
    );
}

#[test]
fn a_verification_reports_facts_of_the_items_of_its_dispatch() {
    // R96, Q66 to Q70: facts only, of the kinds `file` and `test`, the members of each kind
    // required by the schema.
    let document = verification();
    refused_by_schema(
        &VERIFY_RESULT,
        &document,
        &[
            (
                (
                    "a command item",
                    "/items/0",
                    Some(json!({"item": "C5", "kind": "command"})),
                ),
                "/items/0/kind",
                Reason::Enum,
            ),
            (
                (
                    "a requirement item",
                    "/items/0",
                    Some(json!({"item": "C5", "kind": "requirement"})),
                ),
                "/items/0/kind",
                Reason::Enum,
            ),
            (
                ("a file without present", "/items/0/present", None),
                "/items/0/present",
                Reason::Requires,
            ),
            (
                (
                    "a test without its outcome at the head",
                    "/items/1/at_head",
                    None,
                ),
                "/items/1/at_head",
                Reason::Requires,
            ),
            (
                (
                    "an unknown outcome",
                    "/items/1/at_head",
                    Some(json!("skipped")),
                ),
                "/items/1/at_head",
                Reason::Enum,
            ),
            (
                (
                    "an outcome decided by the runtime",
                    "/items/0/outcome",
                    Some(json!("confirmed")),
                ),
                "/items/0/outcome",
                Reason::UnknownField,
            ),
            (("no head", "/head_sha", None), "/head_sha", Reason::Missing),
        ],
    );
}

#[test]
fn a_verification_gives_the_members_of_its_kind_and_sorted_lists() {
    // R96: the members of the other kind refused by the type, the lists sorted, each once.
    let document = verification();
    let check = |name: &str, conclusion: &str| json!({"name": name, "conclusion": conclusion});
    refused_by_rule(
        &VERIFY_RESULT,
        &document,
        &[
            (
                (
                    "a file with a fact of a test",
                    "/items/0/at_head",
                    Some(json!("passed")),
                ),
                Reason::Conflict,
            ),
            (
                ("a test with present", "/items/1/present", Some(json!(true))),
                Reason::Conflict,
            ),
            (
                (
                    "checks repeated",
                    "/checks",
                    Some(json!([check("unit", "success"), check("unit", "failure")])),
                ),
                Reason::Duplicate,
            ),
            (
                (
                    "checks out of order",
                    "/checks",
                    Some(json!([
                        check("unit", "success"),
                        check("clippy", "success")
                    ])),
                ),
                Reason::Syntax,
            ),
            (
                (
                    "items out of order",
                    "/items",
                    Some(json!([document["items"][1], document["items"][0]])),
                ),
                Reason::Syntax,
            ),
        ],
    );
}

#[test]
fn the_dispatch_of_verify_lists_its_checks_and_its_items_due() {
    // R96, Q67 and Q68: `checks` and `items_due` required for `verify`; `checks` at least one,
    // sorted, each once, and refused for every other step.
    let contract = contract("step_started");
    let verify = json!({"step": "verify", "turn": true, "attempt": 1, "items_due": ["C5", "C6"], "checks": ["clippy", "unit"]});
    let document = event("step_started", verify.clone());
    assert_eq!(errors(&contract, &document), []);
    assert_eq!(
        (contract.files[0].registered.reread)(&document).unwrap(),
        document
    );
    for (member, reason) in [
        ("checks", Reason::Requires),
        ("items_due", Reason::Requires),
    ] {
        let mut without = verify.clone();
        without.as_object_mut().unwrap().remove(member);
        assert_eq!(
            found(&errors(&contract, &event("step_started", without))),
            [(format!("/payload/{member}"), reason)],
            "{member}"
        );
    }
    let mut empty = verify.clone();
    empty["checks"] = json!([]);
    assert_eq!(
        found(&errors(&contract, &event("step_started", empty))),
        [("/payload/checks".to_owned(), Reason::Length)]
    );
    for (step, extra) in [
        ("build", json!({"checks": ["unit"]})),
        ("build", json!({"items_due": []})),
    ] {
        let mut payload = json!({"step": step, "turn": true, "attempt": 1});
        payload
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let document = event("step_started", payload);
        assert_eq!(errors(&contract, &document), [], "{document}");
        let refused = (contract.files[0].registered.reread)(&document).unwrap_err();
        assert_eq!(refusal_reason(&refused.to_string()), Some(Reason::Conflict));
    }
}

#[test]
fn a_ruling_recorded_names_no_question() {
    // Q62: no input that carries a ruling names a question.
    let document = event(
        "ruling_recorded",
        json!({"decision": "D.", "reason": "R.", "cost_if_wrong": "C.", "question": GATE}),
    );
    assert_eq!(
        found(&errors(&contract("ruling_recorded"), &document)),
        [("/payload/question".to_owned(), Reason::UnknownField)]
    );
}

#[test]
fn every_first_error_is_bounded_by_one_constant() {
    // #426, decided by the maintainer on 2026-12-21: the `first_error` of a verification and of
    // the note of `attempt_failed`, at most FIRST_ERROR_MAX_CHARS characters.
    let at_bound = "e".repeat(FIRST_ERROR_MAX_CHARS);
    let beyond = "e".repeat(FIRST_ERROR_MAX_CHARS + 1);
    let mut verification = verification();
    verification["first_error"] = json!(at_bound);
    assert_eq!(errors(&VERIFY_RESULT, &verification), []);
    verification["first_error"] = json!(beyond);
    assert_eq!(
        found(&errors(&VERIFY_RESULT, &verification)),
        [("/first_error".to_owned(), Reason::Length)]
    );
    let failed = |first_error: &str| {
        event(
            "attempt_failed",
            json!({"attempt": 1, "source": "verification", "failing_checks": ["unit"],
                "passing_checks": [], "failing_items": [], "note": {"tried": "T.", "failed": "F.",
                "first_error": first_error, "next": "N."}}),
        )
    };
    let contract = contract("attempt_failed");
    assert_eq!(errors(&contract, &failed(&at_bound)), []);
    assert_eq!(
        found(&errors(&contract, &failed(&beyond))),
        [("/payload/note/first_error".to_owned(), Reason::Length)]
    );
}

#[test]
fn the_four_results_of_one_type_share_one_version() {
    // Q73: `reanalysis`, `checklist`, `build` and `review` hold the step report only, one type
    // registered under four contracts, whose version the type writes once.
    let shared = [
        REANALYSIS_RESULT,
        CHECKLIST_RESULT,
        BUILD_RESULT,
        REVIEW_RESULT,
    ];
    for contract in shared {
        assert_eq!(contract.version, BUILD_RESULT.version, "{}", contract.name);
        assert_eq!(
            contract.files[0].registered.name, "StepResult",
            "{}",
            contract.name
        );
        assert_eq!(
            payload_schema_of(&contract)["properties"]["schema_version"]["const"],
            json!(contract.version.get()),
            "{}",
            contract.name
        );
    }
}
