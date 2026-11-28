//! Tests of the areas stage (SPEC-0001 T18: R21; AC30 for the default policy).

// The helpers take JSON values by value so that a test reads as the document it builds.
#![allow(clippy::needless_pass_by_value)]

use serde_json::{Value, json};
use wayloop_schemas::examples::{epic, task};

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
