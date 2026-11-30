//! The folds of the ledger that compare an event with the events before it (SPEC-0003, Contracts
//! of the ledger): the rules a contract type cannot keep, since a type reads one event. The
//! loader of the ledger applies the events in order and reports a refusal with the code
//! `event_schema` and the reason `conflict`, as it reports a refusal of `Rules` of
//! `wayloop-schemas`.

pub mod checklist;
