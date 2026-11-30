//! The contracts of the kinds of event that this version registers (SPEC-0003, Contracts of the
//! ledger; plan of SPEC-0002, Event kinds registered by 0.1.0): one contract `events/<kind>` per
//! kind, whose schema is the header [`Event`] with the payload of the kind, read back by the
//! engine, so an input. Each kind is written once, here, with its payload type; the name of the
//! contract is the kind, and the [`Payload`] of the type gives it to the header. A kind of the
//! catalogue that is not listed is not registered, and the loader stops on it (SPEC-0003 R22).

use core::num::NonZeroU32;

use super::{Area, Contract, ContractFile, Direction, Part, Registered, reread, schema_for};
use crate::event::checklist::{
    ChecklistItemChecked, ChecklistItemConfirmed, ChecklistItemRefuted, ChecklistItemsDefined,
};
use crate::event::kinds::{
    CheckoutAcquired, CheckoutReleased, CoveragePlanned, CoverageVerdict, ExecutorCallRecorded,
    HandoverRecorded, LeaseRenewed, LedgerCreated, MinEngineVersionRaised,
    PullRequestChecksCompleted, PullRequestClosed, PullRequestMerged, PullRequestOpened,
    PullRequestReopened, PullRequestReviewSubmitted, PullRequestSynchronized, ResultRejected,
    RulingRecorded, SessionEnded, SessionStarted, TornTailDiscarded,
};
use crate::event::machine::{
    ApprovalRecorded, ArtifactStatusChanged, AttemptFailed, BranchChangesObserved, BudgetExhausted,
    BudgetRestored, GateBypassed, GateOpened, GateResolved, GateWaived, GateWithdrawn,
    InputIgnored, IssueBlocked, IssueDone, IssueUnblocked, LimitsSet, PlanObserved, PolicySet,
    QuestionAnswered, ReconciliationRequired, StepCompleted, StepFailed, StepRetried, StepStarted,
};
use crate::event::{Event, Payload, Rules};

/// The registration of the header with the payload `$payload`, named `Event_<Payload>`.
macro_rules! event_registered {
    ($payload:ident) => {
        registered!(Event<$payload> as concat!("Event_", stringify!($payload)))
    };
}

/// The contracts of the kinds, each from its kind and its payload type, in the byte order of
/// the kinds: the contract `events/<kind>` at version 1, whose one file is the schema of the
/// header with that payload, named `Event_<Payload>`, and the [`Payload`] of the type. A payload
/// marked `checked` implements [`Rules`] in its module; every other payload has no rule that
/// its schema cannot state, and gets the default.
macro_rules! event_contracts {
    (@rules $payload:ident) => {
        impl Rules for $payload {}
    };
    (@rules $payload:ident checked) => {};
    ($($kind:literal => $payload:ident $($checked:ident)?,)*) => {
        $(
            impl Payload for $payload {
                const CONTRACT: Contract = Contract {
                    area: Area::Events,
                    name: $kind,
                    version: NonZeroU32::MIN,
                    files: &[ContractFile {
                        part: Part::Schema,
                        direction: Direction::Input,
                        registered: event_registered!($payload),
                    }],
                };
            }

            event_contracts!(@rules $payload $($checked)?);
        )*

        /// The number of kinds this version registers.
        pub const EVENT_COUNT: usize = [$($kind),*].len();

        /// The contract of every kind this version registers, in the byte order of the kinds,
        /// which is the order of their folders.
        pub const EVENTS: [Contract; EVENT_COUNT] = [$(<$payload as Payload>::CONTRACT),*];

        /// The registration of the header of every kind, in the order of [`EVENTS`]; the
        /// names, `Event_<Payload>`, are then in byte order too.
        pub(super) const EVENT_TYPES: [Registered; EVENT_COUNT] =
            [$(event_registered!($payload)),*];
    };
}

event_contracts! {
    "approval_recorded" => ApprovalRecorded checked,
    "artifact_status_changed" => ArtifactStatusChanged checked,
    "attempt_failed" => AttemptFailed checked,
    "branch_changes_observed" => BranchChangesObserved checked,
    "budget_exhausted" => BudgetExhausted checked,
    "budget_restored" => BudgetRestored checked,
    "checklist_item_checked" => ChecklistItemChecked checked,
    "checklist_item_confirmed" => ChecklistItemConfirmed checked,
    "checklist_item_refuted" => ChecklistItemRefuted checked,
    "checklist_items_defined" => ChecklistItemsDefined checked,
    "checkout_acquired" => CheckoutAcquired,
    "checkout_released" => CheckoutReleased checked,
    "coverage_planned" => CoveragePlanned,
    "coverage_verdict" => CoverageVerdict checked,
    "executor_call_recorded" => ExecutorCallRecorded checked,
    "gate_bypassed" => GateBypassed,
    "gate_opened" => GateOpened checked,
    "gate_resolved" => GateResolved,
    "gate_waived" => GateWaived checked,
    "gate_withdrawn" => GateWithdrawn,
    "handover_recorded" => HandoverRecorded,
    "input_ignored" => InputIgnored,
    "issue_blocked" => IssueBlocked checked,
    "issue_done" => IssueDone,
    "issue_unblocked" => IssueUnblocked,
    "lease_renewed" => LeaseRenewed,
    "ledger_created" => LedgerCreated,
    "limits_set" => LimitsSet,
    "min_engine_version_raised" => MinEngineVersionRaised,
    "plan_observed" => PlanObserved checked,
    "policy_set" => PolicySet checked,
    "pull_request_checks_completed" => PullRequestChecksCompleted,
    "pull_request_closed" => PullRequestClosed,
    "pull_request_merged" => PullRequestMerged,
    "pull_request_opened" => PullRequestOpened,
    "pull_request_reopened" => PullRequestReopened,
    "pull_request_review_submitted" => PullRequestReviewSubmitted,
    "pull_request_synchronized" => PullRequestSynchronized checked,
    "question_answered" => QuestionAnswered,
    "reconciliation_required" => ReconciliationRequired checked,
    "result_rejected" => ResultRejected checked,
    "ruling_recorded" => RulingRecorded checked,
    "session_ended" => SessionEnded checked,
    "session_started" => SessionStarted,
    "step_completed" => StepCompleted checked,
    "step_failed" => StepFailed,
    "step_retried" => StepRetried,
    "step_started" => StepStarted checked,
    "torn_tail_discarded" => TornTailDiscarded,
}
