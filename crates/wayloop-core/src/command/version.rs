//! The command `version` (SPEC-0004, section version and steps; Q2): the name of the engine.
//! Its version is `meta.engine_version`, which every envelope carries.

use wayloop_schemas::commands::VersionData;

/// The name of the engine, the data of `version`.
pub const ENGINE_NAME: &str = "wayloop";

/// The data of `version`.
pub(super) fn data() -> VersionData {
    VersionData {
        name: ENGINE_NAME.to_owned(),
    }
}
