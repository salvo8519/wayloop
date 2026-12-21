//! The configuration read by the command line end to end (SPEC-0004 R7, R34 to R36, R39; tasks,
//! T3): the binary runs in a temporary project, with only the variables each test gives.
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

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use wayloop_runtime::test_support::TempProject;

/// What the binary printed: its envelope, its standard error and its exit code.
struct Printed {
    envelope: Value,
    stderr: String,
    code: i32,
}

/// Runs the binary with `args` in `root`, with no variable but the search path and `vars`, and
/// the home folder at `root/home` unless `vars` sets it.
fn wayloop(root: &Path, args: &[&str], vars: &[(&str, &OsStr)]) -> Printed {
    let mut process = Command::new(env!("CARGO_BIN_EXE_wayloop"));
    process.env_clear().current_dir(root).args(args);
    if let Some(path) = std::env::var_os("PATH") {
        process.env("PATH", path);
    }
    process.env("HOME", root.join("home"));
    for (name, value) in vars {
        process.env(name, value);
    }
    let output = process.output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.matches('\n').count(), 1, "{stdout}");
    Printed {
        envelope: serde_json::from_str(&stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
        code: output.status.code().unwrap(),
    }
}

/// The value and the source of `key` in the data of `config show`.
fn value_of(envelope: &Value, key: &str) -> (Value, Value) {
    let entry = envelope["data"]["values"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["key"] == key)
        .unwrap_or_else(|| panic!("{key}: {envelope}"));
    (entry["value"].clone(), entry["source"].clone())
}

#[test]
fn config_show_reports_a_value_of_the_environment_with_its_source() {
    // T3, AC9 end to end, AC31.
    let project = TempProject::new("cli-config-env", &[]);
    let printed = wayloop(
        project.root(),
        &["config", "show"],
        &[("WAYLOOP_LIMITS_ATTEMPTS", OsStr::new("4"))],
    );
    assert_eq!(printed.code, 0, "{}", printed.envelope);
    assert_eq!(
        value_of(&printed.envelope, "limits.attempts"),
        (json!(4), json!("environment"))
    );
    assert_eq!(printed.stderr, "");
}

#[test]
fn only_the_variables_that_start_with_wayloop_reach_the_engine() {
    // T3, R35: the input of `config show` holds the one variable of the configuration, as its
    // hash shows, computed apart with the value left out (R41).
    let project = TempProject::new("cli-config-only", &[]);
    let printed = wayloop(
        project.root(),
        &["config", "show"],
        &[
            ("WAYLOOP_LIMITS_ATTEMPTS", OsStr::new("4")),
            ("LIMITS_ATTEMPTS", OsStr::new("9")),
            ("NOT_WAYLOOP_LIMITS_ATTEMPTS", OsStr::new("9")),
        ],
    );
    // sha256 of {"environment":{"WAYLOOP_LIMITS_ATTEMPTS":""}}, computed with Python.
    assert_eq!(
        printed.envelope["meta"]["input_hash"],
        "3f6be25a5d5f5834d3883191c2b3e2713ec2c0ab7004b201c2471e0671039375"
    );
}

#[test]
fn a_set_flag_is_a_layer_and_one_without_equals_is_a_usage_error() {
    // T3, R39.
    let project = TempProject::new("cli-config-set", &[]);
    let printed = wayloop(
        project.root(),
        &["config", "show", "--set", "limits.attempts=5"],
        &[("WAYLOOP_LIMITS_ATTEMPTS", OsStr::new("4"))],
    );
    assert_eq!(printed.code, 0, "{}", printed.envelope);
    assert_eq!(
        value_of(&printed.envelope, "limits.attempts"),
        (json!(5), json!("flag"))
    );
    for args in [
        &["config", "show", "--set", "limits.attempts"][..],
        &["version", "--set"][..],
        &[
            "config",
            "show",
            "--input",
            "-",
            "--set",
            "limits.attempts=5",
        ][..],
    ] {
        let printed = wayloop(project.root(), args, &[]);
        assert_eq!(printed.code, 2, "{args:?}");
        assert_eq!(printed.envelope["error"]["code"], "usage", "{args:?}");
        assert!(!printed.stderr.is_empty(), "{args:?}");
    }
    // A key given twice is the engine's to refuse, at the key of the second (R39).
    let printed = wayloop(
        project.root(),
        &[
            "version",
            "--set",
            "limits.attempts=5",
            "--set",
            "limits.attempts=6",
        ],
        &[],
    );
    assert_eq!(printed.code, 1);
    assert_eq!(printed.envelope["error"]["reason"], "duplicate");
    assert_eq!(printed.envelope["error"]["pointer"], "/flags/1/key");
}

#[test]
fn a_refused_project_file_refuses_version_and_config_show_returns_its_errors() {
    // T3, R36, Q15 (4): only a refused user file is ignored by `version`, `steps` and
    // `validate`.
    let project = TempProject::new("cli-config-refused", &[("wayloop.toml", b"[limit]\n")]);
    let printed = wayloop(project.root(), &["version"], &[]);
    assert_eq!(printed.code, 1, "{}", printed.envelope);
    assert_eq!(printed.envelope["error"]["code"], "config_schema");
    assert_eq!(
        printed.envelope["error"]["pointer"],
        "/project/document/limit"
    );
    assert_eq!(
        printed.envelope["error"]["source"],
        json!({"file": "wayloop.toml", "line": 1})
    );
    assert!(printed.envelope.get("data").is_none());
    let printed = wayloop(project.root(), &["config", "show"], &[]);
    assert_eq!(printed.code, 1);
    assert_eq!(printed.envelope["error"]["fix"], "limits");
}

#[test]
fn a_project_file_the_parser_refuses_gives_its_reason_and_line() {
    // T3, AC32: a file nested deeper than MAX_NESTING is `syntax`; one larger than
    // MAX_FILE_BYTES is `length` with no line.
    let deep = format!("a = {}{}\n", "[".repeat(100), "]".repeat(100));
    let large = vec![b'#'; (1 << 20) + 1];
    for (text, reason, line) in [
        (deep.as_bytes(), "syntax", Some(1)),
        (&large[..], "length", None),
    ] {
        let project = TempProject::new("cli-config-parse", &[("wayloop.toml", text)]);
        let printed = wayloop(project.root(), &["config", "show"], &[]);
        assert_eq!(printed.code, 1);
        let error = &printed.envelope["error"];
        assert_eq!(error["code"], "config_schema");
        assert_eq!(error["reason"], reason);
        assert_eq!(error["pointer"], "/project");
        let source = match line {
            Some(line) => json!({"file": "wayloop.toml", "line": line}),
            None => json!({"file": "wayloop.toml"}),
        };
        assert_eq!(error["source"], source);
    }
}

#[test]
fn a_date_and_nan_in_the_project_file_are_refused_at_their_pointers() {
    // T3, AC32: values without a JSON form reach the core as foreign values.
    let project = TempProject::new(
        "cli-config-foreign",
        &[(
            "wayloop.toml",
            b"[limits]\nattempts = 2026-12-21\n[budgets]\nsprint = nan\n",
        )],
    );
    let printed = wayloop(project.root(), &["config", "show"], &[]);
    assert_eq!(printed.code, 1);
    let errors: Vec<(Value, Value, Value)> = printed.envelope["error"]["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["reason"].clone(),
                e["pointer"].clone(),
                e["source"]["line"].clone(),
            )
        })
        .collect();
    assert_eq!(
        errors,
        [
            (
                json!("type"),
                json!("/project/document/budgets/sprint"),
                json!(4)
            ),
            (
                json!("type"),
                json!("/project/document/limits/attempts"),
                json!(2)
            ),
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_project_file_that_is_a_link_is_unreadable_with_exit_code_3() {
    // T3, R34, AC32.
    let project = TempProject::new("cli-config-link", &[("real.toml", b"[limits]\n")]);
    std::os::unix::fs::symlink("real.toml", project.root().join("wayloop.toml")).unwrap();
    for args in [&["config", "show"][..], &["version"][..]] {
        let printed = wayloop(project.root(), args, &[]);
        assert_eq!(printed.code, 3, "{args:?}: {}", printed.envelope);
        assert_eq!(printed.envelope["error"]["code"], "input_unreadable");
        assert_eq!(printed.envelope["error"]["reason"], "state");
        assert_eq!(printed.envelope["error"]["pointer"], "/project");
        assert!(
            printed.stderr.contains("wayloop.toml"),
            "{}",
            printed.stderr
        );
    }
}

#[test]
fn the_user_file_is_read_under_xdg_config_home_and_a_refused_one_is_ignored_by_version() {
    // T3, R7, R36: the user file at its place; a refused one is dropped by `version` with one
    // warning, and returned as errors by `config show`.
    let project = TempProject::new(
        "cli-config-user",
        &[
            ("xdg/wayloop/config.toml", b"[channel]\nread_only = true\n"),
            (
                "bad/wayloop/config.toml",
                b"approvers = [\"@a\"]\n[limits]\n",
            ),
        ],
    );
    let xdg = project.root().join("xdg");
    let printed = wayloop(
        project.root(),
        &["config", "show"],
        &[("XDG_CONFIG_HOME", xdg.as_os_str())],
    );
    assert_eq!(
        value_of(&printed.envelope, "channel.read_only"),
        (json!(true), json!("user_file"))
    );
    let bad = project.root().join("bad");
    let vars = [("XDG_CONFIG_HOME", bad.as_os_str())];
    let printed = wayloop(project.root(), &["version"], &vars);
    assert_eq!(printed.code, 0, "{}", printed.envelope);
    assert_eq!(printed.envelope["data"]["name"], "wayloop");
    let warnings = printed.envelope["diagnostics"]["warnings"]
        .as_array()
        .unwrap();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["code"], "user_config_ignored");
    assert_eq!(warnings[0]["found"], 2);
    assert_eq!(printed.stderr, "");
    let printed = wayloop(project.root(), &["config", "show"], &vars);
    assert_eq!(printed.code, 1);
    assert_eq!(printed.envelope["error"]["code"], "config_not_personal");
}

#[test]
fn neither_variable_nor_home_folder_gives_the_warning_user_config_absent() {
    // T3, R36: the user layer is passed as absent with `no_home`.
    let project = TempProject::new("cli-config-no-home", &[]);
    let printed = wayloop(
        project.root(),
        &["version"],
        &[
            ("HOME", OsStr::new("")),
            ("XDG_CONFIG_HOME", OsStr::new("relative")),
        ],
    );
    assert_eq!(printed.code, 0);
    assert_eq!(
        printed.envelope["diagnostics"]["warnings"][0]["code"],
        "user_config_absent"
    );
}

#[cfg(unix)]
#[test]
fn a_variable_of_the_configuration_that_is_not_text_is_refused_by_the_engine() {
    // R35 (#56, decided by the maintainer on 2026-12-21): `input_unreadable`, reason `state`, at
    // /environment, naming the variable and never its value; `config show` reports it the same
    // way.
    use std::os::unix::ffi::OsStrExt as _;
    let project = TempProject::new("cli-config-bytes", &[]);
    let value = OsStr::from_bytes(b"x9secret\xff");
    for args in [&["version"][..], &["config", "show"][..]] {
        let printed = wayloop(project.root(), args, &[("WAYLOOP_PROJECT_NAME", value)]);
        assert_eq!(printed.code, 3, "{args:?}");
        let error = &printed.envelope["error"];
        assert_eq!(error["code"], "input_unreadable");
        assert_eq!(error["reason"], "state");
        assert_eq!(error["pointer"], "/environment");
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("WAYLOOP_PROJECT_NAME"), "{message}");
        assert!(!printed.envelope.to_string().contains("x9secret"));
        assert!(!printed.stderr.contains("x9secret"));
    }
}
