//! `wayloop init` end to end with the built binary (SPEC-0001 T20, #5): in a temporary git
//! repository, refused for a channel that is not a person's, and, on Linux, run by a person at
//! a pseudo-terminal given by `script` of util-linux: the structure and the ledger created, then
//! `wayloop validate` exits with 0, a second run changes nothing, and read-only mode set by
//! `--set channel.read_only=true` refuses it (T4-Q1, the first command that changes something),
//! and a broken ledger stops it with exit code 3 (#500).
// A test stops at the line that failed.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the tests write the files of a project and run the built binary"
)]

use std::path::Path;
use std::process::Output;

use serde_json::Value;
use wayloop_runtime::test_support::{FILLED_PROJECT_FILE, TempProject};

/// A git repository with the project file of the tests of `init` and nothing else, from the
/// one helper of `wayloop_runtime::test_support`.
fn repository(name: &str) -> TempProject {
    TempProject::repository(name, &[("wayloop.toml", FILLED_PROJECT_FILE.as_bytes())])
}

/// The envelope printed in `output` and the exit code.
fn printed(output: &Output) -> (Value, i32) {
    let stdout = String::from_utf8(output.stdout.clone()).unwrap();
    let line = stdout.trim_end_matches(['\r', '\n']);
    let envelope = serde_json::from_str(line)
        .unwrap_or_else(|e| panic!("{e}: {stdout:?} {:?}", output.stderr));
    (envelope, output.status.code().unwrap())
}

/// The binary with `args` in `project`, with standard input that is not a terminal.
fn wayloop(project: &TempProject, args: &[&str]) -> (Value, i32) {
    let output = project
        .command(env!("CARGO_BIN_EXE_wayloop"))
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    printed(&output)
}

/// Whether the folder `plan` or the ledger exists in `root`.
fn changed(root: &Path) -> bool {
    root.join("plan").exists() || root.join(".git/wayloop/ledger").exists()
}

#[test]
fn init_without_a_terminal_is_refused_with_person_only_and_changes_nothing() {
    // SPEC-0004 R19, R40 class 3, before read-only mode at class 4.
    let project = repository("bin-init-not-a-person");
    for args in [
        &["init", "--run-by", "@maintainer"][..],
        &["init", "--set", "channel.read_only=true"],
    ] {
        let (envelope, code) = wayloop(&project, args);
        assert_eq!(code, 1, "{envelope}");
        assert_eq!(envelope["error"]["code"], "person_only");
    }
    assert!(!changed(project.root()));
}

/// The binary with `args` in `project`, with standard input a pseudo-terminal of `script`, so
/// that the binary runs as for a person at an interactive terminal.
#[cfg(target_os = "linux")]
fn at_a_terminal(project: &TempProject, args: &[&str]) -> (Value, i32) {
    let quoted = |text: &str| format!("'{}'", text.replace('\'', r"'\''"));
    let line: Vec<String> = std::iter::once(env!("CARGO_BIN_EXE_wayloop"))
        .chain(args.iter().copied())
        .map(quoted)
        .collect();
    let output = project
        .command("script")
        .args([
            "--quiet",
            "--return",
            "--command",
            &line.join(" "),
            "/dev/null",
        ])
        .stdin(std::process::Stdio::null())
        .output()
        .expect("script of util-linux gives the pseudo-terminal of these tests");
    printed(&output)
}

#[cfg(target_os = "linux")]
#[test]
fn a_person_creates_the_structure_that_validates_and_a_second_run_changes_nothing() {
    let project = repository("bin-init-person");
    let (envelope, code) = at_a_terminal(&project, &["init", "--run-by", "@maintainer"]);
    assert_eq!(code, 0, "{envelope}");
    assert_eq!(envelope["data"]["changes"].as_array().unwrap().len(), 10);
    assert!(project.root().join("specs/_templates/spec.md").is_file());
    // An empty project after `wayloop init` passes `wayloop validate` (#5).
    let (validated, code) = wayloop(&project, &["validate"]);
    assert_eq!(code, 0, "{validated}");
    let (again, code) = at_a_terminal(&project, &["init", "--run-by", "@maintainer"]);
    assert_eq!(code, 0, "{again}");
    assert_eq!(again["data"]["changes"].as_array().unwrap().len(), 0);
    assert_eq!(again["data"]["ledger_exists"], true);
}

#[cfg(target_os = "linux")]
#[test]
fn read_only_mode_set_on_the_command_line_refuses_init() {
    // SPEC-0004 AC23 through the configuration of the binary (T4-Q1).
    let project = repository("bin-init-read-only");
    let args = [
        "init",
        "--run-by",
        "@maintainer",
        "--set",
        "channel.read_only=true",
    ];
    let (envelope, code) = at_a_terminal(&project, &args);
    assert_eq!(code, 1, "{envelope}");
    assert_eq!(envelope["error"]["code"], "read_only");
    assert_eq!(envelope["error"]["pointer"], "");
    assert!(!changed(project.root()));
}

#[cfg(target_os = "linux")]
#[test]
fn a_dry_run_at_a_terminal_writes_nothing() {
    // SPEC-0004 AC5 end to end.
    let project = repository("bin-init-dry");
    let (envelope, code) =
        at_a_terminal(&project, &["init", "--run-by", "@maintainer", "--dry-run"]);
    assert_eq!(code, 0, "{envelope}");
    assert_eq!(envelope["meta"]["dry_run"], true);
    assert_eq!(envelope["data"]["changes"].as_array().unwrap().len(), 10);
    assert!(!changed(project.root()));
}

#[cfg(target_os = "linux")]
#[test]
fn an_empty_repository_gets_the_guide_and_once_filled_a_project_that_validates() {
    // Q1 (#5, decided by the maintainer on 2026-12-22), end to end with the built binary.
    let project = TempProject::repository("bin-init-guide", &[]);
    let (guide, code) = at_a_terminal(&project, &["init", "--run-by", "@maintainer"]);
    assert_eq!(code, 0, "{guide}");
    assert_eq!(guide["data"]["changes"].as_array().unwrap().len(), 1);
    assert!(!changed(project.root()));
    let (refused, code) = at_a_terminal(&project, &["init", "--run-by", "@maintainer"]);
    assert_eq!(code, 1, "{refused}");
    assert_eq!(refused["error"]["code"], "budget_missing");
    std::fs::write(project.root().join("wayloop.toml"), FILLED_PROJECT_FILE).unwrap();
    let (created, code) = at_a_terminal(&project, &["init", "--run-by", "@maintainer"]);
    assert_eq!(code, 0, "{created}");
    assert_eq!(created["data"]["changes"].as_array().unwrap().len(), 10);
    let (validated, code) = wayloop(&project, &["validate"]);
    assert_eq!(code, 0, "{validated}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_broken_ledger_stops_init_with_exit_code_3_and_nothing_is_written() {
    // SPEC-0004 R40 class 7, end to end (#500, decided by the maintainer on 2026-12-22): a code
    // the loader of the ledger reports exits with code 3.
    let project = repository("bin-init-broken-ledger");
    let ledger = project.root().join(".git/wayloop/ledger");
    std::fs::create_dir_all(&ledger).unwrap();
    std::fs::write(ledger.join("000000000000.jsonl"), "{not json}\n").unwrap();
    let (envelope, code) = at_a_terminal(&project, &["init", "--run-by", "@maintainer"]);
    assert_eq!(code, 3, "{envelope}");
    assert_eq!(envelope["error"]["code"], "ledger_line_malformed");
    assert!(!project.root().join("plan").exists());
}
