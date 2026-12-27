//! The golden ledger of the repository (SPEC-0003 AC21, AC67; R3, R25, R54): a small ledger in
//! `tests/golden/ledger/ledger.jsonl` and its projection `state.yaml`, whose every value a person
//! reviewed against SPEC-0002 and SPEC-0003 before it was committed, never produced by the code
//! under test. CI replays it on Linux and Windows, and on macOS before a release (#507); each
//! platform must give the same bytes. `fold_version` records the fold version at which the
//! projection was reviewed.
// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(clippy::unwrap_used, clippy::panic)]
#![allow(
    clippy::disallowed_methods,
    reason = "the test reads the golden files of the repository"
)]

use std::path::PathBuf;

use wayloop_core::ledger::layout;
use wayloop_core::ledger::projection::text;
use wayloop_core::state::fold::FOLD_VERSION;
use wayloop_runtime::ledger::loader::load;
use wayloop_runtime::test_support::ledger::{Memory, schemas};
use wayloop_schemas::event::Seq;

/// The file `name` of the golden ledger, `tests/golden/ledger/` of the repository.
fn golden(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/ledger")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// Whether the projection `replayed` of the golden ledger may stand, given the fold version
/// `reviewed` at which a person reviewed the golden projection and the fold version `current` of
/// the engine (R54): the message that names the fold version otherwise.
fn check(reviewed: u64, current: u64, golden: &[u8], replayed: &[u8]) -> Result<(), String> {
    if reviewed != current {
        return Err(format!(
            "FOLD_VERSION is {current}, and the golden state.yaml was reviewed at fold version \
             {reviewed}: have a person review tests/golden/ledger/state.yaml for fold version \
             {current}, then record {current} in tests/golden/ledger/fold_version."
        ));
    }
    if golden != replayed {
        return Err(format!(
            "The state replayed from the golden ledger changed while FOLD_VERSION stayed \
             {current}: raise FOLD_VERSION in crates/wayloop-core/src/state/fold.rs, and have a \
             person review the new tests/golden/ledger/state.yaml before it is committed.\n\
             replayed:\n{}",
            String::from_utf8_lossy(replayed)
        ));
    }
    Ok(())
}

#[test]
fn ac21_the_golden_ledger_replays_to_its_reviewed_projection_byte_for_byte() {
    let memory = Memory::new();
    memory.put(&layout::segment(Seq::new(0)), &golden("ledger.jsonl"));
    let loader = load(&memory, schemas()).unwrap();
    let replayed = text(loader.loaded().state()).unwrap().unwrap();
    let reviewed: u64 = String::from_utf8(golden("fold_version"))
        .unwrap()
        .trim_end()
        .parse()
        .unwrap();
    if let Err(message) = check(
        reviewed,
        FOLD_VERSION,
        &golden("state.yaml"),
        replayed.as_bytes(),
    ) {
        panic!("{message}");
    }
}

#[test]
fn ac67_a_changed_state_with_the_same_fold_version_fails_and_names_the_fold_version() {
    let golden = b"\"seq\": \"5\"\n";
    let changed = b"\"seq\": \"6\"\n";
    assert_eq!(check(1, 1, golden, golden), Ok(()));
    let unchanged_version = check(1, 1, golden, changed).unwrap_err();
    assert!(
        unchanged_version.contains("FOLD_VERSION stayed 1"),
        "{unchanged_version}"
    );
    // A raised fold version needs the golden projection reviewed again, even when it is equal.
    let raised = check(1, 2, golden, golden).unwrap_err();
    assert!(raised.contains("FOLD_VERSION is 2"), "{raised}");
}
