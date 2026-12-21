//! Tests of the places of the configuration files and of the environment layer (SPEC-0004 R35,
//! R36; section Configuration; tasks, T3).

use std::ffi::OsString;
use std::path::PathBuf;

use wayloop_schemas::config::VariableName;

use super::{UserPlace, VariableNotText, environment, user_place};

/// The lookup of the variables `set`, as the process would give them.
fn vars(set: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
    let set: Vec<(String, OsString)> = set
        .iter()
        .map(|(k, v)| ((*k).to_owned(), OsString::from(v)))
        .collect();
    move |name| set.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
}

fn at(path: &str) -> UserPlace {
    UserPlace::At(PathBuf::from(path))
}

#[cfg(unix)]
#[test]
fn the_user_file_is_under_xdg_config_home_when_absolute_else_under_the_home_folder() {
    // T3, section Configuration.
    let both = vars(&[("XDG_CONFIG_HOME", "/xdg"), ("HOME", "/home/a")]);
    assert_eq!(user_place(&both, false), at("/xdg/wayloop/config.toml"));
    let relative = vars(&[("XDG_CONFIG_HOME", "xdg"), ("HOME", "/home/a")]);
    assert_eq!(
        user_place(&relative, false),
        at("/home/a/.config/wayloop/config.toml")
    );
    let home = vars(&[("HOME", "/home/a"), ("APPDATA", "/appdata")]);
    assert_eq!(
        user_place(&home, false),
        at("/home/a/.config/wayloop/config.toml")
    );
}

#[cfg(unix)]
#[test]
fn on_windows_the_user_file_is_under_appdata_when_xdg_config_home_is_not_absolute() {
    // T3, section Configuration: `%APPDATA%\wayloop\config.toml`, `$XDG_CONFIG_HOME` first as
    // on every platform. The paths are written as Unix paths, absolute where the test runs.
    let appdata = vars(&[("HOME", "/home/a"), ("APPDATA", "/appdata")]);
    assert_eq!(
        user_place(&appdata, true),
        at("/appdata/wayloop/config.toml")
    );
    let xdg = vars(&[("XDG_CONFIG_HOME", "/xdg"), ("APPDATA", "/appdata")]);
    assert_eq!(user_place(&xdg, true), at("/xdg/wayloop/config.toml"));
    assert_eq!(
        user_place(vars(&[("HOME", "/home/a")]), true),
        UserPlace::NoHome
    );
}

#[test]
fn neither_variable_nor_home_folder_gives_no_place() {
    // T3, R36: the user layer is then passed as absent with `no_home`.
    for set in [
        &[][..],
        &[("XDG_CONFIG_HOME", "relative"), ("HOME", "")][..],
        &[("HOME", "relative/home")][..],
    ] {
        assert_eq!(user_place(vars(set), false), UserPlace::NoHome, "{set:?}");
    }
}

#[test]
fn only_the_variables_that_start_with_wayloop_reach_the_engine() {
    // T3, R35.
    let given = [
        ("WAYLOOP_LIMITS_ATTEMPTS", "4"),
        ("PATH", "/bin"),
        ("wayloop_lower", "x"),
        ("XWAYLOOP_", "x"),
        ("WAYLOOP_", "empty name"),
        ("HOME", "/home/a"),
    ]
    .map(|(k, v)| (OsString::from(k), OsString::from(v)));
    let kept = environment(given).unwrap();
    let names: Vec<&str> = kept.0.keys().map(VariableName::as_str).collect();
    assert_eq!(names, ["WAYLOOP_", "WAYLOOP_LIMITS_ATTEMPTS"]);
    assert_eq!(
        kept.0.values().next().map(String::as_str),
        Some("empty name")
    );
}

#[cfg(unix)]
#[test]
fn a_variable_of_the_configuration_that_is_not_text_is_named_and_its_value_never_kept() {
    // T3: its value is never passed nor quoted; its name is reported.
    use std::os::unix::ffi::OsStringExt as _;
    let value = OsString::from_vec(vec![b'x', 0xff]);
    let refused = environment([(OsString::from("WAYLOOP_PROJECT_NAME"), value)]).unwrap_err();
    assert_eq!(
        refused,
        VariableNotText {
            name: "WAYLOOP_PROJECT_NAME".to_owned()
        }
    );
    // Another variable that is not text is not one of the configuration: left out.
    let other = OsString::from_vec(vec![0xff]);
    assert!(
        environment([(OsString::from("LANG"), other)])
            .unwrap()
            .0
            .is_empty()
    );
}
