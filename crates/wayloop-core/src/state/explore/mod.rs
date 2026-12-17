//! The test oracle of the transition table (SPEC-0002 plan rule 10; tasks T15 and T16),
//! compiled for tests only: it decides nothing at run time.
//!
//! - [`model`]: the facts of the model of one issue and the enumeration of its states;
//! - [`step`]: the model step, which selects the row of an input and evaluates its guards.
//!
//! The tests below are those of task T15: the named conditions over every model state, the
//! selection of exactly one row, one refusal or one recorded rejection for every pair of source
//! state and input kind, and a positive and a negative case of each guard of each row.

mod model;
mod step;

mod tests;
