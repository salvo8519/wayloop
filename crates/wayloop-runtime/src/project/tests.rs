//! Tests of reading a project into the canonical input of `validate` (SPEC-0001 R12; plan,
//! D1; tasks, T6). They write temporary projects and read them back: the I/O opt-out of the
//! crate root covers them, since the runtime performs I/O.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use wayloop_core::artifacts::codes;
use wayloop_core::artifacts::locations::{
    ADR_DEPTH, ADR_FOLDER, MAX_DOCUMENT_BYTES, MAX_FILE_BYTES, MAX_LISTED, ROADMAP_FILE, Stored,
    StoredFile, adr_numbers, is_adr,
};
use wayloop_core::{Command, Context, run};
use wayloop_schemas::Code;
use wayloop_schemas::validate::{
    ArtifactFolder, EntryFormat, ReadBound, RoadmapFault, RoadmapUnreadable, ValidateInput,
};
use wayloop_schemas::value::{AdrNumber, MilestoneId, ProjectPath};

use super::{
    Content, LoadError, Roadmap, adrs, discover, discovered_input, entry, list, load, load_within,
    project_input, roadmap, segments,
};
use crate::test_support::{TempProject, ran};
use wayloop_core::artifacts::locations::Refused;

/// The root of the repository.
fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The text of an example of SPEC-0001.
fn example(name: &str) -> String {
    let path = repository()
        .join("specs/0001-artifact-model/examples")
        .join(name);
    fs::read_to_string(path).unwrap()
}

/// The input of a contract case of `validate` v1.
fn case_input(name: &str) -> Value {
    let path = repository().join(format!("tests/contract/validate/v1/{name}.json"));
    let case: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    case["input"].clone()
}

/// A temporary project, read as `wayloop validate` reads it.
struct Project(TempProject);

impl Project {
    fn new(name: &str, files: &[(&str, &[u8])]) -> Self {
        Self(TempProject::new(name, files))
    }

    fn root(&self) -> &Path {
        self.0.root()
    }

    /// The input of every stored artifact of the project, as `wayloop validate` reads it.
    fn input(&self) -> ValidateInput {
        discovered_input(self.root()).unwrap()
    }

    /// The envelope of the entry point for the input of the project.
    fn envelope(&self) -> Value {
        let input = serde_json::to_value(self.input()).unwrap();
        let envelope = run(
            Command::Validate,
            wayloop_core::Input::Value(&input),
            &Context::default(),
            &wayloop_core::config::Layers::default(),
        );
        serde_json::from_str(&wayloop_core::envelope_json(&envelope).unwrap()).unwrap()
    }
}

fn paths(files: &[StoredFile]) -> Vec<(&str, Stored)> {
    files.iter().map(|f| (f.path.as_str(), f.stored)).collect()
}

#[test]
fn discovery_finds_the_locations_of_the_core_sorted_with_relative_slash_paths() {
    let project = Project::new(
        "discover",
        &[
            ("specs/0002-state-machine/spec.md", b"# SPEC-0002"),
            ("specs/0001-artifact-model/spec.md", b"# SPEC-0001"),
            ("specs/0001-artifact-model/plan.md", b"# Plan"),
            ("specs/_templates/spec.md", b"# Template"),
            ("specs/constitution.md", b"# Constitution"),
            ("plan/items/TASK-0107.yaml", b"kind: task\n"),
            ("plan/council/COUNCIL-0001.yaml", b"kind: council_report\n"),
            ("plan/briefs/BRIEF-0002.yaml", b"kind: brief\n"),
            ("plan/briefs/BRIEF-0001.yaml", b"kind: brief\n"),
            ("plan/briefs/README.md", b"# Briefs"),
            ("plan/briefs/deeper/BRIEF-0003.yaml", b"kind: brief\n"),
            ("plan/other/BRIEF-0004.yaml", b"kind: brief\n"),
            ("BRIEF-0005.yaml", b"kind: brief\n"),
        ],
    );
    let discovery = discover(project.root()).unwrap();
    assert_eq!(discovery.locations, ArtifactFolder::ALL);
    let found = discovery.files;
    assert_eq!(
        paths(&found),
        [
            ("plan/briefs/BRIEF-0001.yaml", Stored::Yaml),
            ("plan/briefs/BRIEF-0002.yaml", Stored::Yaml),
            ("plan/council/COUNCIL-0001.yaml", Stored::Yaml),
            ("plan/items/TASK-0107.yaml", Stored::Yaml),
            ("specs/0001-artifact-model/spec.md", Stored::Markdown),
            ("specs/0002-state-machine/spec.md", Stored::Markdown),
        ]
    );
    let input = load(project.root(), found).unwrap();
    assert_eq!(input.documents[4].format, EntryFormat::Markdown);
    assert_eq!(input.documents[4].text.as_deref(), Some("# SPEC-0001"));
    let empty = Project::new("discover-empty", &[]);
    // SPEC-0001 R26: no folder of a location exists, which the core reports as a warning.
    let nothing = discover(empty.root()).unwrap();
    assert_eq!(nothing.files, []);
    assert_eq!(nothing.locations, []);
    assert_eq!(empty.input().documents, []);
}

#[test]
fn a_location_is_listed_down_to_its_depth_only() {
    let project = Project::new(
        "depth",
        &[
            ("a/one.yaml", b"x: 1\n"),
            ("a/b/two.yaml", b"x: 2\n"),
            ("a/b/c/three.yaml", b"x: 3\n"),
        ],
    );
    for (depth, expected) in [
        (1, &["a/one.yaml"][..]),
        (2, &["a/b/two.yaml", "a/one.yaml"][..]),
        (3, &["a/b/c/three.yaml", "a/b/two.yaml", "a/one.yaml"][..]),
    ] {
        let mut found = Vec::new();
        list(project.root(), "a", depth, |_| true, &mut found).unwrap();
        found.sort();
        assert_eq!(found, expected, "depth {depth}");
    }
}

const VALID_BRIEF: &str = "kind: brief\nschema_version: 1\nid: BRIEF-0001\ntitle: Time from the terminal\nstatus: approved\norigin: light_requirements\nowner: \"@example-owner\"\nproblem: Hours are lost.\ngoals:\n  - Record time\nusers:\n  - Freelancers\nscope_in:\n  - Time entries\n";

#[cfg(unix)]
#[test]
fn discovery_follows_no_symbolic_link() {
    use std::os::unix::fs::symlink;
    let outside = Project::new(
        "outside",
        &[
            ("briefs/BRIEF-0001.yaml", VALID_BRIEF.as_bytes()),
            ("specs/0001-x/spec.md", b"# SPEC-0001"),
            ("BRIEF-0009.yaml", VALID_BRIEF.as_bytes()),
        ],
    );
    // A linked location folder, a linked parent of one, and a linked file.
    let project = Project::new("links", &[("plan/items/TASK-0001.yaml", b"kind: task\n")]);
    fs::create_dir_all(project.root().join("plan")).unwrap();
    symlink(
        outside.root().join("briefs"),
        project.root().join("plan/briefs"),
    )
    .unwrap();
    symlink(outside.root().join("specs"), project.root().join("specs")).unwrap();
    symlink(
        outside.root().join("BRIEF-0009.yaml"),
        project.root().join("plan/items/BRIEF-0009.yaml"),
    )
    .unwrap();
    let discovery = discover(project.root()).unwrap();
    assert_eq!(
        paths(&discovery.files),
        [("plan/items/TASK-0001.yaml", Stored::Yaml)]
    );
    // A folder reached through a link is not a location of the project.
    assert_eq!(discovery.locations, [ArtifactFolder::PlanItems]);
    let linked_parent = Project::new("linked-parent", &[]);
    fs::create_dir_all(outside.root().join("plan/briefs")).unwrap();
    fs::write(
        outside.root().join("plan/briefs/BRIEF-0001.yaml"),
        VALID_BRIEF,
    )
    .unwrap();
    symlink(
        outside.root().join("plan"),
        linked_parent.root().join("plan"),
    )
    .unwrap();
    let discovery = discover(linked_parent.root()).unwrap();
    assert_eq!(discovery.files, []);
    assert_eq!(discovery.locations, []);
}

#[cfg(unix)]
#[test]
fn a_named_file_reached_through_a_link_outside_the_project_is_refused() {
    use std::os::unix::fs::symlink;
    let outside = Project::new(
        "creds",
        &[("creds.yaml", b"secret: x\n"), ("dir/a.yaml", b"a: 1\n")],
    );
    let project = Project::new("named-links", &[("plan/briefs/ok.yaml", b"a: 1\n")]);
    symlink(
        outside.root().join("creds.yaml"),
        project.root().join("plan/briefs/x.yaml"),
    )
    .unwrap();
    symlink(
        outside.root().join("dir"),
        project.root().join("plan/linked"),
    )
    .unwrap();
    for named in ["plan/briefs/x.yaml", "plan/linked/a.yaml"] {
        let files = vec![StoredFile {
            path: ProjectPath::new(named),
            stored: Stored::Yaml,
        }];
        match load(project.root(), files) {
            Err(LoadError::Refused {
                path: Some(path),
                refused: Refused::OutsideTheProject,
            }) => assert_eq!(path.as_str(), named),
            other => panic!("{named}: {other:?}"),
        }
    }
    // A link that stays inside the project is read.
    symlink(
        project.root().join("plan/briefs/ok.yaml"),
        project.root().join("plan/briefs/same.yaml"),
    )
    .unwrap();
    let inside = vec![StoredFile {
        path: ProjectPath::new("plan/briefs/same.yaml"),
        stored: Stored::Yaml,
    }];
    let input = load(project.root(), inside).unwrap();
    assert_eq!(input.documents[0].format, EntryFormat::Document);
    // A link inside the project to a file of another extension is refused, as a named path
    // of that extension is.
    fs::write(project.root().join(".env"), b"SECRET=x\n").unwrap();
    symlink(
        project.root().join(".env"),
        project.root().join("plan/briefs/e.yaml"),
    )
    .unwrap();
    let disguised = vec![StoredFile {
        path: ProjectPath::new("plan/briefs/e.yaml"),
        stored: Stored::Yaml,
    }];
    match load(project.root(), disguised) {
        Err(LoadError::Refused {
            path: Some(path),
            refused: Refused::NotAnArtifactFile,
        }) => assert_eq!(path.as_str(), "plan/briefs/e.yaml"),
        other => panic!("{other:?}"),
    }
}

#[cfg(unix)]
#[test]
fn a_special_file_is_an_error_of_the_environment_not_a_blocking_read() {
    let project = Project::new("fifo", &[]);
    fs::create_dir_all(project.root().join("plan/briefs")).unwrap();
    let fifo = project.root().join("plan/briefs/BRIEF-0001.yaml");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    let files = vec![StoredFile {
        path: ProjectPath::new("plan/briefs/BRIEF-0001.yaml"),
        stored: Stored::Yaml,
    }];
    match load(project.root(), files) {
        Err(LoadError::Read(error)) => {
            assert_eq!(error.error().kind(), std::io::ErrorKind::InvalidInput);
            assert!(error.to_string().contains("not a regular file"), "{error}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_file_where_a_location_is_expected_is_not_a_location() {
    // Review of #344, B4: a regular file is not a folder, where the location or a parent of it
    // is expected; the location is absent, not an error of the environment.
    for (name, file) in [
        ("plan-is-a-file", "plan"),
        ("briefs-is-a-file", "plan/briefs"),
    ] {
        let project = Project::new(name, &[(file, b"a file")]);
        let discovery = discover(project.root()).unwrap();
        assert_eq!(discovery.files, [], "{file}");
        assert!(
            !discovery.locations.contains(&ArtifactFolder::PlanBriefs),
            "{file}"
        );
    }
}

#[test]
fn a_named_file_that_does_not_exist_is_an_error_of_the_environment() {
    let project = Project::new("missing-file", &[]);
    let missing = load(
        project.root(),
        vec![StoredFile {
            path: ProjectPath::new("plan/items/TASK-0001.yaml"),
            stored: Stored::Yaml,
        }],
    )
    .unwrap_err();
    let LoadError::Read(missing) = missing else {
        panic!("{missing:?}");
    };
    assert_eq!(missing.error().kind(), std::io::ErrorKind::NotFound);
    assert!(missing.path().ends_with("plan/items/TASK-0001.yaml"));
    assert!(missing.to_string().contains("TASK-0001.yaml"), "{missing}");
    assert!(std::error::Error::source(&missing).is_some());
}

#[test]
fn the_examples_load_into_the_committed_golden_inputs() {
    let valid = example("brief.valid.yaml");
    let invalid = example("brief.invalid.yaml");
    let project = Project::new(
        "examples",
        &[
            ("plan/briefs/BRIEF-0001.yaml", valid.as_bytes()),
            ("plan/briefs/BRIEF-0003.yaml", invalid.as_bytes()),
        ],
    );
    let input = serde_json::to_value(project.input()).unwrap();
    assert_eq!(input, case_input("files-brief-pair"));
    // The documents alone are those of the cases sent directly.
    assert_eq!(
        input["documents"][0]["document"],
        case_input("brief-valid")["documents"][0]["document"]
    );
    assert_eq!(
        input["documents"][1]["document"],
        case_input("brief-invalid")["documents"][1]["document"]
    );
}

/// The examples of the valid set of the plan items, by file name.
const PLAN_SET: [&str; 8] = [
    "brief.valid.yaml",
    "council_report.valid.yaml",
    "specification.valid.yaml",
    "gate.valid.yaml",
    "milestone.valid.yaml",
    "epic.valid.yaml",
    "story.valid.yaml",
    "task.valid.yaml",
];

/// Asserts that the case `valid` sends the examples `set`, each read as `wayloop validate`
/// reads it; that each case of `invalid` sends that set, then its example; and that each case
/// of `others` sends that set, then the one document it checks. The examples and the cases
/// therefore cannot drift.
fn assert_cases_send_the_examples(
    valid: &str,
    set: &[&str],
    invalid: &[(&str, &str)],
    others: &[&str],
) {
    let names: Vec<&str> = set
        .iter()
        .copied()
        .chain(invalid.iter().map(|(_, name)| *name))
        .collect();
    let mut read = examples_read(&names);
    let checked = read.split_off(set.len());
    let set = read;
    assert_eq!(case_documents(valid), set, "{valid}");
    for ((case, _), document) in invalid.iter().zip(checked) {
        let mut expected = set.clone();
        expected.push(document);
        assert_eq!(case_documents(case), expected, "{case}");
    }
    for case in others {
        let given = case_documents(case);
        assert_eq!(given.get(..set.len()), Some(&set[..]), "{case}");
        assert_eq!(given.len(), set.len() + 1, "{case}");
    }
}

#[test]
fn the_examples_of_the_plan_items_load_into_the_documents_of_their_cases() {
    // T7: the cases of gates, milestones, epics, stories and tasks send the examples directly;
    // T16: the invalid epic too.
    assert_cases_send_the_examples(
        "plan-valid",
        &PLAN_SET,
        &[
            ("gate-invalid", "gate.invalid.yaml"),
            ("task-invalid", "task.invalid.yaml"),
            ("milestone-invalid", "milestone.invalid.yaml"),
            ("epic-invalid", "epic.invalid.yaml"),
            // SPEC-0002 T13: the task with a branch type, accepted, then refused by a policy
            // without its type.
            ("task-branch-type", "task.branch-type.valid.yaml"),
            (
                "task-branch-type-outside-the-policy",
                "task.branch-type.valid.yaml",
            ),
        ],
        &[
            "story-italian-prose",
            "story-key-in-italian",
            "story-approved-without-specification",
            "task-judge-without-rubric",
            "epic-implementing-without-issue",
            "gate-done-without-issue",
        ],
    );
}

#[test]
fn the_examples_of_the_council_reports_specifications_and_changes_load_into_their_cases() {
    // T8: the valid set of the plan items, then the superseded living specification and the
    // change delta, which no plan item links to.
    assert_cases_send_the_examples(
        "design-valid",
        &design_set(),
        &[("specification-invalid", "specification.invalid.yaml")],
        &[
            "specification-judge-without-rubric",
            "change-operation-fields-by-op",
            "council-report-schema",
        ],
    );
}

/// The examples of the case `design-valid`: the valid set of the plan items, then the
/// superseded living specification and the change delta.
fn design_set() -> Vec<&'static str> {
    let mut set = PLAN_SET.to_vec();
    set.extend(["specification.superseded.valid.yaml", "change.valid.yaml"]);
    set
}

#[test]
fn the_examples_of_broken_links_load_into_the_documents_of_their_cases() {
    // T12: the cases of AC1 that break a link send the valid set of `design-valid`, then their
    // example; the done task citing the superseded specification follows the same set. T13: the
    // conflicting change delta too.
    assert_cases_send_the_examples(
        "design-valid",
        &design_set(),
        &[
            ("story-invalid", "story.invalid.yaml"),
            (
                "story-superseded-link-invalid",
                "story.superseded-link.invalid.yaml",
            ),
            ("change-invalid", "change.invalid.yaml"),
            ("council-report-invalid", "council_report.invalid.yaml"),
            ("change-conflict-invalid", "change.conflict.invalid.yaml"),
        ],
        &[
            "task-done-superseded-specification",
            "task-verification-none-beside-a-technique",
        ],
    );
}

/// Asserts that the run of `envelope` is not a failure of the engine and that every error it
/// reports, if any, has one of the codes `allowed`; a success carries its data.
fn assert_errors_only_of(envelope: &Value, allowed: &[Code]) {
    let error = &envelope["error"];
    assert_ne!(error["reason"], "internal", "{envelope}");
    // One error is the `error` itself; several are its `errors`.
    let errors: Vec<&Value> = match error["errors"].as_array() {
        Some(errors) => errors.iter().collect(),
        None if error.is_null() => {
            assert!(envelope.get("data").is_some(), "{envelope}");
            Vec::new()
        }
        None => vec![error],
    };
    for error in errors {
        let code = error["code"].as_str().unwrap_or_default();
        let known = allowed.iter().any(|c| c.id() == code);
        assert!(known, "{error} in {envelope}");
    }
}

/// `document` with its `member` set to `value`, or removed when `value` is `None`.
fn changed(document: &Value, member: &str, value: Option<Value>) -> Value {
    let mut document = document.clone();
    let members = document.as_object_mut().unwrap();
    match value {
        Some(value) => members.insert(member.to_owned(), value),
        None => members.remove(member),
    };
    document
}

#[test]
fn the_invalid_examples_of_later_checks_pass_the_schema() {
    // These examples break links (T12) and operations of change deltas (T13), not the schema:
    // with the valid set they give only the errors of those checks, the two missing links (R3)
    // and the two operations on one requirement (R20), and nothing else.
    let mut names = design_set();
    names.extend([
        "council_report.invalid.yaml",
        "change.invalid.yaml",
        "change.conflict.invalid.yaml",
    ]);
    let (project, _) = examples_project("later-checks", &names);
    assert_eq!(project.input().documents.len(), names.len());
    // An internal failure or an `artifact_schema` error fails the test, as any code other than
    // those of the checks these examples break.
    let envelope = project.envelope();
    assert_errors_only_of(&envelope, &[codes::LINK_MISSING, codes::DELTA_CONFLICT]);
    // Exactly the fault each example names in the comment of its file: the second operation on
    // R2 of the conflicting change delta, the requirement of the other change delta and the
    // brief of the council report.
    let errors = envelope["error"]["errors"].as_array().unwrap();
    let broken: Vec<(&str, &str)> = errors
        .iter()
        .map(|e| {
            let file = e["source"]["file"].as_str().unwrap();
            (file, e["pointer"].as_str().unwrap())
        })
        .collect();
    // Files are read in the byte order of their paths.
    assert_eq!(
        broken,
        [
            ("plan/items/change.conflict.invalid.yaml", "/operations/1"),
            (
                "plan/items/change.invalid.yaml",
                "/operations/0/requirement"
            ),
            ("plan/items/council_report.invalid.yaml", "/brief"),
        ]
    );
}

#[test]
fn the_examples_of_the_schemas_crate_are_those_of_the_valid_case() {
    // `wayloop_schemas::examples` holds a deliberate copy of documents of `design-valid`, the
    // valid set of `plan-valid` and two more, for the tests of the core, which embed no file
    // outside their crate; this keeps it equal. The first document of a kind is the copy.
    use wayloop_schemas::examples;
    let documents = case_documents("design-valid");
    let of_kind = |kind: &str| {
        let found = documents.iter().find(|d| d["kind"] == kind);
        found.unwrap_or_else(|| panic!("no {kind} in design-valid"))
    };
    let copies = [
        ("council_report", examples::council_report()),
        ("specification", examples::specification()),
        ("change", examples::change()),
        ("gate", examples::gate()),
        ("milestone", examples::milestone()),
        ("epic", examples::epic()),
        ("story", examples::story()),
        ("task", examples::task()),
    ];
    for (kind, copy) in copies {
        assert_eq!(&copy, of_kind(kind), "{kind}");
    }
}

/// A temporary project called `name` with the examples of SPEC-0001 called `names` under
/// `plan/items/`, and their paths in the order of `names`.
fn examples_project(name: &str, names: &[&str]) -> (Project, Vec<String>) {
    let texts: Vec<(String, String)> = names
        .iter()
        .map(|name| (format!("plan/items/{name}"), example(name)))
        .collect();
    let files: Vec<(&str, &[u8])> = texts
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    let project = Project::new(name, &files);
    (project, texts.into_iter().map(|(path, _)| path).collect())
}

/// The examples of SPEC-0001 called `names`, each read as `wayloop validate` reads a file, in
/// the order of `names`.
fn examples_read(names: &[&str]) -> Vec<Value> {
    let (project, paths) = examples_project("read-examples", names);
    let input = serde_json::to_value(project.input()).unwrap();
    let entries = input["documents"].as_array().unwrap();
    paths
        .iter()
        .map(|path| {
            let entry = entries
                .iter()
                .find(|e| e["origin"]["file"] == path.as_str());
            entry.unwrap_or_else(|| panic!("{path} was not read"))["document"].clone()
        })
        .collect()
}

/// The entries of the input of the contract case `case`.
fn case_entries(case: &str) -> Vec<Value> {
    case_input(case)["documents"].as_array().unwrap().clone()
}

/// The entry of a contract case that sends the input `document` of the kind `input_kind`
/// directly.
fn input_entry(document: &Value, input_kind: &str) -> Value {
    json!({"format": "document", "input_kind": input_kind, "document": document})
}

/// The documents of the entries of the contract case `case`, in their order.
fn case_documents(case: &str) -> Vec<Value> {
    let entries = case_entries(case);
    entries.into_iter().map(|e| e["document"].clone()).collect()
}

#[test]
fn the_examples_of_the_hand_over_load_into_the_documents_of_their_cases() {
    // T9: the cases of the hand-over send the valid set of `plan-valid`, then the valid record
    // and the valid input, then the document each checks; each is the example read as
    // `wayloop validate` reads it, so that the examples and the cases cannot drift.
    let read = examples_read(&[
        "handover.valid.yaml",
        "handover.input.valid.yaml",
        "handover.invalid.yaml",
        "handover.input.invalid.yaml",
    ]);
    // SPEC-0001 Hand-over record, `tokens`, decided by the maintainer on 2026-11-24: the
    // canonical JSON of the record without the member `tokens`, in bytes, divided by four and
    // rounded up. The examples once carried values no rule gave; this keeps both records honest.
    for written in [&read[0], &read[2]] {
        let mut record = written.clone();
        let tokens = record.as_object_mut().unwrap().remove("tokens").unwrap();
        let bytes = wayloop_core::canonical::canonical_json(&record).len() as u64;
        assert_eq!(tokens.as_u64(), Some(bytes.div_ceil(4)), "{written}");
    }
    let record = json!({"format": "document", "document": read[0]});
    let mut set = case_entries("plan-valid");
    set.extend([record, input_entry(&read[1], "handover_input")]);
    assert_eq!(case_entries("handover-valid"), set);
    let kebab = changed(&read[1], "step", Some(json!("counter-review")));
    let checked = [
        (
            "handover-invalid",
            json!({"format": "document", "document": read[2]}),
        ),
        (
            "handover-input-invalid",
            input_entry(&read[3], "handover_input"),
        ),
        (
            "handover-input-step-kebab-case",
            input_entry(&kebab, "handover_input"),
        ),
    ];
    for (case, entry) in checked {
        let mut expected = set.clone();
        expected.push(entry);
        assert_eq!(case_entries(case), expected, "{case}");
    }
    // The deliberate copies of `wayloop_schemas::examples` are these examples too.
    assert_eq!(wayloop_schemas::examples::handover(), read[0]);
    assert_eq!(wayloop_schemas::examples::handover_input(), read[1]);
}

#[test]
fn the_examples_of_the_pull_request_and_the_commit_load_into_the_documents_of_their_cases() {
    // T10: the cases of the pull request and the commit send the examples, each read as
    // `wayloop validate` reads it, so that the examples and the cases cannot drift.
    let read = examples_read(&[
        "pull_request.valid.yaml",
        "commit.valid.yaml",
        "pull_request.invalid.yaml",
        "commit.invalid.yaml",
        "policy.yaml",
    ]);
    let (pull_request, commit) = (&read[0], &read[1]);
    let mut set = case_entries("plan-valid");
    set.extend([
        input_entry(pull_request, "pull_request"),
        input_entry(commit, "commit"),
    ]);
    assert_eq!(case_entries("inputs-valid"), set);
    let alone = [
        (
            "input-kind-missing",
            json!({"format": "document", "document": pull_request}),
        ),
        (
            "input-kind-selects-the-schema",
            input_entry(pull_request, "commit"),
        ),
        (
            "pull-request-branch-missing",
            input_entry(&changed(pull_request, "branch", None), "pull_request"),
        ),
        (
            "commit-header-missing",
            input_entry(&changed(commit, "header", None), "commit"),
        ),
        (
            "commit-header-empty",
            input_entry(&changed(commit, "header", Some(json!(""))), "commit"),
        ),
    ];
    for (case, entry) in alone {
        assert_eq!(case_entries(case), [entry], "{case}");
    }
    // AC1, structural part: the invalid examples, after the valid set, break rules of the set
    // (R10, R11), not the shape of their schema: every error of the run has a code of R10 or
    // R11 (SPEC-0001, Errors), so an `artifact_schema` or an internal error fails the test.
    let mut invalid = case_entries("plan-valid");
    invalid.extend([
        input_entry(&read[2], "pull_request"),
        input_entry(&read[3], "commit"),
    ]);
    let envelope = run(
        Command::Validate,
        wayloop_core::Input::Value(&json!({"documents": invalid})),
        &Context::default(),
        &wayloop_core::config::Layers::default(),
    );
    let envelope = serde_json::to_value(envelope).unwrap();
    let allowed = [
        codes::PULL_REQUEST_LINK,
        codes::BRANCH_NAME,
        codes::COMMIT_HEADER,
    ];
    assert_errors_only_of(&envelope, &allowed);
    // T18, AC1 and AC11: the case of the link sends the valid set, then the invalid pull request,
    // whose body is quoted in YAML so that `#12` is not read as a comment.
    assert_eq!(read[2]["body"], "Closes #12");
    let mut link = case_entries("plan-valid");
    link.push(input_entry(&read[2], "pull_request"));
    assert_eq!(case_entries("pull-request-link-invalid"), link);
    // T17, AC21: the case of a scope outside the policy sends the invalid commit alone, with the
    // policy of the examples.
    let scope = case_input("commit-scope-outside-the-policy");
    assert_eq!(
        case_entries("commit-scope-outside-the-policy"),
        [input_entry(&read[3], "commit")]
    );
    assert_eq!(scope["policy"], read[4]);
    // The deliberate copies of `wayloop_schemas::examples` are these examples too.
    assert_eq!(wayloop_schemas::examples::pull_request(), *pull_request);
    assert_eq!(wayloop_schemas::examples::commit(), *commit);
}

/// The reasons of the errors of each document of the validation `envelope` of `count`
/// documents, in the order of the envelope.
fn reasons_by_document(envelope: &Value, count: usize) -> Vec<Vec<String>> {
    let error = &envelope["error"];
    assert_ne!(error["reason"], "internal", "{envelope}");
    let errors: Vec<&Value> = match error["errors"].as_array() {
        Some(errors) => errors.iter().collect(),
        None if error.is_null() => Vec::new(),
        None => vec![error],
    };
    let mut reasons = vec![Vec::new(); count];
    for error in errors {
        let document = usize::try_from(error["document"].as_u64().unwrap()).unwrap();
        reasons[document].push(error["reason"].as_str().unwrap().to_owned());
    }
    reasons
}

#[test]
fn the_shared_naming_cases_give_the_reasons_the_script_gives() {
    // D2 of #267: `tests/process/naming_cases.json` is read here, through the validate command,
    // and by `tests/process/test_conventions.py`, through `scripts/conventions.py`, so that the
    // engine and the script give one verdict on every header and branch of the cases.
    let path = repository().join("tests/process/naming_cases.json");
    let cases: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let commits = cases["commits"].as_array().unwrap();
    let branches = cases["branches"].as_array().unwrap();
    let mut documents: Vec<Value> = commits
        .iter()
        .map(|case| {
            let mut commit = json!({"schema_version": 1, "header": case["header"]});
            if let Some(body) = case.get("body") {
                commit["body"] = body.clone();
            }
            input_entry(&commit, "commit")
        })
        .collect();
    // The label `no-issue` waives the links of the body (R10), which the cases do not test.
    documents.extend(branches.iter().map(|case| {
        let pull_request = json!({
            "schema_version": 1, "title": "feat(core): add x", "body": "", "labels": ["no-issue"],
            "branch": case["branch"]
        });
        input_entry(&pull_request, "pull_request")
    }));
    let count = documents.len();
    let envelope = run(
        Command::Validate,
        wayloop_core::Input::Value(&json!({"documents": documents})),
        &Context::default(),
        &wayloop_core::config::Layers::default(),
    );
    let envelope = serde_json::to_value(envelope).unwrap();
    let found = reasons_by_document(&envelope, count);
    let expected = commits.iter().chain(branches).map(|case| {
        let reasons = case["reasons"].as_array().unwrap();
        reasons
            .iter()
            .map(|r| r.as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    });
    for ((case, found), expected) in commits.iter().chain(branches).zip(found).zip(expected) {
        assert_eq!(found, expected, "{case}");
    }
}

#[test]
fn source_carries_the_file_and_the_line_of_the_faulty_value() {
    let text = "# A brief.\nkind: brief\nschema_version: 1\nid: BRIEF-0001\ntitle: Time from the terminal\nstatus: approved\norigin: light_requirements\nowner: \"@example-owner\"\nproblem: Hours are lost.\ngoals:\n  - Record time\n  - 42\nusers:\n  - Freelancers\nscope_in:\n  - Time entries\n";
    let project = Project::new(
        "source",
        &[("plan/briefs/BRIEF-0001.yaml", text.as_bytes())],
    );
    let envelope = project.envelope();
    let error = &envelope["error"];
    assert_eq!(error["pointer"], "/goals/1", "{envelope}");
    assert_eq!(error["reason"], "type", "{envelope}");
    assert_eq!(
        error["source"],
        json!({"file": "plan/briefs/BRIEF-0001.yaml", "line": 12})
    );
}

#[test]
fn no_on_and_a_date_stay_strings_in_the_document() {
    let project = Project::new(
        "strings",
        &[(
            "plan/items/x.yaml",
            b"kind: task\nanswer: no\nswitch: on\ndate: 2026-11-17\n",
        )],
    );
    let input = project.input();
    let document = &input.documents[0].document.as_ref().unwrap().0;
    assert_eq!(document["answer"], "no");
    assert_eq!(document["switch"], "on");
    assert_eq!(document["date"], "2026-11-17");
}

#[test]
fn a_duplicate_key_and_a_malformed_file_are_reported_with_syntax_and_their_line() {
    let project = Project::new(
        "unreadable",
        &[
            (
                "plan/briefs/BRIEF-0001.yaml",
                b"kind: brief\nid: BRIEF-0001\nid: BRIEF-0002\n",
            ),
            (
                "plan/briefs/BRIEF-0002.yaml",
                b"kind: brief\ntitle: [unclosed\n",
            ),
        ],
    );
    let input = project.input();
    for (entry, line) in input.documents.iter().zip([3, 3]) {
        assert_eq!(entry.format, EntryFormat::Unreadable);
        assert_eq!(entry.error.as_ref().unwrap().line.get().get(), line);
        assert!(entry.document.is_none() && entry.lines.is_none());
    }
    let envelope = project.envelope();
    let errors = envelope["error"]["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 2, "{envelope}");
    for (i, (error, file)) in errors
        .iter()
        .zip(["plan/briefs/BRIEF-0001.yaml", "plan/briefs/BRIEF-0002.yaml"])
        .enumerate()
    {
        assert_eq!(error["code"], "artifact_schema");
        assert_eq!(error["reason"], "syntax");
        assert_eq!(error["pointer"], "");
        assert_eq!(error["document"], i);
        assert_eq!(error["source"], json!({"file": file, "line": 3}));
    }
    assert!(errors[0]["message"].as_str().unwrap().contains("`id`"));
}

#[test]
fn an_alias_bomb_is_refused_not_loaded() {
    let text = crate::yaml::tests::alias_bomb();
    let project = Project::new("bomb", &[("plan/briefs/BRIEF-0001.yaml", text.as_bytes())]);
    let entry = &project.input().documents[0];
    assert_eq!(entry.format, EntryFormat::Unreadable);
    assert!(entry.document.is_none());
    let message = &entry.error.as_ref().unwrap().message;
    assert!(message.contains("aliases"), "{message}");
}

#[test]
fn an_oversized_file_is_refused_not_loaded() {
    let size = MAX_FILE_BYTES;
    let at_bound = format!("kind: brief\nnote: {}\n", "x".repeat(size - 19));
    assert_eq!(at_bound.len(), size);
    let beyond = format!("{at_bound} ");
    let project = Project::new(
        "oversized",
        &[
            ("plan/items/a.yaml", at_bound.as_bytes()),
            ("plan/items/b.yaml", beyond.as_bytes()),
            ("specs/0001-x/spec.md", beyond.as_bytes()),
        ],
    );
    let input = project.input();
    assert_eq!(input.documents[0].format, EntryFormat::Document);
    for entry in &input.documents[1..] {
        assert_eq!(entry.format, EntryFormat::Unreadable);
        assert!(entry.text.is_none() && entry.document.is_none());
        let error = entry.error.as_ref().unwrap();
        assert_eq!(error.line.get().get(), 1);
        assert_eq!(error.bound, Some(ReadBound::File));
        assert!(
            error.message.contains(&MAX_FILE_BYTES.to_string()),
            "{}",
            error.message
        );
    }
    let envelope = project.envelope();
    // A size is a length (#416).
    let length: Vec<&Value> = envelope["error"]["errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["reason"] == "length")
        .collect();
    assert_eq!(length.len(), 2, "{envelope}");
    assert_eq!(length[0]["document"], 1);
}

#[test]
fn a_file_that_is_not_utf8_is_unreadable_at_the_line_of_the_first_bad_byte() {
    let file = StoredFile {
        path: ProjectPath::new("plan/items/a.yaml"),
        stored: Stored::Markdown,
    };
    let (read, built) = entry(
        file,
        Content::Bytes(b"a: 1\nb: 2\nc: \xff\n".to_vec()),
        usize::MAX,
    );
    assert_eq!(built, 0);
    assert_eq!(read.format, EntryFormat::Unreadable);
    let error = read.error.unwrap();
    assert_eq!(error.line.get().get(), 3);
    assert!(error.message.contains("UTF-8"));
    assert_eq!(
        read.origin.unwrap().file.unwrap().as_str(),
        "plan/items/a.yaml"
    );
}

#[test]
fn the_segments_of_a_named_path_are_those_of_the_platform() {
    assert_eq!(
        segments(Path::new("plan/briefs/a.yaml")),
        ["plan", "briefs", "a.yaml"]
    );
    assert_eq!(segments(Path::new("./a/../b.md")), [".", "a", "..", "b.md"]);
    #[cfg(unix)]
    assert_eq!(segments(Path::new("/etc/a.yaml")), ["", "etc", "a.yaml"]);
}

#[test]
fn the_set_is_bounded_by_the_bytes_read_and_built() {
    let brief = VALID_BRIEF.as_bytes();
    let project = Project::new(
        "set-bound",
        &[
            ("plan/briefs/BRIEF-0001.yaml", brief),
            ("plan/briefs/BRIEF-0002.yaml", brief),
        ],
    );
    let files = discover(project.root()).unwrap().files;
    let whole = load(project.root(), files.clone()).unwrap();
    assert!(
        whole
            .documents
            .iter()
            .all(|d| d.format == EntryFormat::Document)
    );
    // Exactly the bytes of the first file and of its document: the first is loaded, the
    // second is not; one byte less and the document of the first does not fit either.
    let built = crate::yaml::parse(VALID_BRIEF, MAX_DOCUMENT_BYTES)
        .unwrap()
        .bytes;
    let budget = brief.len() + built;
    let bounded = load_within(project.root(), files.clone(), budget).unwrap();
    let formats: Vec<EntryFormat> = bounded.documents.iter().map(|d| d.format).collect();
    assert_eq!(formats, [EntryFormat::Document, EntryFormat::Unreadable]);
    let error = bounded.documents[1].error.as_ref().unwrap();
    assert_eq!(error.bound, Some(ReadBound::Set));
    let message = &error.message;
    assert!(
        message.contains(&budget.to_string()) && message.contains("set"),
        "{message}"
    );
    let short = load_within(project.root(), files.clone(), budget - 1).unwrap();
    assert_eq!(short.documents[0].format, EntryFormat::Unreadable);
    // The document of the first does not fit in what is left of the set: the bound of the set.
    let bound = |input: &ValidateInput, i: usize| input.documents[i].error.as_ref().unwrap().bound;
    assert_eq!(bound(&short, 0), Some(ReadBound::Set));
    assert_eq!(bound(&short, 1), Some(ReadBound::Set));
    // A file of exactly the bytes left is read; it is its document that does not fit.
    let exact = brief.len();
    let read_only = load_within(project.root(), files, exact).unwrap();
    let message = &read_only.documents[0].error.as_ref().unwrap().message;
    assert!(message.contains("the document would take"), "{message}");
    // Every file not loaded for the set is one error of the envelope (#416).
    let input = serde_json::to_value(&short).unwrap();
    let envelope = validated(&input);
    assert_eq!(
        envelope["error"]["errors"].as_array().unwrap().len(),
        1,
        "{envelope}"
    );
    assert_eq!(envelope["error"]["reason"], "length", "{envelope}");
}

#[test]
fn after_the_first_file_beyond_the_set_every_later_file_is_refused_for_the_set() {
    // #416: the bound of the set is sticky. Once a file is refused for it, a later file that
    // would fit in the bytes left is refused for the set too, so the files not loaded are the
    // last ones and the core counts them in one error, at the first of them.
    let brief = VALID_BRIEF.as_bytes();
    let large = format!("{VALID_BRIEF}{}\n", "#".repeat(4000));
    let small = b"a: 1\n";
    let project = Project::new(
        "set-sticky",
        &[
            ("plan/briefs/BRIEF-0001.yaml", brief),
            ("plan/briefs/BRIEF-0002.yaml", large.as_bytes()),
            ("plan/briefs/BRIEF-0003.yaml", small.as_slice()),
        ],
    );
    let files = discover(project.root()).unwrap().files;
    let built = |text: &str| crate::yaml::parse(text, MAX_DOCUMENT_BYTES).unwrap().bytes;
    // Room for the first and for the third, not for the second.
    let third = small.len() + built("a: 1\n");
    assert!(third < large.len());
    let budget = brief.len() + built(VALID_BRIEF) + third;
    let bounded = load_within(project.root(), files, budget).unwrap();
    let bounds: Vec<Option<ReadBound>> = bounded
        .documents
        .iter()
        .map(|d| d.error.as_ref().and_then(|e| e.bound))
        .collect();
    assert_eq!(bounds, [None, Some(ReadBound::Set), Some(ReadBound::Set)]);
    assert_eq!(bounded.documents[0].format, EntryFormat::Document);
    let input = serde_json::to_value(&bounded).unwrap();
    let envelope = validated(&input);
    let errors = envelope["error"]["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{envelope}");
    assert_eq!(errors[0]["document"], 1, "{envelope}");
    assert_eq!(errors[0]["reason"], "length", "{envelope}");
    let message = errors[0]["message"].as_str().unwrap();
    assert!(
        message.contains("this file and the 1 file after it, marked `set`"),
        "{message}"
    );
}

#[cfg(unix)]
#[test]
fn a_name_that_is_not_utf8_is_skipped() {
    use std::os::unix::ffi::OsStrExt as _;
    let project = Project::new("names", &[("plan/items/TASK-0001.yaml", b"a: 1\n")]);
    let name = std::ffi::OsStr::from_bytes(b"bad-\xff.yaml");
    if fs::write(project.root().join("plan/items").join(name), b"a: 1\n").is_err() {
        return; // The file system refuses such names: nothing to skip.
    }
    let found = discover(project.root()).unwrap().files;
    assert_eq!(paths(&found), [("plan/items/TASK-0001.yaml", Stored::Yaml)]);
}

#[test]
fn a_document_beyond_its_bytes_is_unreadable_and_the_envelope_is_written() {
    let big = "x".repeat(500_000);
    let aliases = vec!["*a"; 80_000].join(",");
    let text = format!("kind: brief\na: &a {big}\nb: [{aliases}]\n");
    let project = Project::new(
        "memory",
        &[("plan/briefs/BRIEF-0001.yaml", text.as_bytes())],
    );
    let entry = &project.input().documents[0];
    assert_eq!(entry.format, EntryFormat::Unreadable);
    let error = entry.error.as_ref().unwrap();
    assert_eq!(error.bound, Some(ReadBound::Document));
    assert!(
        error.message.contains(&MAX_DOCUMENT_BYTES.to_string()),
        "{}",
        error.message
    );
    let envelope = project.envelope();
    assert_eq!(envelope["error"]["reason"], "length", "{envelope}");
}

/// The numbers of `adrs`, as integers.
fn numbers(adrs: Option<Vec<AdrNumber>>) -> Option<Vec<u64>> {
    adrs.map(|adrs| adrs.into_iter().map(|n| n.get().get()).collect())
}

#[test]
fn the_adrs_of_the_project_are_read_from_the_names_of_their_files() {
    // #344: the numbers of `docs/en/project/adr/<number>-<slug>.md`, for the check
    // `adr_citations`; the index, a malformed name and a deeper file are not ADRs. The cases
    // of the rule are in the core.
    let project = Project::new(
        "adrs",
        &[
            (
                "docs/en/project/adr/0014-specifications-by-capability.md",
                b"# ADR",
            ),
            ("docs/en/project/adr/index.md", b"# ADRs"),
            ("docs/en/project/adr/014-three-digits.md", b"# ADR"),
            ("docs/en/project/adr/deeper/0005-x.md", b"# ADR"),
        ],
    );
    assert_eq!(numbers(adrs(project.root()).unwrap()), Some(vec![14]));
    assert_eq!(numbers(project.input().adrs), Some(vec![14]));
    assert!(ran(&project.envelope(), "adr_citations"));
    // Named files are checked against the ADRs of the project too.
    let given = project_input(project.root(), Vec::new()).unwrap();
    assert_eq!(numbers(given.adrs), Some(vec![14]));
}

#[test]
fn the_rule_of_the_names_of_adrs_is_the_one_of_the_scripts() {
    // Review of #344, B2: the cases shared with `scripts/_adr.py` (tests/process/test_adr.py),
    // read here because the core performs no I/O and embeds no file outside its crate.
    let path = repository().join("tests/process/adr_names.json");
    let cases: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(cases["folder"], ADR_FOLDER);
    let mut expected = Vec::new();
    for case in cases["names"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let path = format!("{ADR_FOLDER}/{name}");
        let number = case["number"].as_u64();
        assert_eq!(is_adr(&path), number.is_some(), "{name}");
        let read = numbers(Some(adr_numbers([path]).unwrap()));
        assert_eq!(read, Some(number.into_iter().collect()), "{name}");
        expected.extend(number);
    }
    expected.sort_unstable();
    let all = cases["names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| format!("{ADR_FOLDER}/{}", case["name"].as_str().unwrap()));
    assert_eq!(numbers(Some(adr_numbers(all).unwrap())), Some(expected));
}

#[test]
fn a_project_without_the_folder_of_the_adrs_does_not_give_them() {
    let project = Project::new("no-adrs", &[("docs/en/index.md", b"# Docs")]);
    assert_eq!(adrs(project.root()).unwrap(), None);
    assert_eq!(project.input().adrs, None);
    assert_eq!(
        project_input(project.root(), Vec::new()).unwrap().adrs,
        None
    );
    let envelope = project.envelope();
    let not_done = envelope["diagnostics"]["not_done"].as_array().unwrap();
    let absent = json!({"check": "adr_citations", "reason": "input_absent"});
    assert!(not_done.contains(&absent), "{not_done:?}");
    // The folder with no ADR in it: the project has none, and every citation is warned.
    let empty = Project::new("empty-adrs", &[("docs/en/project/adr/index.md", b"# ADRs")]);
    assert_eq!(numbers(empty.input().adrs), Some(Vec::new()));
    assert!(ran(&empty.envelope(), "adr_citations"));
}

#[test]
fn a_file_where_the_folder_of_the_adrs_is_expected_is_not_that_folder() {
    // Review of #344, B4: a regular file is not a folder; the ADRs are absent, not an error.
    let project = Project::new("adr-is-a-file", &[("docs/en/project/adr", b"not a folder")]);
    assert_eq!(adrs(project.root()).unwrap(), None);
    let parent = Project::new("adr-parent-is-a-file", &[("docs/en/project", b"a file")]);
    assert_eq!(adrs(parent.root()).unwrap(), None);
}

#[test]
fn a_listing_stops_at_its_bound_and_the_set_is_refused() {
    // Review of #344, B3: a folder of any size is listed up to `MAX_LISTED` kept paths only.
    let project = Project::new("many-adrs", &[]);
    let folder = project.root().join(ADR_FOLDER);
    fs::create_dir_all(&folder).unwrap();
    for n in 1..=MAX_LISTED + 1 {
        fs::write(folder.join(format!("{}-x.md", 10_000 + n)), b"").unwrap();
        fs::write(folder.join(format!("{}-x.txt", 10_000 + n)), b"").unwrap();
    }
    let mut found = Vec::new();
    list(project.root(), ADR_FOLDER, ADR_DEPTH, is_adr, &mut found).unwrap();
    assert_eq!(found.len(), MAX_LISTED);
    assert!(found.iter().all(|path| is_adr(path)), "{:?}", found.first());
    match adrs(project.root()) {
        Err(LoadError::Refused {
            path: None,
            refused: Refused::TooManyFiles,
        }) => {}
        other => panic!("{other:?}"),
    }
}

#[cfg(unix)]
#[test]
fn the_folder_of_the_adrs_reached_through_a_link_is_not_read() {
    use std::os::unix::fs::symlink;
    let outside = Project::new("adrs-outside", &[("adr/0001-x.md", b"# ADR")]);
    let project = Project::new("adrs-linked", &[]);
    fs::create_dir_all(project.root().join("docs/en/project")).unwrap();
    symlink(outside.root().join("adr"), project.root().join(ADR_FOLDER)).unwrap();
    assert_eq!(adrs(project.root()).unwrap(), None);
    // A linked file in the folder is skipped, as below a location.
    let linked_file = Project::new("adrs-linked-file", &[("docs/en/project/adr/index.md", b"")]);
    symlink(
        outside.root().join("adr/0001-x.md"),
        linked_file.root().join(ADR_FOLDER).join("0001-x.md"),
    )
    .unwrap();
    assert_eq!(numbers(adrs(linked_file.root()).unwrap()), Some(Vec::new()));
}

#[test]
fn the_living_specification_of_the_artifact_model_normalises_with_no_error() {
    // SPEC-0001 T14: the specification itself, in the Markdown form it defines, is read from
    // its file as `markdown` and normalised by the core with no error. Its links resolve (T12):
    // the milestone it names, M0, lives in the tracker, so it is sent beside it. The ADRs it
    // cites are those of the repository (#344): the check `adr_citations` runs and warns of
    // none.
    let path = "specs/0001-artifact-model/spec.md";
    let files = vec![StoredFile {
        path: ProjectPath::new(path),
        stored: Stored::Markdown,
    }];
    let input = project_input(&repository(), files).unwrap();
    assert_eq!(input.documents[0].format, EntryFormat::Markdown);
    assert_ne!(input.adrs, None);
    let mut input = serde_json::to_value(input).unwrap();
    let m0 = changed(
        &wayloop_schemas::examples::milestone(),
        "id",
        Some(json!("M0")),
    );
    let m0 = changed(&m0, "council_report", None);
    let documents = input["documents"].as_array_mut().unwrap();
    documents.push(json!({"format": "document", "document": m0}));
    let envelope = run(
        Command::Validate,
        wayloop_core::Input::Value(&input),
        &Context::default(),
        &wayloop_core::config::Layers::default(),
    );
    let envelope = serde_json::to_value(&envelope).unwrap();
    assert_eq!(envelope.get("error"), None, "{envelope}");
    assert!(ran(&envelope, "adr_citations"), "{envelope}");
    assert_eq!(envelope["diagnostics"]["warnings"], json!([]), "{envelope}");
    let summary = &envelope["data"]["documents"][0];
    assert_eq!(summary["kind"], "specification");
    assert_eq!(summary["id"], "SPEC-0001");
    assert_eq!(summary["origin"]["file"], path);
}

/// The identifiers of the milestones of `roadmap`, as text; `None` when it gives none.
fn milestone_ids(roadmap: Roadmap) -> Option<Vec<String>> {
    milestone_list(roadmap.members().0)
}

/// The identifiers of `milestones`, as text.
fn milestone_list(milestones: Option<Vec<MilestoneId>>) -> Option<Vec<String>> {
    milestones.map(|ids| ids.iter().map(|id| id.as_str().to_owned()).collect())
}

/// The living specification of the case `markdown-valid` whose header names the milestone
/// `M7`, which no artifact of the project carries.
fn specification_in_m7() -> String {
    let text = case_input("markdown-valid")["documents"][0]["text"].clone();
    let text = text.as_str().unwrap().to_owned();
    assert!(text.contains("| Milestone | M1 "));
    text.replacen("| Milestone | M1 ", "| Milestone | M7 ", 1)
}

/// The errors of `envelope` at the milestone of a document.
fn milestone_errors(envelope: &Value) -> Vec<Value> {
    envelope["error"]["errors"]
        .as_array()
        .map(|errors| {
            errors
                .iter()
                .filter(|e| e["pointer"] == "/milestone")
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// The only warning `roadmap_unreadable` of `envelope`.
fn roadmap_warning(envelope: &Value) -> Value {
    let warnings = envelope["diagnostics"]["warnings"].as_array();
    let found: Vec<&Value> = warnings
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|w| w["code"] == codes::ROADMAP_UNREADABLE.id())
        .collect();
    let [warning] = found[..] else {
        panic!("{envelope}");
    };
    warning.clone()
}

/// The roadmap file not read, for `fault`, with no line and no message.
fn unreadable(fault: RoadmapFault) -> Roadmap {
    Roadmap::Unreadable(RoadmapUnreadable {
        fault,
        line: None,
        message: None,
    })
}

#[test]
fn the_milestones_of_the_roadmap_file_are_read_for_the_links() {
    // #229, decided by the maintainer on 2026-11-29: `validate` also reads the milestones of
    // `roadmap/roadmap.yaml`; the rule of their identifiers is in the core.
    let specification = specification_in_m7();
    let roadmap_text = "milestones:\n  - title: \"M7 · Later\"\n    epics: []\n  - title: M0\n";
    let project = Project::new(
        "roadmap",
        &[
            ("specs/0001-time-entries/spec.md", specification.as_bytes()),
            (ROADMAP_FILE, roadmap_text.as_bytes()),
        ],
    );
    // In the order of the file.
    let read = Some(vec!["M7".to_owned(), "M0".to_owned()]);
    assert_eq!(milestone_ids(roadmap(project.root())), read);
    let input = project.input();
    assert_eq!(milestone_list(input.milestones), read);
    assert_eq!(input.roadmap_unreadable, None);
    // Named files are checked against the milestones of the project too.
    let given = project_input(project.root(), Vec::new()).unwrap();
    assert_eq!(milestone_list(given.milestones), read);
    assert_eq!(milestone_errors(&project.envelope()), Vec::<Value>::new());
}

#[test]
fn a_project_without_the_roadmap_file_gives_no_milestones_and_no_warning() {
    // Absent, the file or its folder: the links to milestones resolve against the artifacts
    // of the set only, as before #229, and nothing is reported.
    let specification = specification_in_m7();
    let project = Project::new(
        "no-roadmap",
        &[("specs/0001-time-entries/spec.md", specification.as_bytes())],
    );
    assert_eq!(roadmap(project.root()), Roadmap::Absent);
    let input = project.input();
    assert_eq!(input.milestones, None);
    assert_eq!(input.roadmap_unreadable, None);
    let envelope = project.envelope();
    let [error] = &milestone_errors(&envelope)[..] else {
        panic!("the link to M7 resolved without the roadmap file");
    };
    assert_eq!(error["code"], "link_missing");
    assert_eq!(envelope["diagnostics"]["warnings"], json!([]), "{envelope}");
    let folder_only = Project::new("roadmap-folder-only", &[("roadmap/other.yaml", b"")]);
    assert_eq!(roadmap(folder_only.root()), Roadmap::Absent);
}

#[test]
fn something_else_in_place_of_the_roadmap_file_is_reported_not_ignored() {
    // #229, decided by the maintainer on 2026-11-29: nothing is ignored silently. A folder in
    // place of the file, or a file in place of its folder, is given as `not_a_file`, and the
    // core warns of it while the link to M7 is missing.
    let specification = specification_in_m7();
    let folder = Project::new(
        "roadmap-is-a-folder",
        &[
            ("specs/0001-time-entries/spec.md", specification.as_bytes()),
            ("roadmap/roadmap.yaml/x", b""),
        ],
    );
    assert_eq!(roadmap(folder.root()), unreadable(RoadmapFault::NotAFile));
    let input = folder.input();
    assert_eq!(input.milestones, None);
    assert_eq!(
        input.roadmap_unreadable.map(|u| u.fault),
        Some(RoadmapFault::NotAFile)
    );
    let envelope = folder.envelope();
    let warning = roadmap_warning(&envelope);
    assert_eq!(warning["pointer"], "/roadmap_unreadable");
    assert_eq!(warning["source"], json!({"file": ROADMAP_FILE}));
    let [error] = &milestone_errors(&envelope)[..] else {
        panic!("the link to M7 resolved without the roadmap file");
    };
    assert_eq!(error["code"], "link_missing");
    let file = Project::new("roadmap-folder-is-a-file", &[("roadmap", b"")]);
    assert_eq!(roadmap(file.root()), unreadable(RoadmapFault::NotAFile));
}

#[cfg(unix)]
#[test]
fn a_roadmap_file_reached_through_a_link_is_reported_not_read() {
    use std::os::unix::fs::symlink;
    let outside = Project::new(
        "roadmap-outside",
        &[("roadmap/roadmap.yaml", b"milestones:\n  - title: M7\n")],
    );
    // The file itself is a link.
    let project = Project::new("roadmap-link", &[]);
    fs::create_dir_all(project.root().join("roadmap")).unwrap();
    symlink(
        outside.root().join(ROADMAP_FILE),
        project.root().join(ROADMAP_FILE),
    )
    .unwrap();
    assert_eq!(roadmap(project.root()), unreadable(RoadmapFault::Link));
    // The folder above it is a link.
    let folder = Project::new("roadmap-folder-link", &[]);
    symlink(
        outside.root().join("roadmap"),
        folder.root().join("roadmap"),
    )
    .unwrap();
    assert_eq!(roadmap(folder.root()), unreadable(RoadmapFault::Link));
    let input = folder.input();
    assert_eq!(input.milestones, None);
    assert_eq!(
        input.roadmap_unreadable.map(|u| u.fault),
        Some(RoadmapFault::Link)
    );
    let envelope = folder.envelope();
    assert_eq!(envelope.get("error"), None, "{envelope}");
    assert_eq!(roadmap_warning(&envelope)["reason"], "state");
}

#[test]
fn a_roadmap_file_beyond_a_bound_of_size_is_reported_as_length() {
    // #416, decided by the maintainer on 2026-11-30, replacing `syntax` for these bounds: a
    // roadmap file larger than the bound of a file, or whose document would take more than the
    // counted bytes of a document, is given as `length`, without a line, with the message of
    // the bound; the core warns of it with the reason `length`.
    let oversized = vec![b'#'; MAX_FILE_BYTES + 1];
    let big = "x".repeat(500_000);
    let aliases = vec!["*a"; 20].join(",");
    let repeated = format!("a: &a {big}\nb: [{aliases}]\n");
    for (name, content, bound) in [
        ("roadmap-oversized", oversized.as_slice(), MAX_FILE_BYTES),
        ("roadmap-document", repeated.as_bytes(), MAX_DOCUMENT_BYTES),
    ] {
        let project = Project::new(name, &[(ROADMAP_FILE, content)]);
        let Roadmap::Unreadable(fault) = roadmap(project.root()) else {
            panic!("{name}: the roadmap file was read");
        };
        assert_eq!(fault.fault, RoadmapFault::Length, "{name}");
        assert_eq!(fault.line, None, "{name}");
        let message = fault.message.as_deref().unwrap_or_default();
        assert!(message.contains(&bound.to_string()), "{name}: {message}");
        let envelope = project.envelope();
        assert_eq!(envelope.get("error"), None, "{name}: {envelope}");
        let warning = roadmap_warning(&envelope);
        assert_eq!(warning["reason"], "length", "{name}");
        assert_eq!(warning["source"], json!({"file": ROADMAP_FILE}), "{name}");
    }
}

#[test]
fn a_roadmap_file_that_cannot_be_parsed_is_reported_with_its_line() {
    // #229, decided by the maintainer on 2026-11-29: a roadmap file that does not parse, is
    // not UTF-8, is empty, holds a root that is not a mapping or several documents is given as
    // `syntax` with the line of its fault and the message of the parser; the command does not
    // stop, and the core warns of it. A bound of size is `length` (#416, below).
    for (name, content, line) in [
        ("roadmap-syntax", b"milestones: [\n".as_slice(), 2),
        ("roadmap-not-utf8", b"milestones: []\n\xff\n".as_slice(), 2),
        ("roadmap-empty", b"".as_slice(), 1),
        ("roadmap-list", b"\n- title: M0\n".as_slice(), 2),
        (
            "roadmap-two-documents",
            b"milestones: []\n---\nmilestones: []\n".as_slice(),
            2,
        ),
    ] {
        let project = Project::new(name, &[(ROADMAP_FILE, content)]);
        let Roadmap::Unreadable(fault) = roadmap(project.root()) else {
            panic!("{name}: the roadmap file was read");
        };
        assert_eq!(fault.fault, RoadmapFault::Syntax, "{name}");
        assert_eq!(fault.line.map(|l| l.get().get()), Some(line), "{name}");
        assert_ne!(fault.message.as_deref().unwrap_or_default(), "", "{name}");
        let input = project_input(project.root(), Vec::new()).unwrap();
        assert_eq!(input.milestones, None, "{name}");
        assert_eq!(input.roadmap_unreadable, Some(fault), "{name}");
        let envelope = project.envelope();
        assert_eq!(envelope.get("error"), None, "{name}: {envelope}");
        let warning = roadmap_warning(&envelope);
        assert_eq!(warning["reason"], "syntax", "{name}");
        assert_eq!(
            warning["source"],
            json!({"file": ROADMAP_FILE, "line": line}),
            "{name}"
        );
    }
}

/// The envelope of `validate` on `input`, with no layer of the configuration, written as JSON.
fn validated(input: &serde_json::Value) -> serde_json::Value {
    let layers = wayloop_core::config::Layers::default();
    let input = wayloop_core::Input::Value(input);
    serde_json::to_value(run(Command::Validate, input, &Context::default(), &layers)).unwrap()
}
