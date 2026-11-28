//! Tests of the base read through git (SPEC-0001 T15: R13, R19).

use std::path::Path;
use std::process::Command;

use wayloop_schemas::validate::Status;

use super::{base, file_of};
use crate::project::LoadError;
use crate::test_support::TempProject;
use wayloop_core::artifacts::locations::MAX_FILE_BYTES;

/// Runs git with `args` in `root`, with an identity of its own, and stops the test when it
/// fails.
fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(status.status.success(), "{status:?}");
}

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
    let root = project.root();
    git(root, &["init", "--quiet"]);
    #[cfg(unix)]
    std::os::unix::fs::symlink("TASK-0001.yaml", root.join("plan/items/TASK-0002.yaml")).unwrap();
    git(root, &["add", "--all"]);
    git(root, &["commit", "--quiet", "-m", "base"]);
    if remote {
        git(root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(
            root,
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/main",
            ],
        );
    }
    project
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
    let statuses: Vec<(&str, Status)> = read.iter().map(|b| (b.id.as_str(), b.status)).collect();
    // In the order of the paths; the link and the files outside the locations give nothing.
    assert_eq!(
        statuses,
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
    // Outside a repository there is no default branch either.
    let plain = TempProject::new(
        "base-no-repository",
        &[("plan/items/TASK-0001.yaml", TASK.as_bytes())],
    );
    if Command::new("git")
        .arg("-C")
        .arg(plain.root())
        .args(["rev-parse", "--git-dir"])
        .output()
        .is_ok_and(|o| !o.status.success())
    {
        assert_eq!(base(plain.root(), None).unwrap(), None);
    }
}

#[test]
fn a_named_reference_that_names_no_commit_is_an_error_of_the_environment() {
    let project = repository("base-unknown", false);
    for reference in ["no-such-branch", "--output=x", ""] {
        let Err(LoadError::Base(error)) = base(project.root(), Some(reference)) else {
            panic!("{reference}");
        };
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound, "{reference}");
        assert_eq!(error.reference(), reference);
    }
}

#[test]
fn a_record_of_the_listing_is_a_file_only_when_it_is_a_regular_blob() {
    let object = "0123456789abcdef0123456789abcdef01234567";
    let record = |mode: &str, kind: &str| format!("{mode} {kind} {object}\tplan/items/A.yaml");
    assert_eq!(
        file_of(record("100644", "blob").as_bytes()),
        Some(("plan/items/A.yaml".to_owned(), object.to_owned()))
    );
    assert!(file_of(record("100755", "blob").as_bytes()).is_some());
    assert_eq!(file_of(record("120000", "blob").as_bytes()), None);
    assert_eq!(file_of(record("160000", "commit").as_bytes()), None);
    assert_eq!(file_of(b"100644 blob x\tplan/\xff.yaml"), None);
}

#[test]
fn a_file_beyond_its_bound_gives_no_status_and_the_files_after_it_are_still_read() {
    let mut large = TASK.replace("TASK-0001", "TASK-0003").into_bytes();
    large.extend(std::iter::repeat_n(b'#', MAX_FILE_BYTES));
    let project = TempProject::new(
        "base-large",
        &[
            ("plan/items/TASK-0001.yaml", TASK.as_bytes()),
            ("plan/items/TASK-0003.yaml", &large),
            (
                "plan/items/TASK-0004.yaml",
                TASK.replace("TASK-0001", "TASK-0004").as_bytes(),
            ),
        ],
    );
    git(project.root(), &["init", "--quiet"]);
    git(project.root(), &["add", "--all"]);
    git(project.root(), &["commit", "--quiet", "-m", "base"]);
    let read = base(project.root(), Some("HEAD")).unwrap().unwrap();
    let ids: Vec<&str> = read.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["TASK-0001", "TASK-0004"]);
}
