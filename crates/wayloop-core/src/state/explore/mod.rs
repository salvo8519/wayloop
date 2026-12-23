//! The test oracle of the transition table (SPEC-0002 plan rule 10; tasks T15 and T16),
//! compiled for tests only: it decides nothing at run time.
//!
//! - [`model`]: the facts of the model of one issue and the enumeration of its states, on which
//!   the selection of the core ([`selection`](super::selection)) is evaluated.
//! - [`step`]: the model step of the effects: the state and the events that the row of an input
//!   gives on the model, with the rows it chains, and the check against the columns To and
//!   Recorded of each row.
//! - [`environment`]: what the actors outside the engine produce in a state (task T16).
//! - [`gates`] and [`sessions`]: the gate machine and the two sessions beside the issue (task
//!   T16b), with property E6 and invariants 6 and 8.
//! - [`search`]: the search breadth first and by seeded walks, with the properties of
//!   [`properties`] after each step and on the graph; [`regressions`] keeps its counterexamples.
//!
//! The tests below are those of task T15: the named conditions over every model state, the
//! selection of exactly one row, one refusal or one recorded rejection for every pair of source
//! state and input kind, a positive and a negative case of each guard of each row, and the step
//! of every row in its columns To and Recorded. The three that enumerate every model state run in
//! a release build (`uv run just explore`), as the search of plan rule 10 does. The search of T16
//! runs there too, at the depth the budget allows (`search`).

#[cfg(test)]
mod conformance;

mod environment;

mod gates;

pub(super) mod model;

mod properties;

mod regressions;

mod search;

mod sessions;

mod step;

mod tests;
