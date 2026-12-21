//! The configuration files read from disk into the layers of the configuration (SPEC-0004 R7,
//! R34, R36; tasks, T3).
// A test stops at the line that failed.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the tests write the files the runtime reads"
)]

use std::ffi::OsString;
use std::path::Path;

use serde_json::{Value, json};
use wayloop_core::artifacts::locations::MAX_FILE_BYTES;
use wayloop_runtime::config::{Gathered, UserPlace, gather};
use wayloop_runtime::test_support::TempProject;
use wayloop_schemas::config::Flag;

/// The layers of the project at `root` with the user file at `user`, written as JSON, and the
/// notes for a person.
fn read(root: &Path, user: &UserPlace) -> (Value, Vec<String>) {
    let Gathered { layers, notes } = gather(root, user, Vec::new(), Vec::new()).unwrap();
    (serde_json::to_value(layers).unwrap(), notes)
}

/// A place of the user file that does not exist.
fn nowhere(project: &TempProject) -> UserPlace {
    UserPlace::At(project.root().join("no-user/config.toml"))
}

#[test]
fn the_project_file_is_read_as_a_document_with_its_lines() {
    let project = TempProject::new(
        "config-project",
        &[(
            "wayloop.toml",
            b"[limits]\nattempts = 3\nlease_minutes = 2026-12-21\n",
        )],
    );
    let (layers, notes) = read(project.root(), &nowhere(&project));
    assert_eq!(
        layers,
        json!({"project": {
            "format": "document",
            "document": {"limits": {"attempts": 3}},
            "lines": {"/limits": 1, "/limits/attempts": 2, "/limits/lease_minutes": 3},
            "foreign_values": [{"pointer": "/limits/lease_minutes", "toml_type": "local_date"}]
        }})
    );
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn no_file_gives_no_layer() {
    let project = TempProject::new("config-none", &[]);
    let (layers, _) = read(project.root(), &nowhere(&project));
    assert_eq!(layers, json!({}));
}

#[test]
fn a_project_file_larger_than_the_bound_is_unreadable_for_the_bound_of_a_file() {
    // T3, AC32: the core reports it as `length`, without a line.
    let large = vec![b'#'; MAX_FILE_BYTES + 1];
    let project = TempProject::new("config-large", &[("wayloop.toml", &large)]);
    let (layers, _) = read(project.root(), &nowhere(&project));
    assert_eq!(layers["project"]["format"], "unreadable");
    assert_eq!(layers["project"]["error"]["bound"], "file");
}

#[test]
fn a_project_file_that_is_not_toml_or_not_utf8_is_unreadable_with_its_line() {
    for (text, line) in [(&b"a = 1\nb =\n"[..], 2), (&b"a = 1\n\xff\n"[..], 2)] {
        let project = TempProject::new("config-syntax", &[("wayloop.toml", text)]);
        let (layers, _) = read(project.root(), &nowhere(&project));
        assert_eq!(layers["project"]["format"], "unreadable", "{text:?}");
        assert_eq!(layers["project"]["error"]["line"], line, "{text:?}");
        assert!(layers["project"]["error"].get("bound").is_none());
    }
}

#[cfg(unix)]
#[test]
fn a_project_file_that_is_a_link_or_not_a_regular_file_is_not_opened() {
    // T3, R34, AC32: a symbolic link is not followed for wayloop.toml; the entry is `unopened`
    // and the note for a person names the file.
    let project = TempProject::new("config-link", &[("real.toml", b"[limits]\n")]);
    std::os::unix::fs::symlink("real.toml", project.root().join("wayloop.toml")).unwrap();
    let (layers, notes) = read(project.root(), &nowhere(&project));
    assert_eq!(layers, json!({"project": {"format": "unopened"}}));
    assert_eq!(notes.len(), 1);
    assert!(notes[0].starts_with("wayloop.toml: "), "{notes:?}");
    let folder = TempProject::new("config-folder", &[("wayloop.toml/x", b"")]);
    let (layers, _) = read(folder.root(), &nowhere(&folder));
    assert_eq!(layers, json!({"project": {"format": "unopened"}}));
}

#[cfg(unix)]
#[test]
fn the_user_file_is_read_through_a_link_and_without_lines() {
    // T3, R34: a person's file, as the file of `--input`, is followed.
    let project = TempProject::new(
        "config-user",
        &[("home/real.toml", b"[channel]\nread_only = true\n")],
    );
    let folder = project.root().join("home/wayloop");
    std::fs::create_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink(
        project.root().join("home/real.toml"),
        folder.join("config.toml"),
    )
    .unwrap();
    let place = UserPlace::At(folder.join("config.toml"));
    let (layers, notes) = read(project.root(), &place);
    assert_eq!(
        layers,
        json!({"user": {"format": "document", "document": {"channel": {"read_only": true}}}})
    );
    assert!(notes.is_empty());
    // A folder in place of the user file is not opened, and its note names its path.
    let place = UserPlace::At(project.root().join("home"));
    let (layers, notes) = read(project.root(), &place);
    assert_eq!(layers, json!({"user": {"format": "unopened"}}));
    assert!(notes[0].contains("home"), "{notes:?}");
}

#[test]
fn no_place_for_the_user_file_gives_the_user_layer_absent_with_no_home() {
    // T3, R36.
    let project = TempProject::new("config-no-home", &[]);
    let (layers, _) = read(project.root(), &UserPlace::NoHome);
    assert_eq!(
        layers,
        json!({"user": {"format": "absent", "reason": "no_home"}})
    );
}

#[test]
fn the_variables_and_the_flags_are_layers_in_the_form_of_the_input_of_config_show() {
    let project = TempProject::new("config-env", &[]);
    let variables = [("WAYLOOP_LIMITS_ATTEMPTS", "4"), ("PATH", "/bin")]
        .map(|(k, v)| (OsString::from(k), OsString::from(v)));
    let flags = vec![Flag {
        key: "limits.attempts".to_owned(),
        value: "5".to_owned(),
    }];
    let gathered = gather(project.root(), &nowhere(&project), variables, flags).unwrap();
    assert_eq!(
        serde_json::to_value(gathered.layers).unwrap(),
        json!({
            "environment": {"WAYLOOP_LIMITS_ATTEMPTS": "4"},
            "flags": [{"key": "limits.attempts", "value": "5"}]
        })
    );
}
