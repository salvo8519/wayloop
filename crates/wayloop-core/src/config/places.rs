//! The places of the values in force (SPEC-0004 R36): for each key that a layer gives, the
//! layer and the pointer of the value in the layers, so that an error a command finds later on
//! a value of the effective configuration points where that value is given, as the errors of
//! the layers themselves do (`config_schema`): into the file, `/project/document/...` with its
//! line, or at the text of the variable or the flag that gave it, never into the input of the
//! command (SPEC-0001, Project policy; #540, decided by the maintainer on 2026-12-28).

use std::collections::BTreeMap;

use wayloop_schemas::commands::ConfigSource;
use wayloop_schemas::config::{ConfigFile, ConfigFileFormat};
use wayloop_schemas::validate::Lines;

use super::environment::Keys;
use super::layers::{self, Layer};
use super::resolve::in_force;
use crate::{Error, Pointer};

/// Where the layers give each key in force, built once per resolution.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Places {
    /// By the pointer of the key in a document of the configuration, such as `/policy/types`,
    /// the layer that gives its value in force and the pointer of that value in the layers.
    given: BTreeMap<String, (ConfigSource, Pointer)>,
    /// The lines of the project file, when it is a document.
    lines: Option<Lines>,
}

impl Places {
    /// The places of the keys of `keys` in force in `layers`, highest first, with the lines of
    /// `project`, the entry of the project file; a key filled by its default has no place.
    pub(super) fn of(layers: &[Layer], keys: &Keys, project: Option<&ConfigFile>) -> Self {
        let mut given = BTreeMap::new();
        for (index, key) in keys.all().iter().enumerate() {
            if let Some((source, value)) = in_force(layers, index) {
                let at = key.pointer().as_str().to_owned();
                given.insert(at, (source, value.pointer.clone()));
            }
        }
        let lines = project
            .filter(|entry| entry.format == ConfigFileFormat::Document)
            .and_then(|entry| entry.lines.clone());
        Self { given, lines }
    }

    /// `error`, found on the value in force of a key and written from the root of a document of
    /// the configuration (`/policy/types/1`), at the place of that value in the layers: under
    /// the entry of its file, with the line of the project file, or at the text of its variable
    /// or flag, without the other pointers, `found` and `fix`, which point inside a text that is
    /// never quoted (R35). An error on a key without a place, filled by its default, is kept.
    #[must_use]
    pub(crate) fn placed(&self, error: Error) -> Error {
        let at = error.pointer().as_str();
        // A key is at the root or in a section: its pointer is one or two tokens of `at`.
        let place = [2, 1].into_iter().find_map(|tokens| {
            let end = at
                .match_indices('/')
                .nth(tokens)
                .map_or(at.len(), |(i, _)| i);
            let key = at.get(..end)?;
            self.given.get(key).map(|place| (key, place))
        });
        let Some((key, (source, pointer))) = place else {
            return error;
        };
        match source {
            ConfigSource::ProjectFile | ConfigSource::UserFile => {
                // The pointer of a value of a file is always the pointer of its key under the
                // entry, `key.pointer().under(&under)` in `layers::file`, so the suffix is the key
                // and what is left is the entry: `None` cannot happen, and the error would then
                // keep its own pointer.
                let under = pointer.as_str().strip_suffix(key).and_then(Pointer::parse);
                debug_assert!(under.is_some(), "{pointer} does not end with {key}");
                let Some(under) = under else {
                    return error;
                };
                let location = (*source == ConfigSource::ProjectFile)
                    .then(|| layers::project_location(self.lines.as_ref(), error.pointer()))
                    .flatten();
                let moved = error.under(&under);
                match location {
                    Some(location) => moved.with_location(location),
                    None => moved,
                }
            }
            ConfigSource::Environment | ConfigSource::Flag => {
                error.moved_to(pointer.clone()).without_fix()
            }
            ConfigSource::Default => error,
        }
    }
}
