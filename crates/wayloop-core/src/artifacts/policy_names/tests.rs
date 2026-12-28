//! Tests of the stages of the names of the policy across the set: the areas (SPEC-0001 T18:
//! R21; AC30 for the default policy) and the branch types of tasks (SPEC-0001 R21 and Task,
//! member `branch_type`; built by SPEC-0002 T13, first part, #529), and the commit scopes of
//! living specifications (SPEC-0001 R21, AC47; T29, #540).

// The helpers take JSON values by value so that a test reads as the document it builds.
#![allow(clippy::needless_pass_by_value)]

use serde_json::{Value, json};
use wayloop_schemas::examples::{epic, specification, task};

use crate::Reason;
use crate::artifacts::tests::{
    entry, found, linked, passed_with, read, read_input, validate, with,
};
use crate::artifacts::{Validation, codes};

/// Validates `documents`, with the targets of their links, against a policy whose areas are
/// `areas`.
fn with_areas(documents: Vec<Value>, areas: &[&str]) -> Validation {
    validate(&read_input(json!({
        "documents": linked(documents),
        "policy": {"types": crate::policy::TYPES, "scopes": ["core"], "areas": areas}
    })))
}

#[test]
fn the_areas_of_the_examples_are_areas_of_the_policy() {
    passed_with(
        &with_areas(vec![entry(epic()), entry(task())], &["core", "cli", "docs"]),
        &["areas"],
    );
    // Without a policy, the default policy holds `core` too and is listed (R21).
    let validation = validate(&read(linked(vec![entry(epic()), entry(task())])));
    passed_with(&validation, &["areas"]);
    assert_eq!(validation.defaults_applied[0].pointer().as_str(), "/policy");
}

#[test]
fn an_area_outside_the_policy_is_refused_with_its_own_code_and_the_areas_of_the_policy() {
    let validation = with_areas(vec![entry(epic()), entry(task())], &["cli", "docs"]);
    assert_eq!(
        found(&validation.errors),
        [
            (codes::AREA_OUTSIDE_POLICY, "/area".into(), Reason::Enum),
            (codes::AREA_OUTSIDE_POLICY, "/area".into(), Reason::Enum),
        ]
    );
    let messages: Vec<&str> = validation
        .errors
        .iter()
        .map(crate::Error::message)
        .collect();
    assert_eq!(
        messages,
        [
            "The area of EPIC-0001 is not an area of the policy.",
            "The area of TASK-0001 is not an area of the policy.",
        ]
    );
    for (error, document) in validation.errors.iter().zip([0, 1]) {
        assert_eq!(error.document(), Some(document));
        assert_eq!(
            error.expected(),
            Some(&json!(["cli", "docs"]).as_array().unwrap()[..])
        );
        assert_eq!(error.fix(), None);
    }
}

#[test]
fn the_default_policy_gives_its_areas_in_expected() {
    let validation = validate(&read(linked(vec![entry(with(
        epic(),
        "area",
        json!("kernel"),
    ))])));
    let [error] = &validation.errors[..] else {
        panic!("{:?}", validation.errors);
    };
    assert_eq!(error.code(), &codes::AREA_OUTSIDE_POLICY);
    assert_eq!(error.pointer().as_str(), "/area");
    let expected: Vec<&str> = error
        .expected()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(expected, crate::policy::AREAS);
}

#[test]
fn every_status_is_checked_and_a_document_refused_by_its_schema_is_not_read() {
    // A done task keeps its area in the policy, as its title keeps its form.
    let done = with(
        with(task(), "status", json!("done")),
        "area",
        json!("kernel"),
    );
    let validation = with_areas(vec![entry(done)], &["core"]);
    assert_eq!(
        found(&validation.errors),
        [(codes::AREA_OUTSIDE_POLICY, "/area".into(), Reason::Enum)]
    );
    // An area out of the form of a name is an error of the schema alone.
    let validation = with_areas(vec![entry(with(epic(), "area", json!("Core")))], &["core"]);
    assert_eq!(
        found(&validation.errors),
        [(codes::ARTIFACT_SCHEMA, "/area".into(), Reason::Syntax)]
    );
}

#[test]
fn only_the_schemas_of_epics_and_tasks_give_an_area() {
    // The stage reads the `area` of every document that passed its schema: the schemas of the
    // other kinds are closed and have no `area`, so a story that gives one is refused by its
    // schema alone.
    let artifacts = wayloop_schemas::contract::EMBEDDED
        .iter()
        .filter(|e| e.path.starts_with("artifacts/"));
    let mut carrying = Vec::new();
    for embedded in artifacts {
        let schema: Value = serde_json::from_str(embedded.text).unwrap();
        assert_eq!(schema["additionalProperties"], false, "{}", embedded.path);
        if schema["properties"].get("area").is_some() {
            carrying.push(embedded.path);
        }
    }
    assert_eq!(
        carrying,
        ["artifacts/epic/v1.json", "artifacts/task/v1.json"]
    );
    let story = with(wayloop_schemas::examples::story(), "area", json!("kernel"));
    let validation = with_areas(vec![entry(story)], &["core"]);
    assert_eq!(
        found(&validation.errors),
        [(codes::ARTIFACT_SCHEMA, "/area".into(), Reason::UnknownField)]
    );
}

/// Validates `documents`, with the targets of their links, against a policy whose types are
/// `types`.
fn with_types(documents: Vec<Value>, types: &[&str]) -> Validation {
    validate(&read_input(json!({
        "documents": linked(documents),
        "policy": {"types": types, "scopes": ["core"], "areas": crate::policy::AREAS}
    })))
}

/// The example task with the branch type `fix`.
fn fixing() -> Value {
    with(task(), "branch_type", json!("fix"))
}

#[test]
fn a_branch_type_of_the_policy_is_accepted_and_a_task_without_one_too() {
    // SPEC-0001 R21 and Task: a task may name `fix`; a task without one is still valid.
    passed_with(
        &with_types(vec![entry(epic()), entry(fixing())], &["feat", "fix"]),
        &["branch_types"],
    );
    passed_with(
        &with_types(vec![entry(epic()), entry(task())], &["feat"]),
        &["branch_types"],
    );
}

#[test]
fn a_task_without_branch_type_is_refused_when_the_policy_has_no_feat() {
    // #529, decided by the maintainer on 2026-12-26: a task without `branch_type` has the type
    // `feat`, the same meaning for `validate` and for the claim; a policy without `feat` refuses
    // it with `branch_type_outside_policy` at `/branch_type`, the types of the policy in
    // `expected`, in their order.
    let validation = with_types(vec![entry(epic()), entry(task())], &["fix", "docs"]);
    let [error] = &validation.errors[..] else {
        panic!("{:?}", validation.errors);
    };
    assert_eq!(error.code(), &codes::BRANCH_TYPE_OUTSIDE_POLICY);
    assert_eq!(error.pointer().as_str(), "/branch_type");
    assert_eq!(error.reason(), Reason::Enum);
    assert_eq!(error.document(), Some(1));
    assert_eq!(
        error.message(),
        "The branch type of TASK-0001, feat since it names none, is not a type of the policy."
    );
    assert_eq!(
        error.expected(),
        Some(&json!(["fix", "docs"]).as_array().unwrap()[..])
    );
    assert_eq!(error.fix(), None);
    // An epic names no branch: no default applies to it.
    passed_with(
        &with_types(vec![entry(epic()), entry(fixing())], &["fix"]),
        &["branch_types"],
    );
}

#[test]
fn a_branch_type_outside_the_policy_is_refused_with_its_own_code_and_the_types_of_the_policy() {
    // #529, decided by the maintainer on 2026-12-25: one code, one meaning, as for the areas.
    let validation = with_types(vec![entry(epic()), entry(fixing())], &["feat", "docs"]);
    assert_eq!(
        found(&validation.errors),
        [(
            codes::BRANCH_TYPE_OUTSIDE_POLICY,
            "/branch_type".into(),
            Reason::Enum
        )]
    );
    let [error] = &validation.errors[..] else {
        panic!("{:?}", validation.errors);
    };
    assert_eq!(error.document(), Some(1));
    assert_eq!(
        error.message(),
        "The branch type of TASK-0001 is not a type of the policy."
    );
    assert_eq!(
        error.expected(),
        Some(&json!(["feat", "docs"]).as_array().unwrap()[..])
    );
    assert_eq!(error.fix(), None);
}

#[test]
fn the_default_policy_gives_its_types_in_expected_for_a_branch_type() {
    let refused = with(task(), "branch_type", json!("hotfix"));
    let validation = validate(&read(linked(vec![entry(refused)])));
    let [error] = &validation.errors[..] else {
        panic!("{:?}", validation.errors);
    };
    assert_eq!(error.code(), &codes::BRANCH_TYPE_OUTSIDE_POLICY);
    let expected: Vec<&str> = error
        .expected()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(expected, crate::policy::TYPES);
    assert_eq!(validation.defaults_applied[0].pointer().as_str(), "/policy");
}

#[test]
fn only_the_schema_of_a_task_gives_a_branch_type() {
    let artifacts = wayloop_schemas::contract::EMBEDDED
        .iter()
        .filter(|e| e.path.starts_with("artifacts/"));
    let carrying: Vec<&str> = artifacts
        .filter(|embedded| {
            let schema: Value = serde_json::from_str(embedded.text).unwrap();
            schema["properties"].get("branch_type").is_some()
        })
        .map(|embedded| embedded.path)
        .collect();
    assert_eq!(carrying, ["artifacts/task/v1.json"]);
    // An epic that gives one is refused by its schema alone, and a branch type out of the form
    // of a name is an error of the schema of the task, not of the policy.
    let validation = with_types(
        vec![
            entry(with(epic(), "branch_type", json!("fix"))),
            entry(with(task(), "branch_type", json!("Fix"))),
        ],
        &["fix"],
    );
    assert_eq!(
        found(&validation.errors),
        [
            (
                codes::ARTIFACT_SCHEMA,
                "/branch_type".into(),
                Reason::UnknownField
            ),
            (
                codes::ARTIFACT_SCHEMA,
                "/branch_type".into(),
                Reason::Syntax
            ),
        ]
    );
}

/// Validates `documents`, with the targets of their links, against a policy whose scopes are
/// `scopes`.
fn with_scopes(documents: Vec<Value>, scopes: &[&str]) -> Validation {
    validate(&read_input(json!({
        "documents": linked(documents),
        "policy": {"types": crate::policy::TYPES, "scopes": scopes, "areas": crate::policy::AREAS}
    })))
}

#[test]
fn a_commit_scope_outside_the_policy_is_refused_with_its_own_code_in_every_status() {
    // #540, decided by the maintainer on 2026-12-28 (AC47): the `commit_scope` of a living
    // specification is a scope of the policy; one code, one meaning, as for the areas, with
    // the scopes of the policy in `expected`, in its order, and no `fix`.
    passed_with(
        &with_scopes(vec![entry(specification())], &["cli", "core"]),
        &["commit_scopes"],
    );
    let kernel = with(specification(), "commit_scope", json!("kernel"));
    let done = with(kernel.clone(), "status", json!("done"));
    for document in [kernel, done] {
        let validation = with_scopes(vec![entry(document)], &["core", "cli", "docs"]);
        let [error] = &validation.errors[..] else {
            panic!("{:?}", validation.errors);
        };
        assert_eq!(error.code(), &codes::COMMIT_SCOPE_OUTSIDE_POLICY);
        assert_eq!(error.pointer().as_str(), "/commit_scope");
        assert_eq!(error.reason(), Reason::Enum);
        assert_eq!(error.document(), Some(0));
        assert_eq!(
            error.message(),
            "The commit scope of SPEC-0001 is not a scope of the policy."
        );
        assert_eq!(
            error.expected(),
            Some(&json!(["core", "cli", "docs"]).as_array().unwrap()[..])
        );
        assert_eq!(error.fix(), None);
    }
}

#[test]
fn only_the_schema_of_a_living_specification_gives_a_commit_scope() {
    // The stage reads the `commit_scope` of every document that passed its schema, without a
    // list of kinds of its own: the schemas of the other kinds are closed and have none.
    let carrying: Vec<&str> = wayloop_schemas::contract::EMBEDDED
        .iter()
        .filter(|e| e.path.starts_with("artifacts/"))
        .filter(|e| {
            let schema: Value = serde_json::from_str(e.text).unwrap();
            schema["properties"].get("commit_scope").is_some()
        })
        .map(|e| e.path)
        .collect();
    assert_eq!(carrying, ["artifacts/specification/v1.json"]);
}

/// Validates `documents`, with the targets of their links, against the policy of a project
/// whose section `policy` is `section` (SPEC-0001 R21, Source of the policy; #540).
fn with_project(documents: Vec<Value>, section: Value) -> Validation {
    let mut input = read(linked(documents));
    let section = serde_json::from_value(section).unwrap();
    input.project = Some(crate::state::config::of_project(&section).unwrap());
    validate(&input)
}

#[test]
fn a_project_policy_whose_list_is_empty_names_the_key_of_the_configuration() {
    // #540, decided by the maintainer on 2026-12-27 (AC42): a project without areas accepts no
    // area; the error has an empty `expected`, no `fix`, and a message that says that the
    // project declares none and names the key `policy.areas`. The epic, then the task that
    // `linked` adds as the target of its links.
    let validation = with_project(vec![entry(epic())], json!({"verify_checks": ["unit"]}));
    let [error, _] = &validation.errors[..] else {
        panic!("{:?}", validation.errors);
    };
    assert_eq!(error.code(), &codes::AREA_OUTSIDE_POLICY);
    assert_eq!(error.expected(), Some(&[][..]));
    assert_eq!(error.fix(), None);
    assert_eq!(
        error.message(),
        "The area of EPIC-0001 is not an area of the policy: the project declares none, and \
         the key `policy.areas` of its configuration gives them."
    );
    // The same holds for a project without a scope: the specification, then the superseded one
    // that `linked` adds, since every status is checked; the areas of the epic and the task
    // that `linked` adds are refused too, since the project declares no area.
    let validation = with_project(vec![entry(specification())], json!({"scopes": []}));
    let scopes: Vec<&crate::Error> = validation
        .errors
        .iter()
        .filter(|e| e.code() == &codes::COMMIT_SCOPE_OUTSIDE_POLICY)
        .collect();
    assert_eq!(scopes.len(), 2, "{:?}", validation.errors);
    assert_eq!(
        scopes.first().map(|e| e.message()),
        Some(
            "The commit scope of SPEC-0001 is not a scope of the policy: the project declares \
             none, and the key `policy.scopes` of its configuration gives them."
        )
    );
}

#[test]
fn an_input_policy_whose_list_is_empty_names_the_member_of_the_input() {
    // Review of #551, B1: a policy of the input with an empty list is the input's own; its
    // message names the member of the input, never a key of the configuration, which the
    // input cannot give beside a project policy (AC43).
    let validation = with_areas(vec![entry(epic())], &[]);
    let [error, _] = &validation.errors[..] else {
        panic!("{:?}", validation.errors);
    };
    assert_eq!(error.code(), &codes::AREA_OUTSIDE_POLICY);
    assert_eq!(error.expected(), Some(&[][..]));
    assert_eq!(
        error.message(),
        "The area of EPIC-0001 is not an area of the policy: the policy of the input declares \
         none, in its member `/policy/areas`."
    );
    let validation = with_scopes(vec![entry(specification())], &[]);
    assert_eq!(
        validation.errors.first().map(crate::Error::message),
        Some(
            "The commit scope of SPEC-0001 is not a scope of the policy: the policy of the \
             input declares none, in its member `/policy/scopes`."
        )
    );
}

#[test]
fn the_default_policy_names_neither_the_configuration_nor_the_input() {
    // Review of #551, B1: the default policy applies when neither the project nor the input
    // gives one, so its message names no key and no member; its lists are never empty.
    let refused = with(epic(), "area", json!("kernel"));
    let validation = validate(&read(linked(vec![entry(refused)])));
    let [error] = &validation.errors[..] else {
        panic!("{:?}", validation.errors);
    };
    assert_eq!(
        error.message(),
        "The area of EPIC-0001 is not an area of the policy."
    );
}
