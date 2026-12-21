//! Tests of the places of the configuration files and of the environment layer (SPEC-0004 R35,
//! R36; section Configuration; tasks, T3).

use std::ffi::OsString;
use std::path::PathBuf;

use wayloop_schemas::config::VariableName;

use super::{UserPlace, environment, is_configuration_variable, user_place};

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
    let kept = environment(given).readable;
    let names: Vec<&str> = kept.0.keys().map(VariableName::as_str).collect();
    assert_eq!(names, ["WAYLOOP_", "WAYLOOP_LIMITS_ATTEMPTS"]);
    assert_eq!(
        kept.0.values().next().map(String::as_str),
        Some("empty name")
    );
    assert!(is_configuration_variable(
        OsString::from("WAYLOOP_X").as_os_str()
    ));
    assert!(!is_configuration_variable(
        OsString::from("wayloop_x").as_os_str()
    ));
}

#[cfg(unix)]
#[test]
fn a_variable_of_the_configuration_that_is_not_text_is_passed_by_name_only() {
    // R35 (#56, decided by the maintainer on 2026-12-21): the channel passes the condition by
    // the name of the variable and never its value; the core refuses it.
    use std::os::unix::ffi::OsStringExt as _;
    let value = OsString::from_vec(b"x9secret\xff".to_vec());
    let name = OsString::from_vec(b"WAYLOOP_X\xff".to_vec());
    let read = environment([
        (OsString::from("WAYLOOP_PROJECT_NAME"), value),
        (name, OsString::from("x9secret")),
        (
            OsString::from("WAYLOOP_LIMITS_ATTEMPTS"),
            OsString::from("4"),
        ),
    ]);
    let names: Vec<&str> = read.unreadable.iter().map(VariableName::as_str).collect();
    assert_eq!(names, ["WAYLOOP_PROJECT_NAME", "WAYLOOP_X\u{fffd}"]);
    assert_eq!(read.readable.0.len(), 1);
    assert!(!format!("{read:?}").contains("x9secret"));
    // Another variable that is not text is not one of the configuration: left out.
    let other = OsString::from_vec(vec![0xff]);
    assert_eq!(
        environment([(OsString::from("LANG"), other)]),
        super::Variables::default()
    );
}
