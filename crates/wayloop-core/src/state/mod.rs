//! The state machine of SPEC-0002 as data: the transition table of the slice and what its rows
//! name (task T14, plan rules 1, 2, 4 and 10, Table).
//!
//! - [`transitions`]: the one constant table [`transitions::TRANSITIONS`], one row per
//!   transition of the tables Issue transitions, Session transitions and Gate transitions, with
//!   its identifier, source states, input, selectors, guards, target with its effects, and the
//!   events it records with its chained rows (R54). The project transitions P1 to P17 are
//!   outside the slice until R45 to R48 are built ([`transitions::LAST_PROJECT_ROW`]), and the
//!   retired row I40 is absent ([`transitions::RETIRED`]).
//! - [`guards`]: every guard of a row, each with exactly one code of the table Errors, and the
//!   named rules that produce the other codes of that table (R55).
//! - [`selectors`]: the conditions that choose between rows of one source state and input,
//!   without a code (R55).
//! - [`conditions`]: the named conditions of section Named conditions, each defined once, with
//!   the places that cite it outside the rows.
//! - [`codes`]: the codes of the guards and rules that no other module of the contracts
//!   declares, as constants of [`Code`](crate::Code).
//! - [`checklist`]: the map of the cycle phases and the table Evidence kinds of section
//!   Checklists, and the predicates of R68 to R72 and R87.
//! - [`holds`]: the table Holds, with the effects and the target of each removal and of each
//!   answer, and the holds a person may remove.
//! - [`rules`]: the rules of the state of one issue that several rows apply (the move into a
//!   state, the field `seen_checks`, R71, the later passes, the checklist part, R49).
//! - [`profiles`]: the table Profiles of section Autonomy profiles, from which the effective set
//!   of person gates of R60 is read.
//! - [`view`]: the views of an issue and of an input, on which every guard, selector and named
//!   condition is one predicate (task T15, plan rule 4); the projection of the state onto them
//!   comes with T5, that of an input with T6a.
//!
//! - [`decide`]: the decision of an input on the state, reading the table through the
//!   projection (task T6a: rows I0 to I4); [`pull_request`]: the observations of a pull request
//!   as `decide` reads them (task T7a); [`config`]: the configuration of `wayloop init` and
//!   `genesis`; [`revision`]: the subjects of commands and the staleness of their revisions.
//!
//! - [`selection`]: the selection of the row of an input and the evaluation of its guards in the
//!   two levels of R6, which `decide` and the explorer call.
//!
//! The module `explore`, compiled for tests only, holds the model of one issue on which the
//! explorer evaluates the table (plan rule 10, Model). `decide` reads the table and
//! never encodes a transition in a match of its own (plan rule 1). The test
//! `tests/state_table.rs` keeps the table equal to the copy
//! of the specification in `tests/state_table.txt`, and `tests/process/test_state_table.py`
//! keeps that copy equal to `spec.md` (AC54, AC55): a test of the core reads no file outside its
//! crate.

// Plan rule 2: a new state, input or event kind fails to compile until every match names it.
#![deny(clippy::wildcard_enum_match_arm)]

pub mod apply;
pub mod checklist;
pub mod codes;
pub mod conditions;
pub mod config;
pub mod conflicts;
pub mod decide;
pub mod document;
#[cfg(test)]
mod explore;
pub mod failure;
pub mod fold;
pub mod guards;
pub mod holds;
pub mod invariants;
pub mod model;
pub mod profiles;
pub mod pull_request;
pub mod report;
pub mod results;
pub mod revision;
pub mod rules;
pub mod selection;
pub mod selectors;
pub mod transitions;
pub mod verification;
pub mod view;
