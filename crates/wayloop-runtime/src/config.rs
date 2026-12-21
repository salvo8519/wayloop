//! The configuration files and the environment of the configuration, read into its layers
//! (SPEC-0004 R7, R34 to R36; section Configuration). The runtime finds and reads; the core
//! decides everything else on the layers it is given.
//!
//! - The project file is `wayloop.toml` at the root of the project. A symbolic link in its place
//!   is not followed, and a link, or something other than a regular file, is passed as an entry
//!   `unopened`, which the core refuses with `input_unreadable` and the reason `state`.
//! - The user file is `$XDG_CONFIG_HOME/wayloop/config.toml` when that variable holds an
//!   absolute path, and otherwise `~/.config/wayloop/config.toml`, or
//!   `%APPDATA%\wayloop\config.toml` on Windows ([`user_place`]). It is a person's file: a link
//!   to it is followed. When no place is found, the user layer is passed as `absent` with the
//!   reason `no_home`.
//! - Each file is read within `MAX_FILE_BYTES` and parsed as TOML within `MAX_DOCUMENT_BYTES`
//!   counted bytes and `MAX_NESTING` levels (module `toml`); a file that does not exist is no
//!   layer.
//! - The environment layer holds every variable whose name starts with `WAYLOOP_`, and no other
//!   (R35); a variable of that name whose name or value is not Unicode text is passed by its
//!   name only, in `unreadable_variables`, never its value, and the core refuses it (#56,
//!   decided by the maintainer on 2026-12-21).

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use wayloop_core::artifacts::locations::{MAX_DOCUMENT_BYTES, MAX_FILE_BYTES};
use wayloop_core::state::config::PROJECT_FILE;
use wayloop_schemas::config::{
    AbsentReason, ConfigFile, ConfigFileFormat, Environment, Flag, Layers, VARIABLE_PREFIX,
    VariableName,
};
use wayloop_schemas::validate::{FreeDocument, ParseError};

use crate::project::{Budget, Reach, reach, read, text};
use crate::regular::FinalLink;

/// The variable that names the folder of the user configuration when it holds an absolute path.
pub const XDG_CONFIG_HOME: &str = "XDG_CONFIG_HOME";

/// The variable of the home folder on platforms other than Windows.
pub const HOME: &str = "HOME";

/// The variable of the folder of the configuration of applications on Windows.
pub const APPDATA: &str = "APPDATA";

/// The folder of the user configuration of Wayloop, below the folder of the configuration.
const USER_FOLDER: &str = "wayloop";

/// The name of the user file in its folder.
const USER_FILE: &str = "config.toml";

/// Where the user file is, as the variables of the process place it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserPlace {
    /// The path of the user file, which may not exist.
    At(PathBuf),
    /// No place: `$XDG_CONFIG_HOME` holds no absolute path and no home folder is set.
    NoHome,
}

/// The place of the user file, from the variables `var` gives (section Configuration):
/// `$XDG_CONFIG_HOME/wayloop/config.toml` when that variable holds an absolute path, otherwise
/// `$HOME/.config/wayloop/config.toml`, or `%APPDATA%\wayloop\config.toml` when `windows`
/// holds. A home folder that is empty or not an absolute path is not set.
pub fn user_place(var: impl Fn(&str) -> Option<OsString>, windows: bool) -> UserPlace {
    let absolute = |name: &str| {
        var(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let folder = absolute(XDG_CONFIG_HOME).or_else(|| {
        if windows {
            absolute(APPDATA)
        } else {
            absolute(HOME).map(|home| home.join(".config"))
        }
    });
    match folder {
        Some(folder) => UserPlace::At(folder.join(USER_FOLDER).join(USER_FILE)),
        None => UserPlace::NoHome,
    }
}

/// The layers read, with a note for a person for each file that was not opened: its path and
/// why, for standard error, never for the envelope (SPEC-0004 R15).
#[derive(Debug, Clone, PartialEq)]
pub struct Gathered {
    /// The layers, in the form of the input of `config show`.
    pub layers: Layers,
    /// One line per file not opened.
    pub notes: Vec<String>,
}

/// Whether `name` is the name of a variable of the configuration: it starts with `WAYLOOP_`
/// (R35). The one test of the name, for the command line, which keeps only these variables, and
/// for the tests, which remove them.
#[must_use]
pub fn is_configuration_variable(name: &OsStr) -> bool {
    name.as_encoded_bytes()
        .starts_with(VARIABLE_PREFIX.as_bytes())
}

/// The layers of the configuration of the project at `root`: its project file, the user file at
/// `user`, the variables of `variables` that start with `WAYLOOP_`, and `flags`, the values of
/// `--set` in the order given.
pub fn gather(
    root: &Path,
    user: &UserPlace,
    variables: impl IntoIterator<Item = (OsString, OsString)>,
    flags: Vec<Flag>,
) -> Gathered {
    let Variables {
        readable,
        unreadable,
    } = environment(variables);
    let mut notes = Vec::new();
    let project = project_file(root, &mut notes);
    let user = user_file(user, &mut notes);
    Gathered {
        layers: Layers {
            project,
            user,
            environment: (!readable.0.is_empty()).then_some(readable),
            flags: (!flags.is_empty()).then_some(flags),
            unreadable_variables: (!unreadable.is_empty()).then_some(unreadable),
        },
        notes,
    }
}

/// The variables of the configuration read from the process.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Variables {
    /// Every variable of the configuration whose name and value are text.
    pub readable: Environment,
    /// The names of the others, a part that is not text replaced; their values are not kept.
    pub unreadable: Vec<VariableName>,
}

/// The variables of `variables` whose name starts with `WAYLOOP_`, and no other (R35), those
/// whose name or value is not Unicode text by name only.
pub fn environment(variables: impl IntoIterator<Item = (OsString, OsString)>) -> Variables {
    let mut kept = Variables::default();
    for (name, value) in variables {
        if !is_configuration_variable(&name) {
            continue;
        }
        match (name.to_str(), value.into_string()) {
            (Some(text), Ok(value)) => {
                kept.readable.0.insert(VariableName::new(text), value);
            }
            _ => kept
                .unreadable
                .push(VariableName::new(name.to_string_lossy())),
        }
    }
    kept
}

/// The entry of the project file at `root`, none when there is none; a note in `notes` when it
/// is not opened.
fn project_file(root: &Path, notes: &mut Vec<String>) -> Option<ConfigFile> {
    let mut unopened = |why: String| {
        notes.push(format!("{PROJECT_FILE}: {why}"));
        Some(entry(ConfigFileFormat::Unopened))
    };
    match reach(root, PROJECT_FILE, fs::Metadata::is_file) {
        Ok(Reach::Real) => {}
        Ok(Reach::Missing) => return None,
        Ok(Reach::Link) => return unopened("a symbolic link, which is not followed".to_owned()),
        Ok(Reach::Other) => return unopened("not a regular file".to_owned()),
        Err(error) => return unopened(error.error().to_string()),
    }
    match file(&root.join(PROJECT_FILE), FinalLink::Refuse, true) {
        Ok(found) => found,
        Err(error) => unopened(error.to_string()),
    }
}

/// The entry of the user file at `place`: `absent` with `no_home` when there is no place, none
/// when there is no file; a note in `notes` when it is not opened.
fn user_file(place: &UserPlace, notes: &mut Vec<String>) -> Option<ConfigFile> {
    let path = match place {
        UserPlace::At(path) => path,
        UserPlace::NoHome => {
            return Some(ConfigFile {
                reason: Some(AbsentReason::NoHome),
                ..entry(ConfigFileFormat::Absent)
            });
        }
    };
    match file(path, FinalLink::Follow, false) {
        Ok(found) => found,
        Err(error) => {
            notes.push(format!("{}: {error}", path.display()));
            Some(entry(ConfigFileFormat::Unopened))
        }
    }
}

/// The entry of the configuration file at `path`, opened with `link`, with the lines of its
/// values when `with_lines` holds; none when it does not exist.
///
/// # Errors
///
/// The error of the platform when the file exists and cannot be opened or read, a file that is
/// not a regular file included.
fn file(path: &Path, link: FinalLink, with_lines: bool) -> io::Result<Option<ConfigFile>> {
    let content = match read(path, &Budget::new(MAX_FILE_BYTES), link) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let parsed = text(content).and_then(|text| crate::toml::parse(&text, MAX_DOCUMENT_BYTES));
    Ok(Some(match parsed {
        Ok(parsed) => ConfigFile {
            document: Some(FreeDocument(parsed.document)),
            lines: with_lines.then_some(parsed.lines),
            foreign_values: (!parsed.foreign.is_empty()).then_some(parsed.foreign),
            ..entry(ConfigFileFormat::Document)
        },
        Err(error) => unreadable(error),
    }))
}

/// The entry of a file that did not parse, or is beyond a bound of size.
fn unreadable(error: ParseError) -> ConfigFile {
    ConfigFile {
        error: Some(error),
        ..entry(ConfigFileFormat::Unreadable)
    }
}

/// An entry of `format` with no other member.
const fn entry(format: ConfigFileFormat) -> ConfigFile {
    ConfigFile {
        format,
        document: None,
        lines: None,
        foreign_values: None,
        error: None,
        reason: None,
    }
}

#[cfg(test)]
mod tests;
