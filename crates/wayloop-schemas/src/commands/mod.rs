//! The inputs and the data of the commands of SPEC-0004, one file per command (plan of
//! SPEC-0004, D5): their input, closed, and the data of their result, open (ADR 0009 C5). The
//! command `validate`, owned by SPEC-0001, keeps its types in [`crate::validate`]; the command
//! `init`, owned by SPEC-0001 too, keeps them here ([`init`]), as a command of the registry.

pub mod config_show;
pub mod init;
pub mod steps;
pub mod version;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::contract::rules;

pub use config_show::{ConfigShowData, ConfigSource, ConfigValue};
pub use init::{FoundFile, InitData, InitInput, LedgerFound};
pub use steps::StepsData;
pub use version::VersionData;

/// The input of a command that takes no member: the empty object, its only form (SPEC-0004,
/// section version and steps). An input with a member is refused, as every input is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = rules::no_members)]
pub struct EmptyInput {}
