//! The resolution of the configuration (SPEC-0004 R33 to R36; section Configuration; plan, D7):
//! one pure function, [`resolve`], over the layers in the form of the input of `config show`
//! ([`Layers`]), in the one order of precedence of R36: flags, environment, user file with its
//! personal keys only, project file, defaults. The value of a key in a higher layer replaces the
//! whole value of that key in the lower ones, lists included.
//!
//! The runtime reads the files and the environment; the core decides everything else: the
//! checks of each layer (module `layers`), the defaults and the minimums, imported from the one
//! table of `genesis` (module `limits`), and the keys and their variables ([`environment`]). The
//! keys are read
//! from the schema of `config/project`, so that a member added to the type of the configuration
//! is a key, with its variable, without another list.

pub mod environment;
mod layers;
mod limits;
mod places;
mod resolve;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::num::NonZeroU64;
use std::sync::OnceLock;

use serde_json::Value;
use wayloop_schemas::commands::ConfigShowData;
use wayloop_schemas::commands::ConfigSource;
use wayloop_schemas::config::{ConfigFileFormat, Configuration, IgnoredErrors};
use wayloop_schemas::contract::{CONFIG_PROJECT, CONFIG_USER, Contract, Part};
use wayloop_schemas::tokens::SizeTokens;

use crate::schema::Schema;
use crate::{Code, Error, ErrorReport, FoundCode, Pointer};

pub use environment::{Collision, Key, Keys};
pub(crate) use places::Places;
pub use wayloop_schemas::config::{Flag, Layers};

/// The output budget when neither the context nor a layer gives one, in size tokens (R27).
pub const DEFAULT_OUTPUT_BUDGET: SizeTokens = SizeTokens::new(8_000);

/// The smallest output budget, in size tokens (R27): the engine checks it, not the schema.
pub const MIN_OUTPUT_BUDGET: SizeTokens = SizeTokens::new(256);

/// A layer of the configuration breaks its schema (section Errors).
pub const CONFIG_SCHEMA: Code = Code::new("config_schema");

/// The user file sets a key that is not personal; no `fix` (section Errors).
pub const CONFIG_NOT_PERSONAL: Code = Code::new("config_not_personal");

/// Warning: a variable that starts with `WAYLOOP_` names no key; `fix` is the closest name, the
/// value is never quoted (R35).
pub const CONFIG_VARIABLE_UNKNOWN: Code = Code::new("config_variable_unknown");

/// Warning: the channel found no place for the user file and passed the user layer as absent
/// (R36).
pub const USER_CONFIG_ABSENT: Code = Code::new("user_config_absent");

/// Warning: `version`, `steps` or `validate` ran without the user file, which was refused; `found`
/// is the number of errors the file would have given, the reason that of the first of them, and
/// no value is quoted (R36). One warning per file, never one per error.
pub const USER_CONFIG_IGNORED: FoundCode<IgnoredErrors> = FoundCode::new("user_config_ignored");

/// The schemas of the two configuration files, loaded, and the keys of the configuration, read
/// once from the schema of `config/project`.
#[derive(Debug, Clone)]
pub struct Schemas {
    project: Schema,
    user: Schema,
    keys: Keys,
    /// The members of the root of `config/project`: its sections and its root keys.
    members: BTreeSet<String>,
}

impl Schemas {
    /// The schemas of the current versions of `config/project` and `config/user`, embedded,
    /// loaded and indexed once for the process and shared by every call (AGENTS.md, one source:
    /// an index of identifiers is built once).
    ///
    /// # Errors
    ///
    /// The internal error that says why a snapshot is not embedded or cannot be loaded, or
    /// why its keys have no unique variables; the same error at every call.
    pub fn embedded() -> Result<&'static Self, Box<Error>> {
        static EMBEDDED: OnceLock<Result<Schemas, Box<Error>>> = OnceLock::new();
        EMBEDDED
            .get_or_init(Self::load_embedded)
            .as_ref()
            .map_err(Clone::clone)
    }

    /// The schemas of the current versions of `config/project` and `config/user`, loaded from
    /// their embedded snapshots.
    fn load_embedded() -> Result<Self, Box<Error>> {
        let text = |contract: &Contract| -> Result<Value, Box<Error>> {
            let path = contract.path(Part::Schema, contract.version);
            let snapshot = contract
                .embedded(Part::Schema, contract.version)
                .ok_or_else(|| Error::internal(format!("The schema {path} is not embedded.")))?;
            serde_json::from_str(snapshot.text).map_err(|e| {
                Box::new(Error::internal(format!(
                    "The schema {path} is not JSON: {e}."
                )))
            })
        };
        Self::new(&text(&CONFIG_PROJECT)?, &text(&CONFIG_USER)?)
    }

    /// The schemas `project` and `user`, and the keys of `project`.
    ///
    /// # Errors
    ///
    /// The internal error that says why a schema cannot be loaded, or why its keys have no
    /// unique variables.
    pub fn new(project: &Value, user: &Value) -> Result<Self, Box<Error>> {
        let load = |schema: &Value| {
            Schema::load(schema).map_err(|e| {
                Box::new(Error::internal(format!(
                    "A schema of the configuration cannot be loaded: {e}."
                )))
            })
        };
        let keys = Keys::from_schema(project).map_err(|e| {
            Box::new(Error::internal(format!(
                "The keys of the configuration have no unique variables: {e}."
            )))
        })?;
        let members = project
            .get("properties")
            .and_then(Value::as_object)
            .map(|p| p.keys().cloned().collect())
            .unwrap_or_default();
        Ok(Self {
            project: load(project)?,
            user: load(user)?,
            keys,
            members,
        })
    }

    /// The keys of the configuration.
    #[must_use]
    pub const fn keys(&self) -> &Keys {
        &self.keys
    }
}

/// The effective configuration, with the warnings of its layers.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    /// Every key with a value and its source, and the keys without one (R33).
    pub data: ConfigShowData,
    /// The warnings: variables that name no key, the absent user layer.
    pub warnings: Vec<Error>,
    /// Where the layers give each key in force, for the errors a command finds on its value.
    pub(crate) places: Places,
}

/// A configuration refused: its errors, in the order found, and the warnings found before.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    /// The errors.
    pub report: ErrorReport,
    /// The warnings.
    pub warnings: Vec<Error>,
}

/// The configuration of `layers`, layers that passed the input schema of `config show`,
/// resolved under `schemas` (R36): every error of every layer in one pass, in the order of the
/// layers (project, user, environment, flags), then, when every layer passed, the checks of the
/// effective values (the names of secrets, the minimum of the output budget and the minimums of
/// the limits and budgets).
///
/// # Errors
///
/// The [`Refusal`] of the configuration.
pub fn resolve(layers: &Layers, schemas: &Schemas) -> Result<Resolution, Box<Refusal>> {
    resolved(layers, schemas, true)
}

/// [`resolve`], with the user layer of `layers` or without it. A file the channel could not open
/// is refused with `input_unreadable` before any layer is checked (R40, class 2).
fn resolved(
    layers: &Layers,
    schemas: &Schemas,
    with_user: bool,
) -> Result<Resolution, Box<Refusal>> {
    let user = layers.user.as_ref().filter(|_| with_user);
    let variables = layers.unreadable_variables.as_deref().unwrap_or_default();
    if let Some(report) = layers::unopened(layers.project.as_ref(), user, variables) {
        return Err(Box::new(Refusal {
            report,
            warnings: Vec::new(),
        }));
    }
    let layers::Read {
        layers: given,
        mut errors,
        warnings,
    } = layers::read(layers, user, schemas);
    if errors.is_empty() {
        resolve::check(&given, &schemas.keys, &mut errors);
    }
    match errors.into_report() {
        Some(report) => Err(Box::new(Refusal { report, warnings })),
        None => Ok(Resolution {
            data: resolve::data(&given, &schemas.keys),
            warnings,
            places: Places::of(&given, &schemas.keys, layers.project.as_ref()),
        }),
    }
}

/// What class 2 of R40 lets through: the warnings of the layers, whether their effective
/// configuration sets read-only mode (`channel.read_only`, R25), which the context overrides,
/// and the effective configuration, which a command that records it reads (`init`, #5).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Checked {
    /// The warnings of the layers, in the order found.
    pub(crate) warnings: Vec<Error>,
    /// Whether `channel.read_only` is true in the effective configuration.
    pub(crate) read_only: bool,
    /// The effective configuration: every key with its value and its source.
    pub(crate) data: ConfigShowData,
    /// Where the layers give each key in force.
    pub(crate) places: Places,
}

/// The effective configuration that a command reads, with the places of its values in the
/// layers, so that an error on a value points where it is given (SPEC-0004 R36; #540).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Effective {
    /// Every key with its value and its source.
    pub(crate) data: ConfigShowData,
    /// Where the layers give each key in force.
    pub(crate) places: Places,
}

/// The configuration given to a command other than `config show` as the layers argument of the
/// entry point (the fifth of plan D6 once T7 adds the ledger; the last today), checked at class
/// 2 of R40: the warnings of its layers with the read-only mode they set, or its refusal. When
/// `ignores_user_file` holds (`version`, `steps` and `validate`, R36) and the user file alone is
/// refused, the layers are resolved again without it, with one warning
/// [`USER_CONFIG_IGNORED`] first; the user file alone is resolved apart, so that `found` counts
/// its own errors only.
///
/// # Errors
///
/// The [`Refusal`] of the configuration; a failure of the engine, when the embedded schemas
/// cannot be loaded, as a refusal whose report holds the internal error.
pub(crate) fn checked(layers: &Layers, ignores_user_file: bool) -> Result<Checked, Box<Refusal>> {
    let schemas = Schemas::embedded().map_err(|failure| {
        Box::new(Refusal {
            report: ErrorReport::single(*failure),
            warnings: Vec::new(),
        })
    })?;
    let refusal = match resolve(layers, schemas) {
        Ok(resolution) => return Ok(Checked::of(resolution, schemas)),
        Err(refusal) => refusal,
    };
    let user = layers
        .user
        .as_ref()
        .filter(|entry| ignores_user_file && entry.format != ConfigFileFormat::Absent);
    let Some(user) = user else {
        return Err(refusal);
    };
    let alone = Layers {
        user: Some(user.clone()),
        ..Layers::default()
    };
    let Err(of_user) = resolve(&alone, schemas) else {
        return Err(refusal);
    };
    let ignored = ignored(&of_user.report);
    match resolved(layers, schemas, false) {
        Ok(resolution) => {
            let mut checked = Checked::of(resolution, schemas);
            checked.warnings.insert(0, ignored);
            Ok(checked)
        }
        Err(mut refusal) => {
            refusal.warnings.insert(0, ignored);
            Err(refusal)
        }
    }
}

impl Checked {
    /// The warnings of `resolution` and the read-only mode of its configuration.
    fn of(resolution: Resolution, schemas: &Schemas) -> Self {
        Self {
            read_only: limits::read_only(&resolution.data, &schemas.keys),
            warnings: resolution.warnings,
            data: resolution.data,
            places: resolution.places,
        }
    }
}

/// Whether `layers` hold a project file, `wayloop.toml`, whatever its form: the one test of it
/// (`init` writes the guide project file when there is none; #5).
#[must_use]
pub fn has_project_file(layers: &Layers) -> bool {
    layers.project.is_some()
}

/// The name of the key of `member` in `section`, or at the root when `section` is none, as
/// `config show` spells it, read from the one index of the keys.
///
/// # Errors
///
/// A failure of the engine when no key of the configuration has that section and member.
pub(crate) fn key_name(section: Option<&str>, member: &str) -> Result<String, Box<Error>> {
    Schemas::embedded()?
        .keys()
        .all()
        .iter()
        .find(|k| k.section.as_deref() == section && k.member == member)
        .map(|k| k.name.clone())
        .ok_or_else(|| {
            Box::new(Error::internal(format!(
                "No key of the configuration is {}.",
                section.map_or_else(|| member.to_owned(), |s| format!("{s}.{member}"))
            )))
        })
}

/// The configuration that the layers give in `data`, an effective configuration, without the
/// values of the defaults: the one type of `wayloop.toml` (plan, D7), whose keys left out take
/// their default where the configuration is recorded and are listed there (`genesis`, SPEC-0002
/// R53). Each key is placed by its section and its member, read from the one index of the keys.
///
/// # Errors
///
/// A failure of the engine when a key of `data` is not a key of the configuration, or the
/// values do not read as the type: the resolution checked both.
pub fn given(data: &ConfigShowData) -> Result<Configuration, Box<Error>> {
    let keys = Schemas::embedded()?.keys();
    let mut document = serde_json::Map::new();
    for value in data
        .values
        .iter()
        .filter(|v| v.source != ConfigSource::Default)
    {
        let key = keys
            .by_name(&value.key)
            .and_then(|index| keys.get(index))
            .ok_or_else(|| {
                Error::internal(format!(
                    "The effective configuration holds {}, which is not a key.",
                    value.key
                ))
            })?;
        let slot = match &key.section {
            Some(section) => document
                .entry(section.clone())
                .or_insert_with(|| Value::Object(serde_json::Map::new()))
                .as_object_mut()
                .ok_or_else(|| Error::internal("A section of the configuration is not a table."))?,
            None => &mut document,
        };
        slot.insert(key.member.clone(), value.value.clone());
    }
    serde_json::from_value(Value::Object(document)).map_err(|e| {
        Box::new(Error::internal(format!(
            "The effective configuration does not read as its type: {e}."
        )))
    })
}

/// The warning of a user file ignored for `report`, its errors: their number, those beyond the
/// list included, and the reason of the first; no value quoted (R36).
fn ignored(report: &ErrorReport) -> Error {
    let listed = u64::try_from(report.errors().count()).unwrap_or(u64::MAX);
    let count = listed.saturating_add(report.omitted().get());
    let count = IgnoredErrors::new(NonZeroU64::new(count).unwrap_or(NonZeroU64::MIN));
    USER_CONFIG_IGNORED.error(
        "The user file was refused and is not read: the command runs without it. Run \
         `wayloop config show` to see its errors.",
        Pointer::root().join("user"),
        report.first().reason(),
        &count,
    )
}
