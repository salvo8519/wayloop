//! The checks of each layer of the configuration (SPEC-0004 R34, R35, R36, R39), in one pass,
//! and the values each layer gives, by key. Each layer is read once; a lookup by key or by
//! variable uses the maps of [`Keys`], built once, so that the work stays linear in the size of
//! the layers.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};
use wayloop_schemas::KeptErrors;
use wayloop_schemas::commands::ConfigSource;
use wayloop_schemas::config::{
    ConfigFile, ConfigFileFormat, Environment, Layers, PERSONAL_SECTIONS, TomlType, VariableName,
};
use wayloop_schemas::validate::{Lines, ReadBound};
use wayloop_schemas::value::{Line, ProjectPath};

use super::environment::{Key, Keys};
use super::{
    CONFIG_NOT_PERSONAL, CONFIG_SCHEMA, CONFIG_VARIABLE_UNKNOWN, Schemas, USER_CONFIG_ABSENT,
};
use crate::artifacts::locations::{MAX_DOCUMENT_BYTES, MAX_NESTING, quoted};
use crate::command::COMMAND_INPUT;
use crate::command::bounds::counted_bytes;
use crate::schema::Schema;
use crate::schema::closest::closest;
use crate::state::config::PROJECT_FILE;
use crate::{Error, ErrorReport, INPUT_UNREADABLE, Pointer, Reason, Source};

/// A value that a layer gives for a key, with the pointer of its place in the layers and the
/// place in the project, for the project file.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Given {
    /// The value.
    pub value: Value,
    /// Its place in the layers, such as `/project/document/limits/attempts`.
    pub pointer: Pointer,
    /// Its place in the project, for the project file.
    pub location: Option<Source>,
}

/// The values one layer gives, by the index of their key.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Layer {
    /// The layer.
    pub source: ConfigSource,
    /// Its values.
    pub given: BTreeMap<usize, Given>,
}

/// The layers read, highest first, with the errors and the warnings found.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Read {
    /// The layers, flags first, project file last.
    pub layers: Vec<Layer>,
    /// The errors, in the order of the layers: project, user, environment, flags.
    pub errors: KeptErrors,
    /// The warnings.
    pub warnings: Vec<Error>,
}

/// The two files, which differ in their schema, their place in the project and their rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum File {
    Project,
    User,
}

impl File {
    const fn member(self) -> &'static str {
        match self {
            File::Project => "project",
            File::User => "user",
        }
    }

    const fn source(self) -> ConfigSource {
        match self {
            File::Project => ConfigSource::ProjectFile,
            File::User => ConfigSource::UserFile,
        }
    }

    /// The message of the file found and not opened (R34): only the project file is refused
    /// for a symbolic link, which is not followed.
    const fn unopened(self) -> &'static str {
        match self {
            File::Project => {
                "The project file wayloop.toml cannot be opened: it is a symbolic link, which is \
                 not followed, it is not a regular file, or the platform refused to open it."
            }
            File::User => {
                "The user file cannot be opened: it is not a regular file, or the platform \
                 refused to open it."
            }
        }
    }

    /// The place of the project file in the project, with `line` when it is known; none for the
    /// user file, whose path is absolute (section Configuration; R15).
    fn location(self, line: Option<Line>) -> Option<Source> {
        (self == File::Project).then(|| Source::File {
            file: ProjectPath::new(PROJECT_FILE),
            line,
        })
    }
}

/// The refusal of the layers the channel could not read, each with [`INPUT_UNREADABLE`] and the
/// reason `state`, before any layer is checked (R34, R35; R40, class 2): the files `project` and
/// `user` it found and did not open, at their entries, and the `variables` that are not text,
/// at `/environment`; none when it read every layer. An entry `unopened` that gives
/// another member is refused for it too, by the rules of an entry, once this class passed.
pub(super) fn unopened(
    project: Option<&ConfigFile>,
    user: Option<&ConfigFile>,
    variables: &[VariableName],
) -> Option<ErrorReport> {
    let refused = [(File::Project, project), (File::User, user)]
        .into_iter()
        .filter(|(_, entry)| entry.is_some_and(|e| e.format == ConfigFileFormat::Unopened))
        .map(|(which, _)| {
            let error = Error::new(
                INPUT_UNREADABLE,
                which.unopened(),
                Pointer::root().join(which.member()),
                Reason::State,
            );
            match which.location(None) {
                Some(location) => error.with_location(location),
                None => error,
            }
        });
    let mut errors = KeptErrors::default();
    for error in refused {
        errors.push(error);
    }
    // One error per variable that is not text, at the environment layer, naming the variable
    // and never its value (R35; #56, decided by the maintainer on 2026-12-21).
    for name in variables {
        push(&mut errors, || {
            Error::new(
                INPUT_UNREADABLE,
                format!(
                    "The variable {} is not Unicode text and cannot be read; its value is not \
                     shown.",
                    quoted(name.as_str())
                ),
                Pointer::root().join("environment"),
                Reason::State,
            )
        });
    }
    errors.into_report()
}

/// Every layer of `layers`, the user layer `user` in place of its own, checked under `schemas`.
pub(super) fn read(layers: &Layers, user: Option<&ConfigFile>, schemas: &Schemas) -> Read {
    let mut errors = KeptErrors::default();
    let mut warnings = Vec::new();
    let project = layers
        .project
        .as_ref()
        .map(|entry| file(File::Project, entry, schemas, &mut errors));
    let user = match user {
        Some(entry) if entry.format == ConfigFileFormat::Absent => {
            warnings.push(absent_user());
            None
        }
        Some(entry) => Some(file(File::User, entry, schemas, &mut errors)),
        None => None,
    };
    let environment = layers
        .environment
        .as_ref()
        .map(|variables| environment(variables, schemas, &mut errors, &mut warnings));
    let flags = layers
        .flags
        .as_ref()
        .map(|flags| self::flags(flags, schemas, &mut errors));
    let layers = [flags, environment, user, project]
        .into_iter()
        .flatten()
        .collect();
    Read {
        layers,
        errors,
        warnings,
    }
}

/// The warning of a user layer passed as absent, whose message names the missing variables.
fn absent_user() -> Error {
    Error::new(
        USER_CONFIG_ABSENT,
        "No place was found for the user file: XDG_CONFIG_HOME holds no absolute path and no \
         home folder holds an absolute path (HOME, or APPDATA on Windows); the user layer is \
         not read.",
        Pointer::root().join(File::User.member()),
        Reason::Missing,
    )
}

/// The values of the configuration file `entry`, with its errors appended to `errors`.
fn file(which: File, entry: &ConfigFile, schemas: &Schemas, errors: &mut KeptErrors) -> Layer {
    let at = Pointer::root().join(which.member());
    let mut layer = Layer {
        source: which.source(),
        given: BTreeMap::new(),
    };
    if !entry_rules(which, entry, &at, errors) {
        return layer;
    }
    match entry.format {
        ConfigFileFormat::Unreadable => {
            if let Some(error) = &entry.error {
                errors.push(unreadable(which, error, &at));
            }
        }
        ConfigFileFormat::Document => {
            let document = entry
                .document
                .as_ref()
                .map(|d| d.0.clone())
                .unwrap_or_default();
            let lines = entry.lines.as_ref();
            let under = at.join("document");
            let located = |pointer: &Pointer| which.location(line_of(lines, pointer));
            for foreign in entry.foreign_values.iter().flatten() {
                push(errors, || {
                    let error = Error::new(
                        CONFIG_SCHEMA,
                        foreign_message(foreign.toml_type),
                        foreign.pointer.clone(),
                        Reason::Type,
                    );
                    located_error(error, located(&foreign.pointer), &under)
                });
            }
            let (schema, document) = match which {
                File::Project => (&schemas.project, document),
                File::User => (
                    &schemas.user,
                    personal(document, &schemas.members, &under, errors),
                ),
            };
            let document = Value::Object(document);
            // A value without a JSON form is refused once, above: the null the runtime writes
            // in its place in a list is not reported again by the schema (R34).
            let foreign: BTreeSet<&Pointer> = entry
                .foreign_values
                .iter()
                .flatten()
                .map(|f| &f.pointer)
                .collect();
            push_schema_errors(schema, &document, &under, &located, &foreign, errors);
            for (index, key) in schemas.keys.all().iter().enumerate() {
                if let Some(value) = value_at(&document, key) {
                    let pointer = key.pointer();
                    layer.given.insert(
                        index,
                        Given {
                            value: value.clone(),
                            location: located(&pointer),
                            pointer: pointer.under(&under),
                        },
                    );
                }
            }
        }
        // An entry `unopened` is refused before the layers are read (`unopened`), and an entry
        // `absent` gives no value.
        ConfigFileFormat::Absent | ConfigFileFormat::Unopened => {}
    }
    layer
}

/// Keeps the error `build` gives while the list is not full, and only counts it once it is, so
/// that an error beyond the report is never built (#416).
fn push(errors: &mut KeptErrors, build: impl FnOnce() -> Error) {
    let kept: Result<(), core::convert::Infallible> = errors.push_with(|| Ok(build()));
    let Ok(()) = kept;
}

/// The message of a value of the TOML type `toml_type` that has no JSON form (R34).
fn foreign_message(toml_type: TomlType) -> String {
    match toml_type {
        TomlType::Float => {
            "The value is a TOML float that is not finite (nan or inf), which has no JSON form."
                .to_owned()
        }
        other => format!("The value is a TOML {other}, which has no JSON form."),
    }
}

/// The rules of an entry the schema cannot state (R34): only the members of its format, no
/// `lines` in the user file, and no format `absent` for the project file. Whether the entry
/// passed them.
fn entry_rules(which: File, entry: &ConfigFile, at: &Pointer, errors: &mut KeptErrors) -> bool {
    // The errors of this entry only: those of the layers before it, kept or counted, do not count.
    let before = (errors.kept().len(), errors.counted());
    if which == File::Project && entry.format == ConfigFileFormat::Absent {
        let expected = [
            ConfigFileFormat::Document,
            ConfigFileFormat::Unreadable,
            ConfigFileFormat::Unopened,
        ];
        errors.push(
            Error::new(
                COMMAND_INPUT,
                "The project file is never absent: an entry is given only for a file that exists.",
                at.join("format"),
                Reason::Enum,
            )
            .with_expected(expected.map(ConfigFileFormat::id)),
        );
    }
    let given = [
        ("document", entry.document.is_some()),
        ("error", entry.error.is_some()),
        ("foreign_values", entry.foreign_values.is_some()),
        ("lines", entry.lines.is_some()),
        ("reason", entry.reason.is_some()),
    ];
    let allowed = entry.format.members();
    for (member, _) in given.iter().filter(|(_, present)| *present) {
        let lines_of_user = which == File::User && *member == "lines";
        if lines_of_user || !allowed.contains(member) {
            let message = if lines_of_user {
                "The user file has no lines: its place is outside the project.".to_owned()
            } else {
                format!(
                    "The member `{member}` does not belong to the format `{}`.",
                    entry.format
                )
            };
            errors.push(
                Error::new(COMMAND_INPUT, message, at.join(member), Reason::Conflict)
                    .with_pointers([at.join("format")]),
            );
        }
    }
    (errors.kept().len(), errors.counted()) == before
}

/// The error of a file that did not parse (`syntax`, with its line and what the parser found)
/// or is beyond a bound of size (`length`, without a line), at the entry (R34).
fn unreadable(which: File, error: &wayloop_schemas::validate::ParseError, at: &Pointer) -> Error {
    let (reason, line, message) = match error.bound {
        Some(ReadBound::Document) => (
            Reason::Length,
            None,
            "The document of the file is beyond the bound of one document.".to_owned(),
        ),
        Some(_) => (
            Reason::Length,
            None,
            "The file is beyond a bound of size and was not read.".to_owned(),
        ),
        // What the parser found, quoted within the bound of a quote: a file holds no secret
        // (R34).
        None => (
            Reason::Syntax,
            Some(error.line),
            format!("The file is not valid TOML: {}.", quoted(&error.message)),
        ),
    };
    let refused = Error::new(CONFIG_SCHEMA, message, at.clone(), reason);
    match which.location(line) {
        Some(location) => refused.with_location(location),
        None => refused,
    }
}

/// `document` without its keys that are not personal, each refused with
/// [`CONFIG_NOT_PERSONAL`] and no `fix` (R7, R34): a member of the root of `config/project`,
/// `members`, that is not a personal section. Any other key is left to the schema of the user
/// file, which refuses it as unknown.
fn personal(
    document: Map<String, Value>,
    members: &BTreeSet<String>,
    under: &Pointer,
    errors: &mut KeptErrors,
) -> Map<String, Value> {
    let mut kept = Map::new();
    for (key, value) in document {
        if PERSONAL_SECTIONS.contains(&key.as_str()) {
            kept.insert(key, value);
        } else if members.contains(&key) {
            push(errors, || {
                Error::new(
                    CONFIG_NOT_PERSONAL,
                    "The user file sets a key of the project, which only wayloop.toml may set.",
                    under.join(&key),
                    Reason::Conflict,
                )
            });
        } else {
            kept.insert(key, value);
        }
    }
    kept
}

/// The errors of `document` against `schema`, with the code [`CONFIG_SCHEMA`], written from
/// `under`, each with its place in the project, but those at a pointer of `foreign`, the
/// values without a JSON form already refused.
fn push_schema_errors(
    schema: &Schema,
    document: &Value,
    under: &Pointer,
    located: &impl Fn(&Pointer) -> Option<Source>,
    foreign: &BTreeSet<&Pointer>,
    errors: &mut KeptErrors,
) {
    let (kept, counted) = schema.validate(document, CONFIG_SCHEMA).into_parts();
    for error in kept.into_iter().filter(|e| !foreign.contains(e.pointer())) {
        let location = located(error.pointer());
        errors.push(located_error(error, location, under));
    }
    // Counted errors were found after the schema's own list was full: they count once ours is.
    let _ = errors.omit(counted);
}

/// `error`, found in a document, with its place in the project and written from `under`.
fn located_error(error: Error, location: Option<Source>, under: &Pointer) -> Error {
    let error = match location {
        Some(location) => error.with_location(location),
        None => error,
    };
    error.under(under)
}

/// The place in the project of the value at `pointer` of the project file, whose lines are
/// `lines`: the file, with the line of the value or of the closest value above it, as the
/// errors of the file have it; for an error that a command finds later on a value in force
/// (`Places`; #540).
pub(super) fn project_location(lines: Option<&Lines>, pointer: &Pointer) -> Option<Source> {
    File::Project.location(line_of(lines, pointer))
}

/// The line of the value at `pointer` of the document, or of the closest value above it.
fn line_of(lines: Option<&Lines>, pointer: &Pointer) -> Option<Line> {
    wayloop_schemas::validate::line_of(&lines?.0, pointer.as_str(), MAX_NESTING)
}

/// The value of `key` in `document`, if given and not null.
fn value_at<'a>(document: &'a Value, key: &Key) -> Option<&'a Value> {
    let value = match &key.section {
        Some(section) => document.get(section)?.get(&key.member)?,
        None => document.get(&key.member)?,
    };
    (!value.is_null()).then_some(value)
}

/// The value of `text` for `key`: the text itself for a string, its JSON value otherwise; none
/// when the text is not JSON (R35).
fn read_text(key: &Key, text: &str) -> Option<Value> {
    if key.text {
        return Some(Value::String(text.to_owned()));
    }
    crate::parse_json(text.as_bytes()).ok()
}

/// The refusal of a text that does not read as the type of its key, at `pointer`, without
/// quoting the text (R21, R35).
fn not_of_type(pointer: Pointer) -> Error {
    Error::new(
        CONFIG_SCHEMA,
        "The text does not read as the type of its key.",
        pointer,
        Reason::Type,
    )
}

/// The refusal of a layer of text beyond [`MAX_DOCUMENT_BYTES`] counted bytes, at `pointer`
/// (R34).
fn oversized(pointer: Pointer) -> Error {
    Error::new(
        CONFIG_SCHEMA,
        format!("The layer takes more than {MAX_DOCUMENT_BYTES} counted bytes."),
        pointer,
        Reason::Length,
    )
}

/// The counted bytes of pairs of texts: each pair counts its two values and their bytes, as a
/// member of an object counts its key and its value ([`counted_bytes`]).
fn counted<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>) -> usize {
    pairs.fold(0usize, |total, (a, b)| {
        total.saturating_add(counted_bytes(2, a.len().saturating_add(b.len())))
    })
}

/// The values the variables give, each read under the schema of `config/project` as a document
/// of their keys; a variable that names no key is a warning (R35).
fn environment(
    variables: &Environment,
    schemas: &Schemas,
    errors: &mut KeptErrors,
    warnings: &mut Vec<Error>,
) -> Layer {
    let at = Pointer::root().join("environment");
    let mut layer = Layer {
        source: ConfigSource::Environment,
        given: BTreeMap::new(),
    };
    let variables = &variables.0;
    if counted(variables.iter().map(|(k, v)| (k.as_str(), v.as_str()))) > MAX_DOCUMENT_BYTES {
        errors.push(oversized(at));
        return layer;
    }
    let mut texts = Vec::new();
    for (name, text) in variables {
        let name = name.as_str();
        let pointer = at.join(name);
        let Some(index) = schemas.keys.by_variable(name) else {
            warnings.push(unknown_variable(name, &schemas.keys, pointer));
            continue;
        };
        texts.push((index, pointer, text.as_str()));
    }
    typed(&mut layer, &at, texts, schemas, errors);
    layer
}

/// The warning of a variable that names no key, with the closest name and never its value.
fn unknown_variable(name: &str, keys: &Keys, pointer: Pointer) -> Error {
    let warning = Error::new(
        CONFIG_VARIABLE_UNKNOWN,
        "The variable names no key of the configuration; its value is not read.",
        pointer,
        Reason::UnknownField,
    );
    match closest(name, keys.variables()) {
        Some(fix) => warning.with_fix(fix),
        None => warning,
    }
}

/// The values of `texts`, each `(key, pointer, text)`, read as the types of their keys: one
/// document of their keys checked by the schema of `config/project`, each error written at the
/// pointer of the text that gave the key, or at `layer_at`, the layer, when no key holds it.
fn typed(
    layer: &mut Layer,
    layer_at: &Pointer,
    texts: Vec<(usize, Pointer, &str)>,
    schemas: &Schemas,
    errors: &mut KeptErrors,
) {
    let mut document = Value::Object(Map::new());
    let mut places: BTreeMap<usize, Pointer> = BTreeMap::new();
    for (index, pointer, text) in texts {
        let Some(key) = schemas.keys.get(index) else {
            continue;
        };
        let Some(value) = read_text(key, text) else {
            push(errors, || not_of_type(pointer));
            continue;
        };
        insert(&mut document, key, value.clone());
        places.insert(index, pointer.clone());
        layer.given.insert(
            index,
            Given {
                value,
                pointer,
                location: None,
            },
        );
    }
    let (kept, counted) = schemas
        .project
        .validate(&document, CONFIG_SCHEMA)
        .into_parts();
    for error in kept {
        let index = schemas.keys.at(error.pointer());
        let place = index.and_then(|index| places.get(&index));
        let text = index
            .and_then(|i| schemas.keys.get(i))
            .is_some_and(|k| k.text);
        // The message of the schema may quote the value, which is never quoted (R21, R35): a
        // fixed message of the reason takes its place, `expected` is kept. An error whose key is
        // not found, which the document built from the keys never gives, points to the layer.
        let message = format!(
            "The text does not read as a value its key accepts (reason `{}`).",
            error.reason()
        );
        let moved = error
            .moved_to(place.unwrap_or(layer_at).clone())
            .with_message(message);
        // A value read as the text itself is the text: its fix can be written there. A value
        // read as JSON text has no fix that is the text to write (AGENTS.md, `fix`).
        errors.push(if text && place.is_some() {
            moved
        } else {
            moved.without_fix()
        });
    }
    let _ = errors.omit(counted);
}

/// Sets `value` at the place of `key` in `document`.
fn insert(document: &mut Value, key: &Key, value: Value) {
    let Some(root) = document.as_object_mut() else {
        return;
    };
    match &key.section {
        Some(section) => {
            let entry = root
                .entry(section.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            if let Some(members) = entry.as_object_mut() {
                members.insert(key.member.clone(), value);
            }
        }
        None => {
            root.insert(key.member.clone(), value);
        }
    }
}

/// The values the flags give, in the order given; a key given twice is refused at the second
/// (R39), an unknown key with the closest key in `fix`.
fn flags(
    flags: &[wayloop_schemas::config::Flag],
    schemas: &Schemas,
    errors: &mut KeptErrors,
) -> Layer {
    let at = Pointer::root().join("flags");
    let mut layer = Layer {
        source: ConfigSource::Flag,
        given: BTreeMap::new(),
    };
    if counted(flags.iter().map(|f| (f.key.as_str(), f.value.as_str()))) > MAX_DOCUMENT_BYTES {
        errors.push(oversized(at));
        return layer;
    }
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    let mut texts = Vec::new();
    for (i, flag) in flags.iter().enumerate() {
        let place = at.join_index(i);
        let Some(index) = schemas.keys.by_name(&flag.key) else {
            push(errors, || {
                let error = Error::new(
                    CONFIG_SCHEMA,
                    "The flag names no key of the configuration.",
                    place.join("key"),
                    Reason::UnknownField,
                );
                match closest(&flag.key, schemas.keys.names()) {
                    Some(fix) => error.with_fix(fix),
                    None => error,
                }
            });
            continue;
        };
        if !seen.insert(index) {
            push(errors, || {
                Error::new(
                    CONFIG_SCHEMA,
                    "The key is given by an earlier flag.",
                    place.join("key"),
                    Reason::Duplicate,
                )
            });
            continue;
        }
        texts.push((index, place.join("value"), flag.value.as_str()));
    }
    typed(&mut layer, &at, texts, schemas, errors);
    layer
}
