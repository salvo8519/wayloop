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
    BudgetRestored, GateBypassed, GateOpened, GateResolved, GateWaived, GateWithdrawn, HoldRemoved,
    InputIgnored, IssueBlocked, IssueDone, IssueUnblocked, LimitsSet, PlanObserved, PolicySet,
    QuestionAnswered, ReconciliationRequired, StepCompleted, StepFailed, StepRetried, StepStarted,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::event::{Event, EventKind, Payload, Rules};

/// The member of the header of an event that names its kind.
const KIND: &str = "kind";

/// Why an event is not read into [`EventPayload`]: its header names no kind that this version
/// registers.
const UNREGISTERED: &str = "the kind of the event is not registered by this version";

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

        /// The payload of an event of any kind this version registers, one variant per kind,
        /// named after its payload type: a closed enum, so that every match on it names each
        /// kind and a new kind fails to compile until every match handles it (SPEC-0002 plan
        /// rule 2; #48, decided by the maintainer on 2026-12-19). It writes as the payload of
        /// its kind, so the JSON of an event is the same whether it is held with its payload
        /// type or with this enum; it is read with [`EventPayload::read`], which takes the kind
        /// from the header.
        #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
        #[serde(untagged)]
        #[expect(
            clippy::large_enum_variant,
            reason = "an event is read and applied one at a time, never held in bulk by variant"
        )]
        pub enum EventPayload {
            $(
                #[doc = concat!("`", $kind, "`.")]
                $payload($payload),
            )*
        }

        impl EventPayload {
            /// The kind of every variant, in the order of [`EVENTS`].
            pub const KINDS: [EventKind; EVENT_COUNT] = [$(<$payload as Payload>::KIND),*];

            /// The kind of the payload.
            #[must_use]
            pub const fn kind(&self) -> EventKind {
                match self {
                    $(Self::$payload(_) => <$payload as Payload>::KIND,)*
                }
            }

            /// Reads `event`, an event of the ledger, into the payload of the kind its header
            /// names, with the rules of that payload (the reading of [`Event`]).
            ///
            /// # Errors
            ///
            /// The error of reading the event into the type of its kind, or an error that
            /// names a kind this version does not register.
            pub fn read(event: &Value) -> Result<Event<Self>, serde_json::Error> {
                let kind = event.get(KIND).and_then(Value::as_str);
                match kind {
                    $(
                        Some($kind) => Event::<$payload>::deserialize(event)
                            .map(|event| event.with_payload(Self::$payload)),
                    )*
                    Some(_) | None => Err(serde::de::Error::custom(UNREGISTERED)),
                }
            }
        }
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
    "hold_removed" => HoldRemoved checked,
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
