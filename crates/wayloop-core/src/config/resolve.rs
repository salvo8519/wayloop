//! The precedence of the layers and the checks of the values in force (R33, R36): the value of
//! a key is the one of the highest layer that gives it, replacing the whole value of the lower
//! ones, lists included; else its default; else the key is unset.

use wayloop_schemas::KeptErrors;
use wayloop_schemas::commands::{ConfigShowData, ConfigSource, ConfigValue};

use super::CONFIG_SCHEMA;
use super::environment::{Keys, VARIABLE_PREFIX};
use super::layers::{Given, Layer};
use super::limits::{LEDGER_BUDGETS, LedgerInForce, below_absolute, below_relative, default_of};
use crate::state::config::LedgerBudgetKey;
use crate::{Error, Reason};

/// The value in force of the key at `index`, with its layer: the first of `layers`, highest
/// first, that gives it.
fn in_force(layers: &[Layer], index: usize) -> Option<(ConfigSource, &Given)> {
    layers
        .iter()
        .find_map(|layer| layer.given.get(&index).map(|given| (layer.source, given)))
}

/// The checks of the values of layers that each passed their own checks, appended to `errors`:
/// a key `<name>_env` of any layer whose variable starts with `WAYLOOP_` (R34), then the
/// minimums of the values in force (section Configuration; R27).
pub(super) fn check(layers: &[Layer], keys: &Keys, errors: &mut KeptErrors) {
    for layer in layers.iter().rev() {
        for (index, given) in &layer.given {
            let secret = keys.get(*index).is_some_and(super::Key::is_secret);
            let named = given
                .value
                .as_str()
                .is_some_and(|v| v.starts_with(VARIABLE_PREFIX));
            if secret && named {
                let error = Error::new(
                    CONFIG_SCHEMA,
                    "A secret is named by a variable that starts with WAYLOOP_, whose value every \
                     channel passes to the engine.",
                    given.pointer.clone(),
                    Reason::Syntax,
                );
                errors.push(match &given.location {
                    Some(location) => error.with_location(location.clone()),
                    None => error,
                });
            }
        }
    }
    // Absolute minimums on every layer, in the order of the layers (project, user, environment,
    // flags), then the relative minimums of the ledger budgets on the values in force.
    for layer in layers.iter().rev() {
        for (index, given) in &layer.given {
            let Some(key) = keys.get(*index) else {
                continue;
            };
            if let Some(error) = below_absolute(key, &given.value, &given.pointer) {
                errors.push(match &given.location {
                    Some(location) => error.with_location(location.clone()),
                    None => error,
                });
            }
        }
    }
    if !errors.is_empty() {
        return;
    }
    let defaults: Vec<(usize, LedgerBudgetKey, Option<serde_json::Value>)> = keys
        .all()
        .iter()
        .enumerate()
        .filter(|(_, key)| key.section.as_deref() == Some(LEDGER_BUDGETS))
        .filter_map(|(index, key)| {
            let ledger = LedgerBudgetKey::from_id(&key.member)?;
            let default = in_force(layers, index)
                .is_none()
                .then(|| default_of(key))
                .flatten();
            Some((index, ledger, default))
        })
        .collect();
    let ledger: Vec<LedgerInForce<'_>> = defaults
        .iter()
        .filter_map(|(index, ledger, default)| match in_force(layers, *index) {
            Some((_, given)) => Some((*ledger, &given.value, Some(&given.pointer))),
            None => default.as_ref().map(|value| (*ledger, value, None)),
        })
        .collect();
    // The errors are at most one per key: the search of each place is bounded by the keys.
    for error in below_relative(&ledger) {
        errors.push(match located(layers, error.pointer()) {
            Some(location) => error.with_location(location),
            None => error,
        });
    }
}

/// The place in the project of the value at `pointer` of the layers, for the project file.
fn located(layers: &[Layer], pointer: &crate::Pointer) -> Option<crate::Source> {
    layers
        .iter()
        .flat_map(|layer| layer.given.values())
        .find(|given| &given.pointer == pointer)
        .and_then(|given| given.location.clone())
}

/// The data of `config show`: every key with a value, in the byte order of the keys, and the
/// keys without one (R33).
pub(super) fn data(layers: &[Layer], keys: &Keys) -> ConfigShowData {
    let mut values = Vec::new();
    let mut unset = Vec::new();
    for (index, key) in keys.all().iter().enumerate() {
        match in_force(layers, index) {
            Some((source, given)) => values.push(ConfigValue {
                key: key.name.clone(),
                value: given.value.clone(),
                source,
            }),
            None => match default_of(key) {
                Some(value) => values.push(ConfigValue {
                    key: key.name.clone(),
                    value,
                    source: ConfigSource::Default,
                }),
                None => unset.push(key.name.clone()),
            },
        }
    }
    ConfigShowData { values, unset }
}
