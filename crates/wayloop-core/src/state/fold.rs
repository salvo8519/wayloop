//! The version of the fold of the state (SPEC-0003 R54): the one number that changes whenever
//! `apply` folds an event into a different state, so that a snapshot written by another fold is
//! ignored and the golden ledger of the repository is reviewed again.

/// The version of the fold of this engine, recorded in every snapshot (R31, R54). Raise it in the
/// change that makes `apply` give another state for the same events; the golden test of the
/// repository fails while the replayed state changes and this number does not (AC67).
pub const FOLD_VERSION: u64 = 1;
