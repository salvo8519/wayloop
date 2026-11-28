//! Tests of the base read through git (SPEC-0001 T15: R13, R19).

use std::io;

use wayloop_core::artifacts::locations::{MAX_FILE_BYTES, Stored, StoredFile};
use wayloop_schemas::validate::{EntryFormat, Status};
use wayloop_schemas::value::ProjectPath;

use super::{LOCAL_GIT_VARIABLES, base, failed, file_of, named, read_all};
use crate::project::LoadError;
use crate::test_support::TempProject;

const TASK: &str = "kind: task\nschema_version: 1\nid: TASK-0001\nstatus: draft\n";
const SPEC: &str = "# SPEC-0002: Export\n\n| | |\n| --- | --- |\n| Status | Approved |\n";

/// A repository whose commit on `main` holds a draft task, an approved specification in
/// Markdown, a file outside the locations and a link; `origin/HEAD` names `main` when `remote`.
fn repository(name: &str, remote: bool) -> TempProject {
    let project = TempProject::new(
        name,
        &[
            ("plan/items/TASK-0001.yaml", TASK.as_bytes()),
            ("specs/0002-export/spec.md", SPEC.as_bytes()),
            ("plan/items/notes.txt", b"not an artifact"),
            ("docs/TASK-0009.yaml", TASK.as_bytes()),
        ],
    );
    project.git(&["init", "--quiet"]);
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        "TASK-0001.yaml",
        project.root().join("plan/items/TASK-0002.yaml"),
    )
    .unwrap();
    project.git(&["add", "--all"]);
    project.git(&["commit", "--quiet", "-m", "base"]);
    if remote {
        project.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        project.git(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ]);
    }
    project
}

/// The identifiers and statuses of `read`.
fn pairs(read: &[wayloop_schemas::validate::BaseStatus]) -> Vec<(&str, Status)> {
    read.iter().map(|b| (b.id.as_str(), b.status)).collect()
}

#[test]
fn the_statuses_of_the_stored_artifacts_of_the_reference_are_read_by_the_core() {
    let project = repository("base-named", false);
    // The working tree changes; the base is the commit.
    std::fs::write(
        project.root().join("plan/items/TASK-0001.yaml"),
        TASK.replace("draft", "done"),
    )
    .unwrap();
    let read = base(project.root(), Some("main")).unwrap().unwrap();
    // In the order of the paths; the link and the files outside the locations give nothing.
    assert_eq!(
        pairs(&read),
        [
            ("TASK-0001", Status::Draft),
            ("SPEC-0002", Status::Approved)
        ]
    );
}

#[test]
fn the_default_branch_is_origin_head_and_without_it_there_is_no_base() {
    let project = repository("base-default", true);
    let read = base(project.root(), None).unwrap().unwrap();
    assert_eq!(read.len(), 2);
    let project = repository("base-no-remote", false);
    assert_eq!(base(project.root(), None).unwrap(), None);
}

#[test]
fn a_named_reference_that_names_no_commit_is_not_found() {
    let project = repository("base-unknown", false);
    for reference in ["no-such-branch", "--output=x", ""] {
        let Err(LoadError::Base(error)) = base(project.root(), Some(reference)) else {
            panic!("{reference}");
        };
        assert_eq!(error.kind(), io::ErrorKind::NotFound, "{reference}");
        assert_eq!(error.reference(), reference);
    }
}

#[test]
fn a_root_outside_a_work_tree_or_ignored_there_has_no_base_even_with_a_reference() {
    // #6, decided by the orchestrator on 2026-11-28 by the maintainer's criterion: the files
    // of such a root are not versioned, so the default branch says nothing of them.
    let project = repository("base-ignored", true);
    std::fs::create_dir_all(project.root().join("build/plan/items")).unwrap();
    std::fs::write(project.root().join(".gitignore"), "build/\n").unwrap();
    let ignored = project.root().join("build");
    assert_eq!(base(&ignored, Some("main")).unwrap(), None);
    assert_eq!(base(&ignored, None).unwrap(), None);
    // The folder of the repository itself is not in the work tree.
    assert_eq!(
        base(&project.root().join(".git"), Some("main")).unwrap(),
        None
    );
}

#[test]
fn a_project_new_on_a_branch_has_a_base_without_its_artifacts() {
    // The folder is versioned, but the default branch does not hold it yet: every artifact of
    // the project is new, and its initial status is checked (R19).
    let project = repository("base-new-folder", true);
    let folder = project.root().join("tools");
    std::fs::create_dir_all(folder.join("plan/items")).unwrap();
    std::fs::write(folder.join("plan/items/TASK-0005.yaml"), TASK).unwrap();
    assert_eq!(base(&folder, None).unwrap(), Some(Vec::new()));
}

#[test]
fn a_file_beyond_its_bound_gives_no_status_and_the_files_after_it_are_still_read() {
    let mut large = TASK.replace("TASK-0001", "TASK-0003").into_bytes();
    large.extend(std::iter::repeat_n(b'#', MAX_FILE_BYTES));
    let fourth = TASK.replace("TASK-0001", "TASK-0004");
    let project = TempProject::new(
        "base-large",
        &[
            ("plan/items/TASK-0001.yaml", TASK.as_bytes()),
            ("plan/items/TASK-0003.yaml", &large),
            ("plan/items/TASK-0004.yaml", fourth.as_bytes()),
        ],
    );
    project.git(&["init", "--quiet"]);
    project.git(&["add", "--all"]);
    project.git(&["commit", "--quiet", "-m", "base"]);
    let read = base(project.root(), Some("HEAD")).unwrap().unwrap();
    let ids: Vec<&str> = read.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["TASK-0001", "TASK-0004"]);
}

#[test]
fn an_object_over_its_bound_is_refused_by_its_listed_size_and_never_asked_of_git() {
    // The object name names nothing: had git been asked for it, the read would fail.
    let project = TempProject::new("base-not-asked", &[]);
    let file = StoredFile {
        path: ProjectPath::new("plan/items/TASK-0001.yaml"),
        stored: Stored::Yaml,
    };
    let unknown = "0".repeat(40);
    let entries = read_all(
        project.root(),
        vec![(file, unknown, MAX_FILE_BYTES + 1)],
        "main",
    )
    .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].format, EntryFormat::Unreadable);
}

#[test]
fn the_kinds_of_the_errors_of_git() {
    // Only a reference that names no commit is `NotFound`; an empty name of a commit is
    // invalid data; any failure to start or to read is `Other`.
    let error = named("main", b" \n").unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert_eq!(named("main", b"abc\n").unwrap(), "abc");
    let not_found = io::Error::from(io::ErrorKind::NotFound);
    assert_eq!(failed("main", &not_found).kind(), io::ErrorKind::Other);
}

#[test]
fn a_record_of_the_listing_is_a_file_only_when_it_is_a_regular_blob() {
    let object = "0123456789abcdef0123456789abcdef01234567";
    let record =
        |mode: &str, kind: &str, size: &str| format!("{mode} {kind} {object} {size}\tplan/A.yaml");
    assert_eq!(
        file_of(record("100644", "blob", "    123").as_bytes()),
        Some(("plan/A.yaml".to_owned(), object.to_owned(), 123))
    );
    assert!(file_of(record("100755", "blob", "1").as_bytes()).is_some());
    assert_eq!(file_of(record("120000", "blob", "9").as_bytes()), None);
    assert_eq!(file_of(record("160000", "commit", "-").as_bytes()), None);
    assert_eq!(file_of(b"100644 blob x 1\tplan/\xff.yaml"), None);
}

#[test]
fn the_local_git_variables_include_every_variable_the_installed_git_lists() {
    // `LOCAL_GIT_VARIABLES` is a deliberate copy of the list that git gives with
    // `git rev-parse --local-env-vars`: a fixed list keeps the behaviour of the runtime the same
    // under every version of git and costs no process at each start. This test keeps the copy
    // equal to its source or wider, so a variable that a newer git adds fails here first.
    let output = std::process::Command::new("git")
        .args(["rev-parse", "--local-env-vars"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let listed = String::from_utf8(output.stdout).unwrap();
    let missing: Vec<&str> = listed
        .lines()
        .filter(|variable| !LOCAL_GIT_VARIABLES.contains(variable))
        .collect();
    assert_eq!(missing, Vec::<&str>::new());
    assert_ne!(listed.lines().count(), 0, "{listed}");
}
