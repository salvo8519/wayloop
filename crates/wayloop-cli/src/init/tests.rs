//! The tests of `init` through the command line in-process (SPEC-0001 T20, Tests first; #5):
//! a person at an interactive terminal in a temporary git repository.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::Value;
use wayloop_runtime::config::UserPlace;
use wayloop_runtime::test_support::{FILLED_PROJECT_FILE, TempProject};

use super::super::{World, run};

/// The paths of the structure, in the order of creation (plan of SPEC-0001).
const PATHS: [&str; 7] = [
    "plan/briefs/README.md",
    "plan/council/README.md",
    "plan/items/README.md",
    "specs/constitution.md",
    "specs/_templates/spec.md",
    "specs/_templates/plan.md",
    "specs/_templates/tasks.md",
];

/// A git repository with the project file of the tests of `init` and nothing else, from the
/// one helper of `wayloop_runtime::test_support`.
fn repository(name: &str) -> TempProject {
    TempProject::repository(name, &[("wayloop.toml", FILLED_PROJECT_FILE.as_bytes())])
}

/// A person at an interactive terminal in `root`, with no user file and no variable.
fn person(root: PathBuf) -> World {
    World {
        user: UserPlace::At(root.join(".no-config/wayloop/config.toml")),
        root,
        variables: Vec::new(),
        terminal: true,
        clock: || Some(1_800_000_000),
        random: || Ok([0x5a; 16]),
    }
}

/// The envelope `init` prints with `args` in `world`, and its exit code.
fn init(world: &World, args: &[&str]) -> (Value, ExitCode) {
    let args: Vec<String> = ["init"]
        .iter()
        .chain(args)
        .map(ToString::to_string)
        .collect();
    let mut out = Vec::new();
    let ran = run(&args, world, &mut &b""[..], &mut out).unwrap();
    (serde_json::from_slice(&out).unwrap(), ran.code)
}

/// The paths of the changes of `envelope` that create a file.
fn created(envelope: &Value) -> Vec<String> {
    envelope["data"]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["target"] == "file")
        .map(|c| c["path"].as_str().unwrap().to_owned())
        .collect()
}

/// The segments of the ledger of `project`.
fn segments(project: &TempProject) -> usize {
    let Ok(entries) = fs::read_dir(project.root().join(".git/wayloop/ledger")) else {
        return 0;
    };
    entries
        .filter(|e| {
            let name = e.as_ref().unwrap().file_name();
            name.to_string_lossy().ends_with(".jsonl")
        })
        .count()
}

#[test]
fn init_creates_the_structure_and_the_ledger_and_a_second_run_changes_nothing() {
    let project = repository("cli-init");
    let world = person(project.root().to_path_buf());
    let (first, code) = init(&world, &["--run-by", "@maintainer"]);
    assert_eq!(code, ExitCode::SUCCESS, "{first}");
    assert_eq!(created(&first), PATHS);
    assert_eq!(first["data"]["ledger_exists"], false);
    for path in PATHS {
        assert!(project.root().join(path).is_file(), "{path}");
    }
    assert_eq!(segments(&project), 1);
    let ledger = fs::read_to_string(
        project
            .root()
            .join(".git/wayloop/ledger/000000000000.jsonl"),
    )
    .unwrap();
    let kinds: Vec<String> = ledger
        .lines()
        .map(|l| {
            serde_json::from_str::<Value>(l).unwrap()["kind"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(kinds, ["ledger_created", "limits_set", "policy_set"]);
    // A second run changes nothing: no file, no event.
    let before = fs::read(
        project
            .root()
            .join(".git/wayloop/ledger/000000000000.jsonl"),
    )
    .unwrap();
    let (second, code) = init(&world, &["--run-by", "@maintainer"]);
    assert_eq!(code, ExitCode::SUCCESS, "{second}");
    assert_eq!(second["data"]["changes"].as_array().unwrap().len(), 0);
    assert_eq!(second["data"]["ledger_exists"], true);
    let after = fs::read(
        project
            .root()
            .join(".git/wayloop/ledger/000000000000.jsonl"),
    )
    .unwrap();
    assert_eq!(before, after);
}

#[test]
fn an_existing_file_with_other_content_is_kept_and_reported() {
    // Q1 of the plan of SPEC-0001.
    let project = repository("cli-init-kept");
    fs::create_dir_all(project.root().join("specs")).unwrap();
    fs::write(project.root().join("specs/constitution.md"), "# Ours\n").unwrap();
    let world = person(project.root().to_path_buf());
    let (envelope, code) = init(&world, &["--run-by", "@maintainer"]);
    assert_eq!(code, ExitCode::SUCCESS, "{envelope}");
    let warnings = envelope["diagnostics"]["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["code"], "init_conflict");
    assert_eq!(warnings[0]["pointer"], "/found/0");
    assert!(!created(&envelope).contains(&"specs/constitution.md".to_owned()));
    let kept = fs::read_to_string(project.root().join("specs/constitution.md")).unwrap();
    assert_eq!(kept, "# Ours\n");
}

#[test]
fn a_dry_run_writes_nothing_and_lists_the_planned_changes() {
    // SPEC-0004 AC5, AC24.
    let project = repository("cli-init-dry");
    let world = person(project.root().to_path_buf());
    let (envelope, code) = init(&world, &["--run-by", "@maintainer", "--dry-run"]);
    assert_eq!(code, ExitCode::SUCCESS, "{envelope}");
    assert_eq!(envelope["meta"]["dry_run"], true);
    assert_eq!(created(&envelope), PATHS);
    for path in PATHS {
        assert!(!project.root().join(path).exists(), "{path}");
    }
    assert!(!project.root().join("plan").exists());
    assert_eq!(segments(&project), 0);
}

#[test]
fn init_in_read_only_mode_through_its_configuration_is_refused() {
    // SPEC-0004 AC23 through the configuration of the command line (T4-Q1): `--set`.
    let project = repository("cli-init-read-only");
    let world = person(project.root().to_path_buf());
    let args = ["--run-by", "@maintainer", "--set", "channel.read_only=true"];
    let (envelope, code) = init(&world, &args);
    assert_eq!(code, ExitCode::from(1));
    assert_eq!(envelope["error"]["code"], "read_only");
    assert!(!project.root().join("plan").exists());
    assert_eq!(segments(&project), 0);
}

#[test]
fn without_a_person_or_a_handle_or_a_repository_init_changes_nothing() {
    let project = repository("cli-init-refused");
    let mut world = person(project.root().to_path_buf());
    // No handle: the input is refused at /run_by.
    let (envelope, code) = init(&world, &[]);
    assert_eq!(code, ExitCode::from(1));
    assert_eq!(envelope["error"]["code"], "command_input");
    assert_eq!(envelope["error"]["pointer"], "/run_by");
    // Not a terminal: person_only.
    world.terminal = false;
    let (envelope, code) = init(&world, &["--run-by", "@maintainer"]);
    assert_eq!(code, ExitCode::from(1));
    assert_eq!(envelope["error"]["code"], "person_only");
    assert!(!project.root().join("plan").exists());
    // `--run-by` with `--input` is not understood.
    let (envelope, code) = init(&world, &["--run-by", "@a", "--input", "-"]);
    assert_eq!(code, ExitCode::from(2));
    assert_eq!(envelope["error"]["code"], "usage");
    // No git repository: the git common directory cannot be found, exit code 3.
    let plain = TempProject::new(
        "cli-init-no-git",
        &[("wayloop.toml", FILLED_PROJECT_FILE.as_bytes())],
    );
    let world = person(plain.root().to_path_buf());
    let (envelope, code) = init(&world, &["--run-by", "@maintainer"]);
    assert_eq!(code, ExitCode::from(3), "{envelope}");
    assert_eq!(envelope["error"]["code"], "input_unreadable");
    assert!(!plain.root().join("plan").exists());
}

/// The first line of a ledger whose genesis event declares a format version this engine does
/// not know: the ledger is unsupported (SPEC-0003 R23).
const UNSUPPORTED_LEDGER: &str =
    "{\"kind\":\"ledger_created\",\"schema_version\":1,\"payload\":{\"format_version\":2}}\n";

#[test]
fn a_broken_or_unsupported_ledger_is_reported_with_its_code_and_nothing_is_written() {
    // #5, decided by the maintainer on 2026-12-22: the ledger is loaded before anything is
    // written; every code its loader reports exits with code 3 (SPEC-0004 R40 class 7; #500,
    // decided by the maintainer on 2026-12-22).
    for (name, line, expected) in [
        ("cli-init-broken", "{not json}\n", "ledger_line_malformed"),
        (
            "cli-init-unsupported",
            UNSUPPORTED_LEDGER,
            "ledger_format_unknown",
        ),
    ] {
        let project = repository(name);
        let ledger = project.root().join(".git/wayloop/ledger");
        fs::create_dir_all(&ledger).unwrap();
        fs::write(ledger.join("000000000000.jsonl"), line).unwrap();
        let world = person(project.root().to_path_buf());
        let (envelope, code) = init(&world, &["--run-by", "@maintainer"]);
        assert_eq!(envelope["error"]["code"], expected, "{envelope}");
        assert_eq!(code, ExitCode::from(3), "{envelope}");
        assert!(!project.root().join("plan").exists());
    }
}

#[test]
fn an_input_that_contradicts_the_disk_is_refused_and_nothing_is_written() {
    // T20-Q7 (#5, decided by the maintainer on 2026-12-22): `--input` says that a ledger exists
    // and that no file of the structure exists; the disk holds no ledger.
    let project = repository("cli-init-contradiction");
    let world = person(project.root().to_path_buf());
    let input = serde_json::json!({
        "run_by": "@maintainer",
        "ledger_id": "5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54",
        "at": "2027-01-15T09:00:00Z",
        "ledger": "present",
    });
    let path = project.root().join("input.json");
    fs::write(&path, input.to_string()).unwrap();
    let (envelope, code) = init(&world, &["--input", path.to_str().unwrap()]);
    assert_eq!(code, ExitCode::from(1), "{envelope}");
    assert_eq!(envelope["error"]["code"], "command_input");
    assert_eq!(envelope["error"]["reason"], "conflict");
    assert_eq!(envelope["error"]["pointer"], "/ledger");
    assert!(envelope.get("data").is_none());
    assert!(!project.root().join("plan").exists());
    assert_eq!(segments(&project), 0);
    // On a dry run too.
    let (envelope, code) = init(&world, &["--input", path.to_str().unwrap(), "--dry-run"]);
    assert_eq!(code, ExitCode::from(1), "{envelope}");
    assert_eq!(envelope["error"]["reason"], "conflict");
    // The same input with the ledger absent agrees with the disk and is applied.
    let agreeing = serde_json::json!({
        "run_by": "@maintainer",
        "ledger_id": "5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54",
        "at": "2027-01-15T09:00:00Z",
        "ledger": "absent",
    });
    fs::write(&path, agreeing.to_string()).unwrap();
    let (envelope, code) = init(&world, &["--input", path.to_str().unwrap()]);
    assert_eq!(code, ExitCode::SUCCESS, "{envelope}");
    assert_eq!(segments(&project), 1);
}

#[test]
fn an_empty_repository_gets_the_guide_then_the_project_once_it_is_filled() {
    // Q1 (#5, decided by the maintainer on 2026-12-22).
    let project = TempProject::repository("cli-init-guide", &[]);
    let world = person(project.root().to_path_buf());
    let (guide, code) = init(&world, &["--run-by", "@maintainer"]);
    assert_eq!(code, ExitCode::SUCCESS, "{guide}");
    assert_eq!(created(&guide), ["wayloop.toml"]);
    assert_eq!(guide["data"]["to_fill"].as_array().unwrap().len(), 6);
    let written = fs::read_to_string(project.root().join("wayloop.toml")).unwrap();
    assert!(
        written.contains("approvers = [\"@maintainer\"]"),
        "{written}"
    );
    assert!(!project.root().join("plan").exists());
    assert_eq!(segments(&project), 0);
    // A second run before the guide is filled is refused with the codes of the members to fill.
    let (refused, code) = init(&world, &["--run-by", "@maintainer"]);
    assert_eq!(code, ExitCode::from(1), "{refused}");
    let codes: Vec<&str> = refused["error"]["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        ["budget_missing"; 5]
            .into_iter()
            .chain(["verify_checks_empty"])
            .collect::<Vec<_>>()
    );
    assert!(!project.root().join("plan").exists());
    // Filled: the budgets and the checks written in place of their comments.
    let filled = written
        .lines()
        .map(|line| match line.strip_prefix("# ") {
            Some(budget) if budget.ends_with(" =") => format!("{budget} 1000000"),
            Some("verify_checks = []") => "verify_checks = [\"test\"]".to_owned(),
            _ => line.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(project.root().join("wayloop.toml"), filled).unwrap();
    let (created_now, code) = init(&world, &["--run-by", "@maintainer"]);
    assert_eq!(code, ExitCode::SUCCESS, "{created_now}");
    assert_eq!(created(&created_now).len(), 7);
    assert_eq!(segments(&project), 1);
    assert!(created_now["data"].get("to_fill").is_none());
}

#[test]
fn a_dry_run_on_an_empty_repository_lists_the_guide_and_writes_nothing() {
    // SPEC-0004 AC24 as rewritten (#5, decided by the maintainer on 2026-12-22).
    let project = TempProject::repository("cli-init-guide-dry", &[]);
    let world = person(project.root().to_path_buf());
    let (envelope, code) = init(&world, &["--run-by", "@maintainer", "--dry-run"]);
    assert_eq!(code, ExitCode::SUCCESS, "{envelope}");
    assert_eq!(created(&envelope), ["wayloop.toml"]);
    assert!(!project.root().join("wayloop.toml").exists());
}
