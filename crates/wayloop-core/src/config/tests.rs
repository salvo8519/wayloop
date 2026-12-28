// A test stops at the line that failed.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use serde_json::{Value, json};
use wayloop_schemas::commands::{ConfigSource, ConfigValue};

use super::{Collision, Keys, Layers, Resolution, Schemas, resolve};
use crate::artifacts::locations::{MAX_DOCUMENT_BYTES, VALUE_COST_BYTES};
use crate::{Command, Context};

/// The layers written as JSON, read into their type.
fn layers(value: &Value) -> Layers {
    serde_json::from_value(value.clone()).unwrap()
}

/// The resolution of `value` under the embedded schemas, which must succeed.
fn resolved(value: &Value) -> Resolution {
    let schemas = Schemas::embedded().unwrap();
    resolve(&layers(value), schemas).unwrap_or_else(|r| panic!("{:?}", r.report))
}

/// The value and the source of `key` in `resolution`.
fn entry<'a>(resolution: &'a Resolution, key: &str) -> &'a ConfigValue {
    resolution
        .data
        .values
        .iter()
        .find(|v| v.key == key)
        .unwrap_or_else(|| panic!("{key} has no value"))
}

/// The first error of `value` under `schemas`, written as JSON.
fn refused(value: &Value, schemas: &Schemas) -> Value {
    let refusal = resolve(&layers(value), schemas).unwrap_err();
    serde_json::to_value(&refusal.report).unwrap()
}

#[test]
fn every_key_of_the_project_contract_has_one_variable() {
    // AC33: given the schema of every section, every generated variable name is unique; the
    // root key `approvers` maps to WAYLOOP_APPROVERS and `project.name` to
    // WAYLOOP_PROJECT_NAME (R35).
    let schemas = Schemas::embedded().unwrap();
    let keys = schemas.keys();
    let variables: Vec<&str> = keys.variables().collect();
    for expected in [
        "WAYLOOP_APPROVERS",
        "WAYLOOP_CHANNEL_OUTPUT_BUDGET_TOKENS",
        "WAYLOOP_LIMITS_TURNS_PER_ISSUE",
        "WAYLOOP_PROJECT_NAME",
    ] {
        assert!(variables.contains(&expected), "{expected}");
    }
    assert_eq!(variables.len(), keys.all().len());
    let name = &keys.all()[keys.by_variable("WAYLOOP_PROJECT_NAME").unwrap()];
    assert_eq!((name.name.as_str(), name.text), ("project.name", true));
    let approvers = &keys.all()[keys.by_name("approvers").unwrap()];
    assert_eq!(
        (approvers.section.as_deref(), approvers.text),
        (None, false)
    );
}

#[test]
fn the_generator_refuses_a_root_key_that_starts_with_a_section_and_a_repeated_variable() {
    // AC33: a test schema with a root key `limits_extra` fails, naming the key and the
    // section `limits`; two keys of one variable fail too (R35).
    let integer = json!({"type": "integer"});
    let root = json!({"properties": {
        "limits": {"properties": {"attempts": integer}},
        "limits_extra": integer,
    }});
    let collision = Keys::from_schema(&root).unwrap_err();
    assert_eq!(
        collision,
        Collision::RootKey {
            key: "limits_extra".to_owned(),
            section: "limits".to_owned()
        }
    );
    let text = collision.to_string();
    assert!(
        text.contains("limits_extra") && text.contains("section limits"),
        "{text}"
    );
    let twice = json!({"properties": {
        "a": {"properties": {"b_c": integer}},
        "a_b": {"properties": {"c": integer}},
    }});
    assert!(matches!(
        Keys::from_schema(&twice),
        Err(Collision::Variable { variable, .. }) if variable == "WAYLOOP_A_B_C"
    ));
    assert_eq!(Keys::from_schema(&json!(1)), Err(Collision::NotAnObject));
}

#[test]
fn a_list_key_is_replaced_whole_by_a_higher_layer() {
    // AC34, first clause: lists are never merged (R36).
    let resolution = resolved(&json!({
        "project": {"format": "document", "document": {"approvers": ["@ann", "@bob"]}},
        "environment": {"WAYLOOP_APPROVERS": "[\"@cid\"]"},
    }));
    let approvers = entry(&resolution, "approvers");
    assert_eq!(approvers.value, json!(["@cid"]));
    assert_eq!(approvers.source, ConfigSource::Environment);
}

#[test]
fn each_layer_wins_in_turn_as_the_higher_ones_are_removed() {
    // AC34, second clause: flags, environment, user file, project file, default (R36).
    let document = |n: u64| json!({"format": "document", "document": {"channel": {"output_budget_tokens": n}}});
    let mut all = json!({
        "project": document(1000),
        "user": document(2000),
        "environment": {"WAYLOOP_CHANNEL_OUTPUT_BUDGET_TOKENS": "3000"},
        "flags": [{"key": "channel.output_budget_tokens", "value": "4000"}],
    });
    let expected = [
        ("flags", 4000, ConfigSource::Flag),
        ("environment", 3000, ConfigSource::Environment),
        ("user", 2000, ConfigSource::UserFile),
        ("project", 1000, ConfigSource::ProjectFile),
        (
            "",
            super::DEFAULT_OUTPUT_BUDGET.get(),
            ConfigSource::Default,
        ),
    ];
    for (layer, value, source) in expected {
        let resolution = resolved(&all);
        let budget = entry(&resolution, "channel.output_budget_tokens");
        assert_eq!(
            (&budget.value, budget.source),
            (&json!(value), source),
            "{layer}"
        );
        if let Some(members) = all.as_object_mut() {
            members.remove(layer);
        }
    }
}

/// Schemas of a test whose section `tracker` has the key `token_env`, a secret named by its
/// variable (AC45).
fn schemas_with_a_secret() -> Schemas {
    let project = json!({"type": "object", "additionalProperties": false, "properties": {
        "tracker": {"type": "object", "additionalProperties": false, "properties": {
            "token_env": {"type": "string"}
        }}
    }});
    let user = json!({"type": "object", "additionalProperties": false, "properties": {}});
    Schemas::new(&project, &user).unwrap()
}

#[test]
fn a_secret_shows_the_name_of_its_variable_and_never_one_of_wayloop() {
    // AC31 (the clause on `<name>_env`) and AC45, first clause (R33, R34).
    let schemas = schemas_with_a_secret();
    let with = |name: &str| json!({"project": {"format": "document", "document": {"tracker": {"token_env": name}}}});
    let resolution = resolve(&layers(&with("MY_TOKEN")), &schemas).unwrap();
    assert_eq!(
        resolution.data.values,
        [ConfigValue {
            key: "tracker.token_env".to_owned(),
            value: json!("MY_TOKEN"),
            source: ConfigSource::ProjectFile,
        }]
    );
    let error = refused(&with("WAYLOOP_TOKEN"), &schemas);
    assert_eq!(error["code"], "config_schema");
    assert_eq!(error["reason"], "syntax");
    assert_eq!(error["pointer"], "/project/document/tracker/token_env");
    assert_eq!(error["source"], json!({"file": "wayloop.toml"}));
}

#[test]
fn a_layer_of_text_beyond_the_counted_bytes_of_a_document_is_refused() {
    // AC32, the last clause, and the bound of the flags (R34): each pair counts its two
    // values and their bytes.
    let many = MAX_DOCUMENT_BYTES / (2 * VALUE_COST_BYTES) + 1;
    let variables: serde_json::Map<String, Value> = (0..many)
        .map(|i| (format!("WAYLOOP_X{i}"), json!("")))
        .collect();
    let flags: Vec<Value> = (0..many)
        .map(|i| json!({"key": format!("x{i}"), "value": ""}))
        .collect();
    let schemas = Schemas::embedded().unwrap();
    for (input, at) in [
        (json!({"environment": variables}), "/environment"),
        (json!({"flags": flags}), "/flags"),
    ] {
        let refusal = resolve(&layers(&input), schemas).unwrap_err();
        let error = serde_json::to_value(&refusal.report).unwrap();
        assert_eq!(
            (&error["code"], &error["reason"], &error["pointer"]),
            (&json!("config_schema"), &json!("length"), &json!(at))
        );
        assert_eq!(error["errors"].as_array().map(Vec::len), Some(1));
        assert_eq!(refusal.warnings, []);
    }
}

#[test]
fn the_warning_of_an_absent_user_file_names_the_missing_variables() {
    // R36: the message names the missing variable.
    let resolution = resolved(&json!({"user": {"format": "absent", "reason": "no_home"}}));
    let message = resolution.warnings[0].message();
    for variable in ["XDG_CONFIG_HOME", "HOME", "APPDATA"] {
        assert!(message.contains(variable), "{message}");
    }
}

#[test]
fn the_input_hash_of_config_show_never_depends_on_the_value_of_a_variable() {
    // AC43 (R41), and the value of a variable appears nowhere in the envelope (AC33).
    let run = |environment: Value| {
        let input = json!({"environment": environment});
        let envelope =
            crate::test_support::run_value(Command::ConfigShow, &input, Context::default());
        crate::envelope_json(&envelope).unwrap()
    };
    let hash = |text: &str| {
        let written: Value = serde_json::from_str(text).unwrap();
        written["meta"]["input_hash"].clone()
    };
    let four = run(json!({"WAYLOOP_LIMITS_ATTEMPTS": "4"}));
    let seven = run(json!({"WAYLOOP_LIMITS_ATTEMPTS": "7"}));
    let other = run(json!({"WAYLOOP_LIMITS_SAME_FAILURE": "4"}));
    assert_eq!(hash(&four), hash(&seven));
    assert_ne!(hash(&four), hash(&other));
    // The assertions print no envelope: a failure must not write the value it checks for.
    let unknown = run(json!({"WAYLOOP_LIMITS_TURNZ_PER_ISSUE": "x9value"}));
    assert!(!unknown.contains("x9value"));
    assert!(unknown.contains("config_variable_unknown"));
    // Another command hashes its input as given.
    let given = json!({"environment": {"A": "b"}});
    let unchanged = crate::command::hashed(Command::Version, &given);
    assert_eq!(unchanged.as_ref(), &given);
}

#[test]
fn a_budget_of_the_ledger_is_compared_with_the_default_it_depends_on() {
    // SPEC-0003 R37, as `genesis` compares them: the session budget is at least the default
    // hand-over budget plus 256.
    let schemas = Schemas::embedded().unwrap();
    let input = json!({"project": {"format": "document",
        "document": {"ledger_budgets": {"session": 300}}}});
    let error = refused(&input, schemas);
    assert_eq!(error["code"], "limit_range");
    assert_eq!(error["pointer"], "/project/document/ledger_budgets/session");
    assert_eq!(error["found"], 300);
}

#[test]
fn an_error_of_a_variable_or_a_flag_never_quotes_its_value() {
    // Review of #56, B2 (R21, R35): the error moved to the variable or the flag has a fixed
    // message, keeps `expected` and gives no `found`.
    let schemas = Schemas::embedded().unwrap();
    let cases = [
        (
            json!({"environment": {"WAYLOOP_CHANNEL_OUTPUT_BUDGET_TOKENS": "-77123"}}),
            "77123",
        ),
        (
            json!({"flags": [{"key": "policy.areas", "value": "[{\"x9secret\": 1}]"}]}),
            "x9secret",
        ),
        (
            json!({"environment": {"WAYLOOP_POLICY_AUTONOMY_PROFILE": "x9secret"}}),
            "x9secret",
        ),
    ];
    for (input, value) in &cases {
        let error = refused(input, schemas);
        let text = error.to_string();
        assert!(!text.contains(value), "{text}");
        assert!(error.get("found").is_none(), "{text}");
    }
    // `expected` is kept: the accepted values are not the value given.
    let (input, _) = &cases[2];
    let error = refused(input, schemas);
    assert_eq!(error["reason"], "enum");
    assert!(
        error["expected"].as_array().is_some_and(|e| !e.is_empty()),
        "{error}"
    );
}

#[test]
fn an_absolute_minimum_is_checked_on_every_layer_and_a_relative_one_on_the_value_in_force() {
    // Decided by the maintainer on 2026-12-20 (#56): one reviewed file gives the same result on
    // every machine, so a value below its absolute minimum is refused in any layer, even when a
    // higher layer replaces it; the minimums of the ledger budgets that depend on another budget
    // are checked on the values in force.
    let schemas = Schemas::embedded().unwrap();
    let overridden = json!({
        "project": {"format": "document", "document": {"limits": {"attempts": 0}}},
        "environment": {"WAYLOOP_LIMITS_ATTEMPTS": "4"},
    });
    let error = refused(&overridden, schemas);
    assert_eq!(error["code"], "limit_range");
    assert_eq!(error["pointer"], "/project/document/limits/attempts");
    let relative = json!({
        "project": {"format": "document",
            "document": {"ledger_budgets": {"handover": 1000, "session": 300}}},
        "environment": {"WAYLOOP_LEDGER_BUDGETS_SESSION": "1100"},
    });
    let error = refused(&relative, schemas);
    assert_eq!(error["code"], "limit_range");
    assert_eq!(
        error["pointer"],
        "/environment/WAYLOOP_LEDGER_BUDGETS_SESSION"
    );
    assert_eq!(error["errors"].as_array().map(Vec::len), Some(1), "{error}");
    let in_force = json!({
        "project": {"format": "document",
            "document": {"ledger_budgets": {"handover": 1000, "session": 300}}},
        "environment": {"WAYLOOP_LEDGER_BUDGETS_SESSION": "5000"},
    });
    let resolution = resolved(&in_force);
    assert_eq!(
        entry(&resolution, "ledger_budgets.session").value,
        json!(5000)
    );
    let budget = json!({"flags": [{"key": "channel.output_budget_tokens", "value": "100"}],
        "project": {"format": "document", "document": {"channel": {"output_budget_tokens": 10}}}});
    let error = refused(&budget, schemas);
    let pointers: Vec<&str> = error["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["pointer"].as_str().unwrap())
        .collect();
    assert_eq!(
        pointers,
        [
            "/project/document/channel/output_budget_tokens",
            "/flags/0/value"
        ]
    );
}

#[test]
fn the_rules_of_an_entry_count_only_the_errors_of_that_entry() {
    // Review of #56, S3: errors counted beyond the report for the project file do not stop the
    // checks of the user file, whose error is counted too.
    let unknown: serde_json::Map<String, Value> =
        (0..120).map(|i| (format!("x{i}"), json!(1))).collect();
    let input = json!({
        "project": {"format": "document", "document": unknown},
        "user": {"format": "document", "document": {"channelz": {}}},
    });
    let error = refused(&input, Schemas::embedded().unwrap());
    let kept = error["errors"].as_array().map_or(0, Vec::len);
    assert_eq!(kept, wayloop_schemas::contract::rules::REPORT_ERRORS_MAX);
    assert_eq!(error["errors_omitted"], json!(121 - kept));
}

#[test]
fn config_show_lists_the_policy_defaults_that_genesis_applies() {
    // Review of #56, S5: one source of the defaults of the policy, read by `genesis` and by
    // `config show`; the defaults `genesis` lists in `meta.defaults_applied` are the values
    // `config show` lists with the source `default`. `policy.scopes` is listed too, with the
    // default that `wayloop validate` applies, although `genesis` records no scope (#540,
    // decided by the maintainer on 2026-12-27).
    use crate::state::config::{ENABLED_AUTONOMY_PROFILES, PolicyDefaults};
    let resolution = resolved(&json!({}));
    for (member, value) in PolicyDefaults::of(ENABLED_AUTONOMY_PROFILES).members() {
        let listed = entry(&resolution, &format!("policy.{member}"));
        assert_eq!(
            (&listed.value, listed.source),
            (&value, ConfigSource::Default)
        );
    }
    let mut scopes = crate::policy::SCOPES.to_vec();
    scopes.sort_unstable();
    assert_eq!(entry(&resolution, "policy.scopes").value, json!(scopes));
    assert!(resolution.data.unset.contains(&"policy.areas".to_owned()));
}

#[test]
fn the_schemas_of_the_configuration_are_loaded_once_and_shared() {
    // T3 (review of #56): the index of keys is built once for the process.
    let first = Schemas::embedded().unwrap();
    let second = Schemas::embedded().unwrap();
    assert!(core::ptr::eq(first, second));
}

#[test]
fn a_refused_user_file_is_ignored_with_one_warning_that_counts_every_error() {
    // R36: one warning per file, never one per error; `found` counts the errors beyond the
    // report too, the reason is that of the first, and no value is quoted.
    use wayloop_schemas::contract::rules::REPORT_ERRORS_MAX;
    let many = REPORT_ERRORS_MAX + 5;
    let channel: serde_json::Map<String, Value> = (0..many)
        .map(|i| (format!("x9key{i:04}"), json!("x9value")))
        .collect();
    let user = json!({"user": {"format": "document", "document": {"channel": channel}}});
    let warnings = super::checked(&layers(&user), true).unwrap().warnings;
    let [warning] = warnings.as_slice() else {
        panic!("{warnings:?}");
    };
    let written = serde_json::to_value(warning).unwrap();
    assert_eq!(written["code"], "user_config_ignored");
    assert_eq!(written["reason"], "unknown_field");
    assert_eq!(written["pointer"], "/user");
    assert_eq!(written["found"], many);
    assert!(!written.to_string().contains("x9value"));
    // A command that does not ignore it is refused for its errors.
    let refusal = super::checked(&layers(&user), false).unwrap_err();
    assert_eq!(refusal.report.first().code(), &super::CONFIG_SCHEMA);
}

#[test]
fn every_command_but_three_is_refused_for_a_refused_user_file() {
    // R36, Q21: `version`, `steps` and `validate` only.
    let ignoring: Vec<Command> = Command::ALL
        .into_iter()
        .filter(|c| c.ignores_refused_user_file())
        .collect();
    assert_eq!(
        ignoring.as_slice(),
        [Command::Steps, Command::Validate, Command::Version]
    );
}

#[test]
fn a_refused_version_stops_before_the_configuration() {
    // R40: the errors of class 1 stop the command; class 2 does not run.
    let refused = layers(&json!({"project": {"format": "unopened"}}));
    let nine = core::num::NonZeroU32::new(9).unwrap();
    let context = Context::default().with_command_version(nine);
    let envelope = crate::run(
        Command::Version,
        crate::Input::Value(&json!({})),
        &context,
        &refused,
    );
    let written = serde_json::to_value(&envelope).unwrap();
    assert_eq!(written["error"]["code"], "command_input");
    assert_eq!(written["error"]["reason"], "enum");
    assert_eq!(written["error"]["errors"].as_array().unwrap().len(), 1);
    // With the version it runs, the unopened file stops the command with exit code 3, before
    // its input, which is not read: the hash of no bytes.
    let envelope = crate::run(
        Command::Version,
        crate::Input::Text(b"{"),
        &Context::default(),
        &refused,
    );
    let written = serde_json::to_value(&envelope).unwrap();
    assert_eq!(envelope.exit_code().code(), 3);
    assert_eq!(written["error"]["code"], "input_unreadable");
    assert_eq!(
        written["meta"]["input_hash"],
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

/// The errors of `value` under the embedded schemas, written as JSON.
fn errors_of(value: &Value) -> Vec<Value> {
    let refused = refused(value, Schemas::embedded().unwrap());
    refused["errors"].as_array().unwrap().clone()
}

#[test]
fn a_project_file_never_absent_lists_every_format_it_may_have() {
    // Review of #56, B2: `unopened` is a format of the project file too.
    let errors = errors_of(&json!({"project": {"format": "absent", "reason": "no_home"}}));
    let format = errors
        .iter()
        .find(|e| e["pointer"] == "/project/format")
        .unwrap();
    assert_eq!(
        format["expected"],
        json!(["document", "unreadable", "unopened"])
    );
}

#[test]
fn an_unopened_file_is_refused_with_a_message_of_its_own() {
    // Review of #56, S3: only the project file can be a link that is not followed.
    let errors = errors_of(&json!({
        "project": {"format": "unopened"},
        "user": {"format": "unopened"}
    }));
    let message = |pointer: &str| {
        let error = errors.iter().find(|e| e["pointer"] == pointer).unwrap();
        assert_eq!(
            (&error["code"], &error["reason"]),
            (&json!("input_unreadable"), &json!("state"))
        );
        error["message"].as_str().unwrap().to_owned()
    };
    assert!(message("/project").contains("wayloop.toml"));
    let user = message("/user");
    assert!(
        !user.contains("wayloop.toml") && !user.contains("symbolic link"),
        "{user}"
    );
}

#[test]
fn a_file_that_did_not_parse_reports_what_the_parser_found() {
    // Review of #56, S4: the message of the parser, quoted within the bound of a quote, with its
    // line; a file holds no secret (R34).
    let errors = errors_of(&json!({"project": {
        "format": "unreadable",
        "error": {"line": 3, "message": "the file is not valid TOML: expected `=`"}
    }}));
    let message = errors[0]["message"].as_str().unwrap();
    assert!(message.contains("expected `=`"), "{message}");
    assert!(!message.contains("nesting"), "{message}");
    assert_eq!(errors[0]["source"]["line"], 3);
    let long = "x".repeat(10_000);
    let errors = errors_of(&json!({"user": {
        "format": "unreadable",
        "error": {"line": 1, "message": long}
    }}));
    assert!(errors[0]["message"].as_str().unwrap().len() < 1_000);
}

#[test]
fn the_warning_of_no_home_says_that_no_home_folder_holds_an_absolute_path() {
    // Q3 and review of #56, S5 (decided by the maintainer on 2026-12-21).
    let resolution = resolved(&json!({"user": {"format": "absent", "reason": "no_home"}}));
    let message = resolution.warnings[0].message();
    assert!(
        message.contains("no home folder holds an absolute path"),
        "{message}"
    );
}

#[test]
fn a_value_without_a_json_form_in_a_list_gives_one_error() {
    // Q4 and review of #56, S2 (decided by the maintainer on 2026-12-21): the null the runtime
    // writes in its place is not reported a second time by the schema.
    let errors = errors_of(&json!({"project": {
        "format": "document",
        "document": {"policy": {"required_checks": ["build", null]}},
        "foreign_values": [{"pointer": "/policy/required_checks/1", "toml_type": "float"}]
    }}));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(
        errors[0]["pointer"],
        "/project/document/policy/required_checks/1"
    );
    assert_eq!(errors[0]["reason"], "type");
}

#[test]
fn an_error_on_a_value_in_force_points_where_its_layer_gives_it() {
    // #540, decided by the maintainer on 2026-12-28: an error that a command finds on a value of
    // the effective configuration, written from the root of a document of the configuration,
    // points where the value is given, as the errors of the layers do: under the entry of its
    // file with the line of the project file, or at the text of its flag or variable, without
    // `pointers`, `found` and `fix`; a key that only its default fills keeps the error as it is.
    use crate::{Error, Pointer, Reason};
    let resolution = resolved(&json!({
        "project": {"format": "document",
            "document": {"policy": {"scopes": ["api", "api"]}},
            "lines": {"/policy/scopes": 2, "/policy/scopes/1": 3}},
        "flags": [{"key": "policy.areas", "value": "[]"}]
    }));
    let error = |at: &str| {
        Error::new(
            crate::Code::new("policy_entry_duplicate"),
            "A repeated entry.",
            Pointer::parse(at).unwrap(),
            Reason::Duplicate,
        )
        .with_pointers([Pointer::parse("/policy/scopes/0").unwrap()])
        .with_fix("x")
    };
    let written = |e: Error| serde_json::to_value(e).unwrap();
    let file = written(resolution.places.placed(error("/policy/scopes/1")));
    assert_eq!(file["pointer"], "/project/document/policy/scopes/1");
    assert_eq!(
        file["pointers"],
        json!(["/project/document/policy/scopes/0"])
    );
    assert_eq!(file["source"], json!({"file": "wayloop.toml", "line": 3}));
    let flag = written(resolution.places.placed(error("/policy/areas/0")));
    assert_eq!(flag["pointer"], "/flags/0/value");
    for member in ["pointers", "fix", "found", "source"] {
        assert!(flag.get(member).is_none(), "{member}: {flag}");
    }
    let default = written(resolution.places.placed(error("/policy/types")));
    assert_eq!(default["pointer"], "/policy/types");
    assert_eq!(default["pointers"], json!(["/policy/scopes/0"]));
}
