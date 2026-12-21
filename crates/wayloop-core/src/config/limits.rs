//! The defaults and the minimums of the keys of the configuration (section Configuration; plan,
//! D7). The limits and budgets of SPEC-0002 and SPEC-0003 take their defaults and minimums from
//! the one table of `genesis` ([`LimitKey`], [`BUDGET_MIN`], [`LedgerBudgetKey`] and
//! `ledger_minimum`), never from a table of their own, and a value below its minimum is refused
//! with `limit_range` by the one function `genesis` uses, so that the same mistake in
//! `wayloop.toml` gives the same code from `config show` and from `wayloop init`.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use wayloop_schemas::commands::{ConfigShowData, ConfigSource};

use super::environment::{Key, Keys};
use super::layers::Given;
use super::{DEFAULT_OUTPUT_BUDGET, MIN_OUTPUT_BUDGET};
use crate::state::config::{
    BUDGET_MIN, ENABLED_AUTONOMY_PROFILES, LEDGER_BUDGET_MIN, LedgerBudgetKey, LimitKey, POLICY,
    PolicyDefaults, below_minimum, ledger_minimum,
};
use crate::{Error, Pointer};

/// The section of the limits of an issue.
const LIMITS: &str = "limits";
/// The section of the token budgets.
const BUDGETS: &str = "budgets";
/// The section of the budgets of the ledger.
pub(super) const LEDGER_BUDGETS: &str = "ledger_budgets";
/// The section of the settings of the channel.
const CHANNEL: &str = "channel";
/// The key of read-only mode in the section `channel`.
const READ_ONLY: &str = "read_only";
/// The key of the output budget in the section `channel`.
pub(super) const OUTPUT_BUDGET: &str = "output_budget_tokens";

/// The default of `key`, given by its owner; none when it has none, and the key is then unset
/// (R33).
pub(super) fn default_of(key: &Key) -> Option<Value> {
    let section = key.section.as_deref()?;
    let member = key.member.as_str();
    match section {
        LIMITS => LimitKey::from_id(member).map(|k| json!(k.bounds().0)),
        LEDGER_BUDGETS => LedgerBudgetKey::from_id(member).map(|k| json!(k.default_tokens())),
        CHANNEL => match member {
            OUTPUT_BUDGET => Some(json!(DEFAULT_OUTPUT_BUDGET)),
            READ_ONLY => Some(json!(false)),
            _ => None,
        },
        POLICY => PolicyDefaults::of(ENABLED_AUTONOMY_PROFILES)
            .members()
            .into_iter()
            .find(|(name, _)| *name == member)
            .map(|(_, value)| value),
        _ => None,
    }
}

/// Whether read-only mode is in force in `data`, the effective configuration: the value of
/// `channel.read_only`, false when it is not a boolean, which the schema of every layer refuses
/// (R25).
pub(super) fn read_only(data: &ConfigShowData, keys: &Keys) -> bool {
    let key = keys
        .all()
        .iter()
        .find(|k| k.section.as_deref() == Some(CHANNEL) && k.member == READ_ONLY);
    key.and_then(|key| data.values.iter().find(|v| v.key == key.name))
        .and_then(|value| value.value.as_bool())
        .unwrap_or(false)
}

/// The error of `value`, given by a layer for `key` at `pointer`, below the absolute minimum of
/// its key, a negative value included (section Configuration; R27): `limit_range` for a limit
/// or a budget, `config_schema` with `range` for an output budget below [`MIN_OUTPUT_BUDGET`].
/// Checked on every layer, so that one reviewed file gives the same result on every machine
/// (#56, decided by the maintainer on 2026-12-20).
pub(super) fn below_absolute(key: &Key, value: &Value, pointer: &Pointer) -> Option<Error> {
    let section = key.section.as_deref()?;
    let minimum = match section {
        LIMITS => LimitKey::from_id(&key.member)?.bounds().1,
        BUDGETS => BUDGET_MIN,
        LEDGER_BUDGETS => LEDGER_BUDGET_MIN,
        CHANNEL if key.member == OUTPUT_BUDGET => {
            return value
                .as_u64()
                .is_some_and(|v| v < MIN_OUTPUT_BUDGET.get())
                .then(|| output_budget_below(pointer.clone()));
        }
        _ => return None,
    };
    below(value, minimum).map(|found| below_minimum(found, minimum, pointer.clone()))
}

/// The value found when `value` is below `minimum`, as `limit_range` reports it.
fn below(value: &Value, minimum: u64) -> Option<i64> {
    match (value.as_u64(), value.as_i64()) {
        (Some(v), _) if v >= minimum => None,
        (Some(v), _) => Some(i64::try_from(v).unwrap_or(i64::MAX)),
        (None, negative) => negative,
    }
}

/// The value of a budget of the ledger in force, with the layer and the place that gave it; none
/// for a default.
pub(super) type LedgerInForce<'a> = (LedgerBudgetKey, Value, Option<(ConfigSource, &'a Given)>);

/// The errors of the budgets of the ledger in force below the minimum that depends on another
/// budget (SPEC-0003 R37), in the order of [`LedgerBudgetKey::ALL`], as `genesis` compares them,
/// each with the layer and the place of the value refused: each budget is compared with another
/// only when that one is valid, a default included, and a default is never refused here, since no
/// layer gave it. A value below the absolute minimum is refused on its layer already, so only
/// the relative minimum is checked here (#56, decided by the maintainer on 2026-12-20).
pub(super) fn below_relative<'a>(
    in_force: &[LedgerInForce<'a>],
) -> Vec<(Error, (ConfigSource, &'a Given))> {
    let mut errors = Vec::new();
    let mut valid: BTreeMap<LedgerBudgetKey, u64> = BTreeMap::new();
    for key in LedgerBudgetKey::ALL {
        let Some((_, value, place)) = in_force.iter().find(|(k, _, _)| *k == key) else {
            continue;
        };
        let Some(v) = value.as_u64().filter(|v| *v >= LEDGER_BUDGET_MIN) else {
            continue;
        };
        let minimum = ledger_minimum(key, &valid);
        if v >= minimum {
            valid.insert(key, v);
        } else if let Some((layer, given)) = place {
            let found = i64::try_from(v).unwrap_or(i64::MAX);
            let error = below_minimum(found, minimum, given.pointer.clone());
            errors.push((error, (*layer, *given)));
        }
    }
    errors
}

/// The refusal of an output budget below [`MIN_OUTPUT_BUDGET`] given by a layer (R27).
fn output_budget_below(pointer: Pointer) -> Error {
    Error::new(
        super::CONFIG_SCHEMA,
        format!("The output budget is below the minimum of {MIN_OUTPUT_BUDGET} size tokens."),
        pointer,
        crate::Reason::Range,
    )
}
