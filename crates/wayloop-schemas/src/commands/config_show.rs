//! The command `config show`, version 1 (SPEC-0004, section config show; R13, R33): its input
//! is the layers of the configuration ([`Layers`]), and its data the effective configuration
//! with the source of every value.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use crate::config::Layers;

crate::contract_enum! {
    /// The layer that gave the value of a key (R33, R36).
    pub enum ConfigSource {
        /// A `--set` flag.
        Flag = "flag",
        /// A variable `WAYLOOP_<SECTION>_<KEY>`.
        Environment = "environment",
        /// The user file.
        UserFile = "user_file",
        /// The project file `wayloop.toml`.
        ProjectFile = "project_file",
        /// The default of the key, given by its owner.
        Default = "default",
    }
}

/// One key of the effective configuration with its value and its source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfigValue {
    /// The key: `<section>.<key>`, or the name of a key at the root.
    pub key: String,
    /// Its effective value; for a key `<name>_env`, the name of the variable, never its value.
    pub value: Value,
    /// The layer that gave it.
    pub source: ConfigSource,
}

/// The data of a result of `config show` (R33).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfigShowData {
    /// One entry per key that has a value, sorted by key in byte order.
    pub values: Vec<ConfigValue>,
    /// The keys that have neither a value nor a default, sorted in byte order.
    pub unset: Vec<String>,
}
