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
mod resolve;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use serde_json::Value;
use wayloop_schemas::commands::ConfigShowData;
use wayloop_schemas::contract::{CONFIG_PROJECT, CONFIG_USER, Contract, Part};
use wayloop_schemas::tokens::SizeTokens;

use crate::schema::Schema;
use crate::{Code, Error, ErrorReport};

pub use environment::{Collision, Key, Keys};
pub use wayloop_schemas::config::Layers;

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
    /// The schemas of the current versions of `config/project` and `config/user`, embedded.
    ///
    /// # Errors
    ///
    /// The internal error that says why a snapshot is not embedded or cannot be loaded, or
    /// why its keys have no unique variables.
    pub fn embedded() -> Result<Self, Box<Error>> {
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
    let read = layers::read(layers, schemas);
    let layers::Read {
        layers,
        mut errors,
        warnings,
    } = read;
    if errors.is_empty() {
        resolve::check(&layers, &schemas.keys, &mut errors);
    }
    match errors.into_report() {
        Some(report) => Err(Box::new(Refusal { report, warnings })),
        None => Ok(Resolution {
            data: resolve::data(&layers, &schemas.keys),
            warnings,
        }),
    }
}
