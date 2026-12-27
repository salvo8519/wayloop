//! The codes of the guards and rules of the state machine (SPEC-0002, Errors) that no other
//! module declares, as constants of [`Code`] (ADR 0030 G1: no code is spelt anywhere else).
//!
//! A code that a contract of `wayloop-schemas` already declares (`result_head_mismatch`,
//! `head_unchanged`, the codes of the checklists and of the questions, #376) and a code of
//! SPEC-0001 declared with the artifact model (`handover_input`, `transition_refused`) are
//! imported where they are used, never declared twice. The codes that SPEC-0002 lists as
//! defined by SPEC-0003 (`checkout_held`, `checkout_not_held`, `handover_budget`,
//! `verdict_commit_stale`, `verdict_tree_dirty`) have no other declaration yet and are declared
//! here, with their meaning in SPEC-0003. A new meaning gets a new code; codes are never renamed
//! or reused (ADR 0009 C8). A code whose row in the table Errors gives a shape of `found` is a
//! [`FoundCode`] of that shape.

use wayloop_schemas::hash::DispatchRef;
use wayloop_schemas::tokens::SizeTokens;
use wayloop_schemas::value::{ActorId, IssueNumber};
use wayloop_schemas::{CheckoutHolder, FoundCode};

use crate::Code;

/// An input without the field its class requires, or with a field of another class (R4).
pub const INPUT_CLASS: Code = Code::new("input_class");
/// A configuration that leaves no approver (R45, R53).
pub const APPROVERS_EMPTY: Code = Code::new("approvers_empty");
/// A list of approvers that holds one handle twice (R44, R53).
pub const APPROVER_DUPLICATE: Code = Code::new("approver_duplicate");
/// A limit below its minimum (R53); `found` is the value given, an integer.
pub const LIMIT_RANGE: FoundCode<i64> = FoundCode::new("limit_range");
/// An input whose pair of source state and input kind the table does not hold, or a claim of
/// an issue in a terminal state (R18, R19).
pub const TRANSITION_NOT_ALLOWED: Code = Code::new("transition_not_allowed");
/// A command for a step other than the current state of the issue (R18, R6).
pub const STEP_MISMATCH: Code = Code::new("step_mismatch");
/// A result of a kind or an outcome that the step of its dispatch does not accept (R18, R23),
/// recorded by `result_rejected`.
pub const RESULT_KIND_MISMATCH: Code = Code::new("result_kind_mismatch");
/// A result that does not validate against the schema of its step (R23), recorded by
/// `result_rejected` with the reasons of the schema interpreter.
pub const RESULT_SCHEMA: Code = Code::new("result_schema");
/// A claim in a session that is not open (I1, I2).
pub const SESSION_NOT_OPEN: Code = Code::new("session_not_open");
/// A dispatch requested while one is open (I3, P3); `found` is the open dispatch.
pub const DISPATCH_OPEN: FoundCode<DispatchRef> = FoundCode::new("dispatch_open");
/// A project step that no rule applies to its subject (P3).
pub const PROJECT_STEP_NOT_APPLICABLE: Code = Code::new("project_step_not_applicable");
/// A reconciliation that belongs to no milestone while no sprint is active (P12).
pub const NO_ACTIVE_SPRINT: Code = Code::new("no_active_sprint");
/// The task of the issue is not `approved` or `implementing` (R19): readiness.
pub const TASK_NOT_APPROVED: Code = Code::new("task_not_approved");
/// The epic or the milestone of the task is not `approved` or `implementing` (R19): readiness.
pub const PLAN_NOT_APPROVED: Code = Code::new("plan_not_approved");
/// A cited specification is not `approved`, `implementing` or `done` (R19): readiness.
pub const SPECIFICATION_NOT_APPROVED: Code = Code::new("specification_not_approved");
/// A task of `depends_on` is not `done` (R19): readiness.
pub const DEPENDENCY_NOT_DONE: Code = Code::new("dependency_not_done");
/// The issue holds a hold (R19, I3): readiness, and the refusal of a dispatch.
pub const ISSUE_ON_HOLD: Code = Code::new("issue_on_hold");
/// Another issue occupies the lane of the issue, or its awaited lane (R19); `found` is that
/// issue.
pub const LANE_BUSY: FoundCode<IssueNumber> = FoundCode::new("lane_busy");
/// The issue is checked out by a session (R19), as SPEC-0003 R10 defines it: readiness.
/// `found` is the holder and the end of its lease.
pub const CHECKOUT_HELD: FoundCode<CheckoutHolder> = FoundCode::new("checkout_held");
/// The issue is in no lane, or its area is not an area of the recorded policy (R19, R73).
pub const NOT_IN_LANE: Code = Code::new("not_in_lane");
/// The issue waits for a person or the tracker, not for an agent (R19): readiness.
pub const AWAITING_EXTERNAL: Code = Code::new("awaiting_external");
/// Two areas of a policy have overlapping paths (R19).
pub const AREA_PATHS_OVERLAP: Code = Code::new("area_paths_overlap");
/// A budget scope of the issue is exhausted (R19, R29, I3, P3).
pub const BUDGET_EXHAUSTED: Code = Code::new("budget_exhausted");
/// A result of a dispatch that is not the open dispatch of its issue (R21).
pub const DISPATCH_STALE: Code = Code::new("dispatch_stale");
/// The sender does not hold the checkout or the session it acts on, as SPEC-0003 R48 defines it
/// (I3, S2 to S5).
/// `found` is the holder of the checkout of the issue or of the session named, absent when the
/// issue has no checkout.
pub const CHECKOUT_NOT_HELD: FoundCode<ActorId> = FoundCode::new("checkout_not_held");
/// A hand-over beyond its budget of size tokens, as SPEC-0003 R12 defines it (S2, S5).
/// `found` is the measured size in size tokens.
pub const HANDOVER_BUDGET: FoundCode<SizeTokens> = FoundCode::new("handover_budget");
/// The agent named to check work is an agent that did that work (I3, R49, R81, P3).
pub const VERIFIER_NOT_INDEPENDENT: Code = Code::new("verifier_not_independent");
/// A lens other than the one R49 requires next (I3).
pub const LENS_NOT_EXPECTED: Code = Code::new("lens_not_expected");
/// A dispatch of `review` before the changed paths at `verified_head` are recorded (I3).
pub const HEAD_NOT_OBSERVED: Code = Code::new("head_not_observed");
/// The result of `claim` names a branch or a worktree other than those of the checkout (I5,
/// R20), recorded by `result_rejected`.
pub const CHECKOUT_MISMATCH: Code = Code::new("checkout_mismatch");
/// A list of the policy that holds one entry twice, two entries of one key (R52; #537, decided
/// by the maintainer on 2026-12-27; the code proposed by the orchestrator on 2026-12-27).
pub const POLICY_ENTRY_DUPLICATE: Code = Code::new("policy_entry_duplicate");
/// An override that gives a member its kind does not take: `tiers` for a kind other than
/// `merge`, `categories` for a kind other than `question` (R52; #545, decided by the maintainer
/// on 2026-12-27).
pub const POLICY_OVERRIDE_MEMBER_UNEXPECTED: Code = Code::new("policy_override_member_unexpected");
/// A policy that skips a step other than `counter_review` (R52).
pub const POLICY_SKIP_NOT_ALLOWED: Code = Code::new("policy_skip_not_allowed");
/// A policy whose `types` hold no type (R52, R53; #529, decided by the maintainer on
/// 2026-12-26): a refusal with the reason `missing`, as `verify_checks_empty`.
pub const POLICY_TYPES_EMPTY: Code = Code::new("policy_types_empty");
/// A policy with a profile or a waiver that the constant of R65 does not enable (R52, R65).
pub const POLICY_WAIVER_NOT_ALLOWED: Code = Code::new("policy_waiver_not_allowed");
/// A policy that removes a protection of the floor (R52, R61).
pub const POLICY_FLOOR_NOT_WAIVABLE: Code = Code::new("policy_floor_not_waivable");
/// A policy whose lists `waived_gates` and `kept_gates` name one gate class (R52).
pub const POLICY_OVERRIDE_CONFLICT: Code = Code::new("policy_override_conflict");
/// A policy that keeps the merge of a tier while it waives the merge of a higher tier (R52).
pub const POLICY_MERGE_GATES_UNORDERED: Code = Code::new("policy_merge_gates_unordered");
/// A configuration without a budget it requires (R53).
pub const BUDGET_MISSING: Code = Code::new("budget_missing");
/// A project name that is absent or not a slug (R53, section Names of a checkout).
pub const PROJECT_NAME_INVALID: Code = Code::new("project_name_invalid");
/// An approval, an answer or a request of an actor who is not a recorded approver (R14, G6),
/// recorded by `input_ignored`.
pub const ACTOR_NOT_AUTHORISED: Code = Code::new("actor_not_authorised");
/// The approval of a council report gate with a question not answered (R15).
pub const QUESTION_UNANSWERED: Code = Code::new("question_unanswered");
/// The approval of a merge gate while `required_checks_green` does not hold (R15).
pub const CHECKS_NOT_GREEN: Code = Code::new("checks_not_green");
/// The approval of a roadmap change that no longer applies to the current plan (R15, P12).
pub const PLAN_CHANGED: Code = Code::new("plan_changed");
/// A subject that is not valid at its approval or its return (R15, P1, P4, P6).
pub const SUBJECT_INVALID: Code = Code::new("subject_invalid");
/// The approval of a configuration gate whose proposal no longer differs from the recorded
/// configuration (R15).
pub const CONFIGURATION_UNCHANGED: Code = Code::new("configuration_unchanged");
/// The content an approval carries does not match the proposal of its gate (P7).
pub const PROPOSAL_HASH_MISMATCH: Code = Code::new("proposal_hash_mismatch");
/// A result that does not list every requirement the task cites (R24, I8).
pub const CHECKLIST_INCOMPLETE: Code = Code::new("checklist_incomplete");
/// A result of `counter_review` with an objection without a ruling (R24, I7).
pub const OBJECTION_UNRULED: Code = Code::new("objection_unruled");
/// A result of a lens without one vote per coverage unit (R24, I13).
pub const VOTE_MISSING: Code = Code::new("vote_missing");
/// A question without its context, its options with their cost or its recommendation (I27).
pub const QUESTION_INVALID: Code = Code::new("question_invalid");
/// A verdict produced on a commit other than the head it must judge, as SPEC-0003 R17 defines
/// it (I13).
pub const VERDICT_COMMIT_STALE: Code = Code::new("verdict_commit_stale");
/// A verdict produced on a working tree with changes not committed, as SPEC-0003 R17 defines it
/// (I13).
pub const VERDICT_TREE_DIRTY: Code = Code::new("verdict_tree_dirty");
/// An answer that is not one of the options of its question (G4).
pub const OPTION_UNKNOWN: Code = Code::new("option_unknown");
/// A check run or a review at a head for which `stale_head` holds (R37, I23), recorded by
/// `input_ignored`.
pub const HEAD_STALE: Code = Code::new("head_stale");
/// An observation that changes nothing (section Input classes, I45, P14 to P16), recorded by
/// `input_ignored`.
pub const NO_EFFECT: Code = Code::new("no_effect");
/// A command whose `expected_revision` is not the current revision (R41).
pub const REVISION_STALE: Code = Code::new("revision_stale");
