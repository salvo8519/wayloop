//! The tests of `init` in the core (SPEC-0001 T20, Tests first; #5): the structure, the plan of
//! a run (Q1 of the plan of SPEC-0001; a second run; a ledger that exists, #5, decided by the
//! maintainer on 2026-12-22) and the command at the entry point (SPEC-0004 AC5, AC23, AC24 and
//! AC34 for `init`; SPEC-0002 AC53 and AC62 through the layers). Expected values come from the
//! specifications.

use serde_json::{Value, json};
use wayloop_schemas::commands::{FoundFile, InitInput, LedgerFound};
use wayloop_schemas::config::Configuration;
use wayloop_schemas::hash::Sha256;
use wayloop_schemas::value::ProjectPath;

use super::{INIT_CONFLICT, plan, structure};
use crate::artifacts::locations;
use crate::config::Layers;
use crate::state::config::tests::{run_by, valid};
use crate::{Command, Context, Envelope, Input};

/// The paths of the structure, in the order of creation (plan of SPEC-0001, Project structure).
const PATHS: [&str; 7] = [
    "plan/briefs/README.md",
    "plan/council/README.md",
    "plan/items/README.md",
    "specs/constitution.md",
    "specs/_templates/spec.md",
    "specs/_templates/plan.md",
    "specs/_templates/tasks.md",
];

/// The genesis events of a new ledger (SPEC-0002 R53, AC53).
const GENESIS: [&str; 3] = ["ledger_created", "limits_set", "policy_set"];

/// The input of `init` with the files `found` and the ledger `ledger`.
fn input_with(found: Vec<FoundFile>, ledger: LedgerFound) -> InitInput {
    InitInput {
        run_by: run_by(),
        ledger_id: serde_json::from_value(json!("5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54")).unwrap(),
        at: serde_json::from_value(json!("2027-01-15T09:00:00Z")).unwrap(),
        ledger,
        found: (!found.is_empty()).then_some(found),
        root_name: None,
    }
}

/// Every file of the structure, found with its own content.
fn all_found() -> Vec<FoundFile> {
    structure()
        .iter()
        .map(|f| FoundFile {
            path: f.path.clone(),
            sha256: Some(f.sha256.clone()),
        })
        .collect()
}

fn found(path: &str, sha256: Option<Sha256>) -> FoundFile {
    FoundFile {
        path: ProjectPath::new(path),
        sha256,
    }
}

/// The changes of `data` as `(target, action, path or kind)`.
fn changes(data: &Value) -> Vec<(String, String, String)> {
    data["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let named = c.get("path").or_else(|| c.get("kind")).unwrap();
            (
                c["target"].as_str().unwrap().to_owned(),
                c["action"].as_str().unwrap().to_owned(),
                named.as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// The changes of a run on an empty project: every file, then the genesis events.
fn every_change() -> Vec<(String, String, String)> {
    let files = PATHS.map(|p| ("file".to_owned(), "create".to_owned(), p.to_owned()));
    let events = GENESIS.map(|k| ("ledger".to_owned(), "append".to_owned(), k.to_owned()));
    files.into_iter().chain(events).collect()
}

/// The layers with the project file `document`, the configuration of `wayloop.toml`.
fn project(document: &Value) -> Layers {
    serde_json::from_value(json!({"project": {"format": "document", "document": document}}))
        .unwrap()
}

/// The document of `wayloop.toml` that `valid` gives.
fn valid_document() -> Value {
    json!(valid())
}

/// The context of a person at an interactive terminal, the only channel of `init`.
fn person() -> Context {
    Context::default().with_person_terminal(true)
}

/// The envelope of `init` on `input` with `context` and `layers`, as written, and its exit code.
fn init(input: &Value, context: Context, layers: &Layers) -> (Value, u8) {
    let envelope: Envelope<Value> =
        crate::run(Command::Init, Input::Value(input), &context, layers);
    let code = envelope.exit_code().code();
    (serde_json::to_value(&envelope).unwrap(), code)
}

/// The canonical input of an empty project with no ledger.
fn empty_input() -> Value {
    json!(input_with(Vec::new(), LedgerFound::Absent))
}

#[test]
fn the_structure_is_the_folders_of_the_plan_and_the_templates_of_a_specification() {
    let paths: Vec<&str> = structure().iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, PATHS);
    for file in structure() {
        assert_ne!(file.content.len(), 0, "{}", file.path.as_str());
        assert!(file.content.ends_with('\n'), "{}", file.path.as_str());
    }
}

#[test]
fn no_file_of_the_structure_is_an_artifact_so_an_empty_project_validates() {
    // #5: an empty repository after `wayloop init` passes `wayloop validate`, since validate
    // reads no file of the structure as an artifact.
    let discovered = locations::discovered(PATHS.map(String::from)).unwrap();
    assert_eq!(discovered.len(), 0, "{discovered:?}");
    for path in PATHS {
        assert!(!locations::is_stored(path), "{path}");
    }
}

#[test]
fn on_an_empty_project_every_file_is_created_then_the_genesis_events() {
    let planned = plan(&input_with(Vec::new(), LedgerFound::Absent), Some(&valid())).unwrap();
    let data = json!({"changes": planned.changes()});
    assert_eq!(changes(&data), every_change());
    assert_eq!(planned.genesis.len(), 3);
    assert!(!planned.ledger_exists);
    assert_eq!(planned.conflicts.len(), 0);
    assert_ne!(planned.defaults_applied.len(), 0);
}

#[test]
fn a_second_run_changes_nothing() {
    // T20: the structure is identical and the ledger exists, so nothing is created, nothing is
    // recorded and no default is applied (#5, decided by the maintainer on 2026-12-22).
    let planned = plan(
        &input_with(all_found(), LedgerFound::Present),
        Some(&valid()),
    )
    .unwrap();
    assert_eq!(planned.changes().len(), 0);
    assert_eq!(planned.genesis.len(), 0);
    assert_eq!(planned.defaults_applied.len(), 0);
    assert!(planned.ledger_exists);
}

#[test]
fn a_file_with_other_content_is_kept_and_reported_and_the_rest_is_created() {
    // Q1 of the plan of SPEC-0001: exit code 0, the file kept, a warning `init_conflict`.
    let other = Sha256::from_digest(&crate::sha256::sha256(b"other"));
    let kept = vec![
        found("specs/constitution.md", Some(other)),
        found("plan/items/README.md", None),
    ];
    let input = input_with(kept, LedgerFound::Absent);
    let planned = plan(&input, Some(&valid())).unwrap();
    // In the order of the structure, by their index in `found`.
    assert_eq!(planned.conflicts, [1, 0]);
    let created: Vec<&str> = planned.create.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        created,
        [
            "plan/briefs/README.md",
            "plan/council/README.md",
            "specs/_templates/spec.md",
            "specs/_templates/plan.md",
            "specs/_templates/tasks.md",
        ]
    );
    let (written, code) = init(&json!(input), person(), &project(&valid_document()));
    assert_eq!(code, 0, "{written}");
    let warnings = written["diagnostics"]["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 2);
    assert_eq!(warnings[0]["code"], json!(INIT_CONFLICT));
    assert_eq!(warnings[0]["reason"], "conflict");
    assert_eq!(warnings[0]["pointer"], "/found/1");
    assert_eq!(warnings[1]["pointer"], "/found/0");
}

#[test]
fn a_found_path_outside_the_structure_or_given_twice_is_refused() {
    let input = json!(input_with(
        vec![
            found("plan/other/README.md", None),
            found("specs/constitution.md", None),
            found("specs/constitution.md", None),
        ],
        LedgerFound::Absent
    ));
    let (written, code) = init(&input, person(), &project(&valid_document()));
    assert_eq!(code, 1);
    let errors = written["error"]["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 2, "{written}");
    assert_eq!(errors[0]["code"], "command_input");
    assert_eq!(errors[0]["reason"], "enum");
    assert_eq!(errors[0]["pointer"], "/found/0/path");
    assert_eq!(errors[0]["expected"], json!(PATHS));
    assert_eq!(errors[1]["reason"], "duplicate");
    assert_eq!(errors[1]["pointer"], "/found/2/path");
    assert_eq!(errors[1]["pointers"], json!(["/found/1/path"]));
}

#[test]
fn init_on_an_empty_project_lists_its_changes_and_the_defaults_of_genesis() {
    // SPEC-0002 AC53 through the command: every limit not given is listed with its pointer in
    // the configuration and the reason `engine_default`.
    let (written, code) = init(&empty_input(), person(), &project(&valid_document()));
    assert_eq!(code, 0, "{written}");
    assert_eq!(changes(&written["data"]), every_change());
    assert_eq!(written["data"]["ledger_exists"], false);
    let defaults: Vec<&str> = written["meta"]["defaults_applied"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["pointer"].as_str().unwrap())
        .collect();
    assert_eq!(
        defaults.first(),
        Some(&""),
        "the version of the command first"
    );
    assert!(defaults.contains(&"/limits/checks_wait_minutes"));
    assert!(defaults.contains(&"/policy/autonomy_profile"));
}

#[test]
fn init_with_a_ledger_that_exists_succeeds_with_nothing_changed() {
    // #5, decided by the maintainer on 2026-12-22: option (b).
    let input = json!(input_with(Vec::new(), LedgerFound::Present));
    let (written, code) = init(&input, person(), &project(&valid_document()));
    assert_eq!(code, 0, "{written}");
    assert_eq!(written["data"]["ledger_exists"], true);
    let kinds: Vec<String> = changes(&written["data"]).into_iter().map(|c| c.0).collect();
    assert_eq!(kinds, ["file"; 7], "the files are still created");
    let defaults = written["meta"]["defaults_applied"].as_array().unwrap();
    assert_eq!(
        defaults.len(),
        1,
        "only the version of the command: {defaults:?}"
    );
}

#[test]
fn init_refuses_a_configuration_that_genesis_refuses_and_lists_no_change() {
    // SPEC-0002 AC53 and AC108: no budget, no verify check; the configuration is checked whether
    // a ledger exists or not.
    let mut document = valid_document();
    document.as_object_mut().unwrap().remove("budgets");
    for ledger in [LedgerFound::Absent, LedgerFound::Present] {
        let input = json!(input_with(Vec::new(), ledger));
        let (written, code) = init(&input, person(), &project(&document));
        assert_eq!(code, 1, "{written}");
        assert_eq!(written["error"]["code"], "budget_missing");
        assert!(written.get("data").is_none());
    }
    // A project file that gives nothing, such as the guide before it is filled.
    let (written, code) = init(&empty_input(), person(), &project(&json!({})));
    assert_eq!(code, 1);
    let codes: Vec<&str> = written["error"]["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"budget_missing"), "{codes:?}");
    assert!(codes.contains(&"verify_checks_empty"), "{codes:?}");
    assert!(codes.contains(&"approvers_empty"), "{codes:?}");
    assert!(codes.contains(&"project_name_invalid"), "{codes:?}");
}

#[test]
fn a_limit_below_its_minimum_is_refused_with_limit_range_at_the_pointer_of_config_show() {
    // SPEC-0002 AC53 (`checks_wait_minutes` 0) and AC62 (a limit or a budget below its
    // minimum), SPEC-0004 AC34: the same pointer from `config show` and from `init`.
    for (section, key) in [
        ("limits", "checks_wait_minutes"),
        ("limits", "attempts"),
        ("limits", "lease_minutes"),
        ("budgets", "sprint"),
    ] {
        let mut document = valid_document();
        document[section] = json!({key: 0});
        if section == "limits" {
            document["budgets"] = valid_document()["budgets"].clone();
        }
        let layers = project(&document);
        let (written, code) = init(&empty_input(), person(), &layers);
        assert_eq!(code, 1, "{written}");
        assert_eq!(written["error"]["code"], "limit_range", "{key}");
        let pointer = format!("/project/document/{section}/{key}");
        assert_eq!(written["error"]["pointer"], pointer.as_str());
        let shown = crate::run(
            Command::ConfigShow,
            Input::Value(&json!(layers)),
            &Context::default(),
            &Layers::default(),
        );
        let shown = serde_json::to_value(&shown).unwrap();
        assert_eq!(shown["error"]["code"], "limit_range", "{key}");
        assert_eq!(shown["error"]["pointer"], pointer.as_str());
    }
    let mut document = valid_document();
    document["limits"] = json!({"executor_retries": 0});
    let (written, code) = init(&empty_input(), person(), &project(&document));
    assert_eq!(code, 0, "retries of zero pass: {written}");
}

#[test]
fn ac23_init_in_read_only_mode_is_refused_and_lists_nothing() {
    let context = person().with_read_only(true);
    let (written, code) = init(&empty_input(), context, &project(&valid_document()));
    assert_eq!(code, 1);
    assert_eq!(written["error"]["code"], "read_only");
    assert_eq!(written["error"]["reason"], "state");
    assert_eq!(written["error"]["pointer"], "");
    assert!(written.get("data").is_none());
    let nine = core::num::NonZeroU32::new(9).unwrap();
    let (written, _) = init(
        &empty_input(),
        context.with_command_version(nine),
        &Layers::default(),
    );
    let errors = written["error"]["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["reason"], "enum");
}

#[test]
fn init_through_a_channel_that_is_not_a_person_is_refused_with_person_only() {
    let (written, code) = init(
        &empty_input(),
        Context::default(),
        &project(&valid_document()),
    );
    assert_eq!(code, 1);
    assert_eq!(written["error"]["code"], "person_only");
}

#[test]
fn ac24_a_dry_run_of_init_lists_every_change_in_order() {
    let context = person().with_dry_run(true);
    let (written, code) = init(&empty_input(), context, &project(&valid_document()));
    assert_eq!(code, 0);
    assert_eq!(written["meta"]["dry_run"], true);
    assert_eq!(changes(&written["data"]), every_change());
}

#[test]
fn the_configuration_given_to_genesis_leaves_out_the_defaults() {
    // Plan of SPEC-0004, D7: `init` passes the one type of the configuration to `genesis`, with
    // only the keys a layer gives, so that `genesis` lists every default it applies.
    let layers = project(&json!({"limits": {"attempts": 5}, "approvers": ["@a"]}));
    let checked = crate::config::checked(&layers, false).unwrap();
    let given: Configuration = crate::config::given(&checked.effective.data).unwrap();
    assert_eq!(
        json!(given),
        json!({"approvers": ["@a"], "limits": {"attempts": 5}})
    );
}

#[test]
fn a_ledger_identifier_is_a_uuid_of_version_4() {
    // RFC 9562, section 5.4: version 4 in the high nibble of byte 6, variant 0b10 in the two high
    // bits of byte 8.
    let id = super::ledger_id([0xff; 16]);
    assert_eq!(id.as_str(), "ffffffff-ffff-4fff-bfff-ffffffffffff");
    let id = super::ledger_id([0; 16]);
    assert_eq!(id.as_str(), "00000000-0000-4000-8000-000000000000");
    let read: wayloop_schemas::value::LedgerId =
        serde_json::from_value(json!(super::ledger_id([0x5a; 16]))).unwrap();
    assert!(crate::schema::format::accepts(
        wayloop_schemas::Format::Uuid,
        read.as_str()
    ));
}

#[test]
fn a_run_not_applied_keeps_the_meta_and_the_warnings_and_reports_the_code_of_its_failure() {
    let kept = vec![found("specs/constitution.md", None)];
    let input = json!(input_with(kept, LedgerFound::Absent));
    let envelope = crate::run(
        Command::Init,
        Input::Value(&input),
        &person(),
        &project(&valid_document()),
    );
    let report = crate::ErrorReport::single(crate::ledger::storage_failed(
        "create",
        "ledger/00000000.jsonl",
        "no space left on device",
    ));
    let failed = crate::not_applied(&envelope, report);
    assert_eq!(failed.exit_code().code(), 3);
    assert_eq!(failed.meta(), envelope.meta());
    assert_eq!(failed.diagnostics(), envelope.diagnostics());
    let written = serde_json::to_value(&failed).unwrap();
    assert_eq!(written["error"]["code"], "storage_failed");
    assert!(written.get("data").is_none());
    // A code of a broken ledger is reported with its own code.
    let broken = crate::Error::new(
        crate::ledger::LEDGER_FORMAT_UNKNOWN,
        "unknown",
        crate::Pointer::root(),
        crate::Reason::Enum,
    );
    let failed = crate::not_applied(&envelope, crate::ErrorReport::single(broken));
    let written = serde_json::to_value(&failed).unwrap();
    assert_eq!(written["error"]["code"], "ledger_format_unknown");
}

#[test]
fn an_input_that_contradicts_the_disk_is_refused_before_anything_is_written() {
    // T20-Q7 (#5, decided by the maintainer on 2026-12-22): with `--input`, an input whose
    // `ledger` or `found` differs from what the runtime finds is refused with `command_input`,
    // the reason `conflict`, one error per member at most.
    let disk = all_found();
    let agreeing = input_with(all_found(), LedgerFound::Present);
    assert_eq!(
        super::disagreement(&agreeing, LedgerFound::Present, &disk),
        None
    );
    let ledger = input_with(all_found(), LedgerFound::Absent);
    let report = super::disagreement(&ledger, LedgerFound::Present, &disk).unwrap();
    let written = json!(report);
    assert_eq!(written["errors"].as_array().unwrap().len(), 1);
    assert_eq!(written["errors"][0]["code"], "command_input");
    assert_eq!(written["errors"][0]["reason"], "conflict");
    assert_eq!(written["errors"][0]["pointer"], "/ledger");
    let mut fewer = all_found();
    fewer.pop();
    let files = input_with(fewer, LedgerFound::Absent);
    let report = super::disagreement(&files, LedgerFound::Present, &disk).unwrap();
    let pointers: Vec<Value> = json!(report)["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["pointer"].clone())
        .collect();
    assert_eq!(pointers, [json!("/ledger"), json!("/found")]);
    // The same files in another order agree.
    let mut reversed = all_found();
    reversed.reverse();
    let reordered = input_with(reversed, LedgerFound::Present);
    assert_eq!(
        super::disagreement(&reordered, LedgerFound::Present, &disk),
        None
    );
}

/// The keys of the guide left to fill when the name is deduced, in byte order.
const TO_FILL: [&str; 6] = [
    "budgets.council",
    "budgets.issue",
    "budgets.milestone",
    "budgets.planning",
    "budgets.sprint",
    "policy.verify_checks",
];

#[test]
fn without_a_project_file_init_writes_the_guide_alone() {
    // Q1 (#5, decided by the maintainer on 2026-12-22): no other file, no ledger, the keys to
    // fill in the data, exit code 0.
    let mut input = input_with(Vec::new(), LedgerFound::Absent);
    input.root_name = Some("My Demo".to_owned());
    let (written, code) = init(&json!(input), person(), &Layers::default());
    assert_eq!(code, 0, "{written}");
    assert_eq!(
        changes(&written["data"]),
        [(
            "file".to_owned(),
            "create".to_owned(),
            "wayloop.toml".to_owned()
        )]
    );
    assert_eq!(written["data"]["to_fill"], json!(TO_FILL));
    assert_eq!(written["data"]["ledger_exists"], false);
    let defaults = written["meta"]["defaults_applied"].as_array().unwrap();
    assert_eq!(defaults.len(), 1, "only the version of the command");
    // A run with a project file has no member to_fill.
    let (written, _) = init(&empty_input(), person(), &project(&valid_document()));
    assert!(written["data"].get("to_fill").is_none());
}

#[test]
fn the_guide_deduces_the_approver_and_the_name_and_never_a_budget() {
    let mut input = input_with(Vec::new(), LedgerFound::Absent);
    input.root_name = Some("My Demo".to_owned());
    let guide = super::guide(&input).unwrap();
    assert_eq!(guide.path.as_str(), "wayloop.toml");
    assert!(
        guide.content.contains("approvers = [\"@salvo8519\"]"),
        "{}",
        guide.content
    );
    assert!(
        guide.content.contains("\nname = \"my-demo\"\n"),
        "{}",
        guide.content
    );
    for budget in ["council", "planning", "sprint", "milestone", "issue"] {
        assert!(
            guide.content.contains(&format!("\n# {budget} =")),
            "{budget}"
        );
    }
    assert!(
        !guide.content.contains('{'),
        "every placeholder is filled: {}",
        guide.content
    );
    // The numbers come from their constants, written once.
    let words = format!("one to {} words", crate::naming::branch::SLUG_MAX_WORDS);
    assert!(guide.content.contains(&words), "{}", guide.content);
    let least = format!("whole number from {}.", crate::state::config::BUDGET_MIN);
    assert!(guide.content.contains(&least), "{}", guide.content);
    // No uncommented budget or check: every line of the sections to fill is a comment.
    for line in guide.content.lines() {
        let line = line.trim();
        assert!(
            line.is_empty()
                || line.starts_with('#')
                || line.starts_with('[')
                || line.starts_with("approvers")
                || line.starts_with("name"),
            "{line}"
        );
    }
    assert_eq!(guide.to_fill, TO_FILL);
    // A folder whose name gives no valid project name leaves the name to fill.
    for root in [None, Some("___"), Some("a-b-c-d-e-f-g")] {
        input.root_name = root.map(str::to_owned);
        let guide = super::guide(&input).unwrap();
        if root == Some("a-b-c-d-e-f-g") {
            // The slug keeps five words.
            assert!(
                guide.content.contains("name = \"a-b-c-d-e\""),
                "{}",
                guide.content
            );
            continue;
        }
        assert!(guide.content.contains("# TO FILL: name = \"\""), "{root:?}");
        assert!(
            guide.to_fill.contains(&"project.name".to_owned()),
            "{root:?}"
        );
    }
}

#[test]
fn the_template_of_the_guide_has_each_placeholder_once() {
    for placeholder in [
        super::APPROVERS,
        super::NAME_LINE,
        super::BUDGET_LINES,
        super::NAME_WORDS,
        super::LEAST_BUDGET,
    ] {
        assert_eq!(
            super::GUIDE.matches(placeholder).count(),
            1,
            "{placeholder}"
        );
    }
}

#[test]
fn the_guide_names_the_three_lists_that_validate_reads_as_commented_examples() {
    // #540, counter-review of 2026-12-27, item S6: a section `[policy]` that gives only
    // `verify_checks` makes a policy without areas, against which every epic and task is
    // refused, so the guide shows `types`, `scopes` and `areas`, each as a commented example
    // that is not a value to fill: `data.to_fill` keeps its keys.
    let mut input = input_with(Vec::new(), LedgerFound::Absent);
    input.root_name = Some("demo".to_owned());
    let guide = super::guide(&input).unwrap();
    let policy = guide.content.split("\n[policy]\n").nth(1).unwrap();
    for member in [crate::state::config::TYPES, crate::state::config::SCOPES] {
        let example = format!("\n# {member} = [\"");
        assert_eq!(policy.matches(&example).count(), 1, "{member}: {policy}");
    }
    // The example of an area is a commented table with the three members of an entry.
    let areas = crate::state::config::AREAS;
    let table = format!("\n# [[policy.{areas}]]\n");
    assert_eq!(policy.matches(&table).count(), 1, "{policy}");
    let area = policy.split(&table).nth(1).unwrap();
    for member in ["name", "paths", "tier"] {
        let line = format!("# {member} = ");
        assert_eq!(area.matches(&line).count(), 1, "{member}: {area}");
    }
    // None is a value to fill: `data.to_fill` keeps its keys, and the guide marks no more.
    assert_eq!(guide.to_fill, TO_FILL);
    assert_eq!(policy.matches("TO FILL").count(), 1, "{policy}");
    // Every line of the examples is a comment: the guide sets no list.
    assert!(
        policy
            .lines()
            .all(|line| line.is_empty() || line.starts_with('#')),
        "{policy}"
    );
}
