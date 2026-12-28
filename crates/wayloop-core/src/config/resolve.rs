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
pub(super) fn in_force(layers: &[Layer], index: usize) -> Option<(ConfigSource, &Given)> {
    layers
        .iter()
        .find_map(|layer| layer.given.get(&index).map(|given| (layer.source, given)))
}

/// `error`, found on a value that `layer` gave at `given`, with the place of that value in the
/// project; for a value of a variable or a flag, without `found`: no value of a variable or a
/// flag appears in any field of an error (R35; #56, decided by the maintainer on 2026-12-20).
/// The one place of that rule for the checks of the values of the layers.
fn placed(error: Error, layer: ConfigSource, given: &Given) -> Error {
    let error = match &given.location {
        Some(location) => error.with_location(location.clone()),
        None => error,
    };
    match layer {
        ConfigSource::Environment | ConfigSource::Flag => error.without_found(),
        ConfigSource::UserFile | ConfigSource::ProjectFile | ConfigSource::Default => error,
    }
}

/// The checks of the values of layers that each passed their own checks, appended to `errors`:
/// a key `<name>_env` of any layer whose variable starts with `WAYLOOP_` (R34), then the
/// absolute minimums on every layer and the relative minimums of the ledger budgets on the
/// values in force (section Configuration; R27; #56, decided by the maintainer on 2026-12-20).
pub(super) fn check(layers: &[Layer], keys: &Keys, errors: &mut KeptErrors) {
    // In the order of the layers: project, user, environment, flags.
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
                errors.push(placed(error, layer.source, given));
            }
        }
    }
    for layer in layers.iter().rev() {
        for (index, given) in &layer.given {
            let below = keys
                .get(*index)
                .and_then(|key| below_absolute(key, &given.value, &given.pointer));
            if let Some(error) = below {
                errors.push(placed(error, layer.source, given));
            }
        }
    }
    if !errors.is_empty() {
        return;
    }
    // One pass over the keys of the ledger budgets: the value in force with its layer, or the
    // default, which no layer gave.
    let mut ledger: Vec<LedgerInForce<'_>> = Vec::new();
    for (index, key) in keys.all().iter().enumerate() {
        if key.section.as_deref() != Some(LEDGER_BUDGETS) {
            continue;
        }
        let Some(budget) = LedgerBudgetKey::from_id(&key.member) else {
            continue;
        };
        match in_force(layers, index) {
            Some((layer, given)) => {
                ledger.push((budget, given.value.clone(), Some((layer, given))));
            }
            None => ledger.extend(default_of(key).map(|value| (budget, value, None))),
        }
    }
    for (error, (layer, given)) in below_relative(&ledger) {
        errors.push(placed(error, layer, given));
    }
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
