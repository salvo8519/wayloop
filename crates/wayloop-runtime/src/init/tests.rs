//! The tests of `init` in the runtime (SPEC-0001 T20, Tests first): what is found, and the
//! application of a plan, never outside the root nor through a symbolic link.

use std::fs;

use serde_json::json;
use wayloop_core::init::{Guide, Plan, structure};
use wayloop_core::ledger::verify::EventSchemas;
use wayloop_schemas::commands::LedgerFound;

use super::{apply, found, now, random_bytes};
use crate::ledger::Files;
use crate::ledger::writer::Created;
use crate::test_support::TempProject;

fn schemas() -> &'static EventSchemas {
    static SCHEMAS: std::sync::OnceLock<EventSchemas> = std::sync::OnceLock::new();
    SCHEMAS.get_or_init(|| EventSchemas::load().unwrap())
}

/// The plan that creates every file of the structure and no ledger.
fn every_file() -> Plan {
    Plan {
        create: structure().iter().collect(),
        conflicts: Vec::new(),
        genesis: Vec::new(),
        kinds: Vec::new(),
        defaults_applied: Vec::new(),
        ledger_exists: true,
        guide: None,
    }
}

#[test]
fn nothing_is_found_in_an_empty_project_and_every_file_once_written() {
    let project = TempProject::new("init-found", &[]);
    let storage = Files::new(project.root().join(".git-common").join("wayloop"));
    let before = found(project.root(), &storage, schemas());
    assert_eq!(before.files.len(), 0);
    assert_eq!(before.ledger, LedgerFound::Absent);
    assert!(before.refused.is_none());
    let created = apply(project.root(), &every_file(), &storage, schemas()).unwrap();
    assert_eq!(created.created, Created::Exists, "no genesis in the plan");
    let after = found(project.root(), &storage, schemas());
    assert_eq!(after.files.len(), structure().len());
    for (file, expected) in after.files.iter().zip(structure()) {
        assert_eq!(file.path, expected.path);
        assert_eq!(file.sha256.as_ref(), Some(&expected.sha256));
    }
    let written = fs::read_to_string(project.root().join("specs/constitution.md")).unwrap();
    assert_eq!(written, structure()[3].content);
}

#[test]
fn an_existing_file_is_never_written() {
    let project = TempProject::new("init-existing", &[("plan/briefs/README.md", b"mine")]);
    let storage = Files::new(project.root().join("wayloop"));
    let found = found(project.root(), &storage, schemas());
    assert_eq!(found.files.len(), 1);
    assert!(found.files[0].sha256.is_some());
    // A plan that names it anyway (a race, or a plan forged with --input) fails at its file and
    // leaves it as it was.
    let refused = apply(project.root(), &every_file(), &storage, schemas()).unwrap_err();
    assert_eq!(refused.first().code().to_string(), "storage_failed");
    let kept = fs::read(project.root().join("plan/briefs/README.md")).unwrap();
    assert_eq!(kept, b"mine");
}

#[cfg(unix)]
#[test]
fn no_write_goes_through_a_symbolic_link_or_outside_the_root() {
    use std::os::unix::fs::symlink;
    let outside = TempProject::new("init-outside", &[]);
    let project = TempProject::new("init-links", &[]);
    // `plan` is a link to a folder outside the root, and the constitution a dangling link.
    symlink(outside.root(), project.root().join("plan")).unwrap();
    fs::create_dir(project.root().join("specs")).unwrap();
    symlink(
        outside.root().join("constitution.md"),
        project.root().join("specs/constitution.md"),
    )
    .unwrap();
    let storage = Files::new(project.root().join("wayloop"));
    let found = found(project.root(), &storage, schemas());
    let unhashed: Vec<&str> = found
        .files
        .iter()
        .filter(|f| f.sha256.is_none())
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(
        unhashed,
        [
            "plan/briefs/README.md",
            "plan/council/README.md",
            "plan/items/README.md",
            "specs/constitution.md",
        ]
    );
    // Even a plan that names them is refused at the link: nothing is written outside.
    let refused = apply(project.root(), &every_file(), &storage, schemas()).unwrap_err();
    assert_eq!(refused.first().code().to_string(), "storage_failed");
    assert_eq!(fs::read_dir(outside.root()).unwrap().count(), 0);
    let mut only_specs = every_file();
    only_specs
        .create
        .retain(|f| f.path.as_str().starts_with("specs/_templates/"));
    apply(project.root(), &only_specs, &storage, schemas()).unwrap();
    assert_eq!(fs::read_dir(outside.root()).unwrap().count(), 0);
}

#[test]
fn a_file_larger_than_the_bound_is_found_without_a_hash() {
    let big = vec![b'a'; wayloop_core::artifacts::locations::MAX_FILE_BYTES + 1];
    let project = TempProject::new("init-big", &[("specs/constitution.md", &big)]);
    let storage = Files::new(project.root().join("wayloop"));
    let found = found(project.root(), &storage, schemas());
    assert_eq!(found.files.len(), 1);
    assert!(found.files[0].sha256.is_none());
}

#[test]
fn a_broken_ledger_is_found_with_its_own_code() {
    // #5, decided by the maintainer on 2026-12-22: the ledger is loaded, so that a broken one is
    // reported with its code.
    let project = TempProject::new("init-broken", &[]);
    let wayloop = project.root().join("wayloop");
    fs::create_dir_all(wayloop.join("ledger")).unwrap();
    fs::write(wayloop.join("ledger/000000000000.jsonl"), b"{not json}\n").unwrap();
    let found = found(project.root(), &Files::new(&wayloop), schemas());
    assert_eq!(found.ledger, LedgerFound::Present);
    let refused = found.refused.unwrap();
    assert_eq!(refused.first().code().to_string(), "ledger_line_malformed");
}

#[test]
fn the_clock_and_the_random_bytes_give_a_time_and_an_identifier() {
    let at = now().unwrap();
    assert!(at.as_str() > "2026-01-01T00:00:00Z", "{}", at.as_str());
    let (a, b) = (random_bytes().unwrap(), random_bytes().unwrap());
    assert_ne!(a, b);
    let id = wayloop_core::init::ledger_id(a);
    assert_eq!(json!(id).as_str().map(str::len), Some(36));
}

#[test]
fn the_guide_is_written_alone_and_never_over_a_project_file() {
    let project = TempProject::new("init-guide", &[]);
    let storage = Files::new(project.root().join("wayloop"));
    let found = found(project.root(), &storage, schemas());
    assert!(
        found
            .root_name
            .as_deref()
            .is_some_and(|n| n.ends_with("init-guide"))
    );
    let plan = Plan {
        create: Vec::new(),
        guide: Some(Guide {
            path: wayloop_schemas::value::ProjectPath::new("wayloop.toml"),
            content: "# guide\n".to_owned(),
            to_fill: Vec::new(),
        }),
        ..every_file()
    };
    apply(project.root(), &plan, &storage, schemas()).unwrap();
    let written = fs::read_to_string(project.root().join("wayloop.toml")).unwrap();
    assert_eq!(written, "# guide\n");
    assert!(!project.root().join("plan").exists());
    let again = apply(project.root(), &plan, &storage, schemas()).unwrap_err();
    assert_eq!(again.first().code().to_string(), "storage_failed");
    assert_eq!(
        fs::read_to_string(project.root().join("wayloop.toml")).unwrap(),
        "# guide\n"
    );
}
