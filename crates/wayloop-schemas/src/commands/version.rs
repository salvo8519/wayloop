//! The command `version`, version 1 (SPEC-0004, section version and steps): the name of the
//! engine; its version is `meta.engine_version` of the envelope, where every result carries it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The data of a result of `version`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VersionData {
    /// The name of the engine, `wayloop`; its version is `meta.engine_version`.
    pub name: String,
}
