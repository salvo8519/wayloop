//! The defaults and the minimums of the keys of the configuration (section Configuration; plan,
//! D7). The limits and budgets of SPEC-0002 and SPEC-0003 take their defaults and minimums from
//! the one table of `genesis` ([`LimitKey`], [`BUDGET_MIN`], [`LedgerBudgetKey`] and
//! `ledger_minimum`), never from a table of their own, and a value below its minimum is refused
//! with `limit_range` by the one function `genesis` uses, so that the same mistake in
//! `wayloop.toml` gives the same code from `config show` and from `wayloop init`.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::environment::Key;
use super::{DEFAULT_OUTPUT_BUDGET, MIN_OUTPUT_BUDGET};
use crate::state::config::{
    BUDGET_MIN, ENABLED_AUTONOMY_PROFILES, LedgerBudgetKey, LimitKey, below_minimum,
    ledger_minimum, policy_defaults,
};
use crate::{Error, Pointer};

/// The section of the limits of an issue.
const LIMITS: &str = "limits";
/// The section of the token budgets.
const BUDGETS: &str = "budgets";
/// The section of the budgets of the ledger.
const LEDGER_BUDGETS: &str = "ledger_budgets";
/// The section of the settings of the channel.
const CHANNEL: &str = "channel";
/// The section of the policy.
const POLICY: &str = "policy";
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
            "read_only" => Some(json!(false)),
            _ => None,
        },
        POLICY => policy_defaults(ENABLED_AUTONOMY_PROFILES)
            .into_iter()
            .find(|(name, _)| *name == member)
            .map(|(_, value)| value),
        _ => None,
    }
}

/// A value in force with the pointer of the layer that gave it; none for a default.
pub(super) type InForce<'a> = (&'a Key, &'a Value, Option<&'a Pointer>);

/// The errors of the minimums of the values in force, in the order of their keys (section
/// Configuration; R27): `limit_range` for a limit or a budget below its minimum, a negative one
/// included, and `config_schema` with `range` for an output budget below
/// [`MIN_OUTPUT_BUDGET`]. A budget of the ledger whose minimum depends on another is compared
/// with that other only when it is valid, as `genesis` compares them, a default included; a
/// default is never refused here, since no layer gave it.
pub(super) fn minimum_errors(in_force: &[InForce<'_>]) -> Vec<Error> {
    let mut errors = Vec::new();
    let mut ledger: BTreeMap<LedgerBudgetKey, u64> = BTreeMap::new();
    for (key, value, pointer) in in_force {
        let Some(section) = key.section.as_deref() else {
            continue;
        };
        let minimum = match section {
            LIMITS => LimitKey::from_id(&key.member).map(|k| k.bounds().1),
            BUDGETS => Some(BUDGET_MIN),
            LEDGER_BUDGETS => {
                LedgerBudgetKey::from_id(&key.member).map(|k| ledger_minimum(k, &ledger))
            }
            CHANNEL if key.member == OUTPUT_BUDGET => {
                if let Some(pointer) =
                    pointer.filter(|_| value.as_u64().is_some_and(|v| v < MIN_OUTPUT_BUDGET))
                {
                    errors.push(output_budget_below(pointer.clone()));
                }
                None
            }
            _ => None,
        };
        let Some(minimum) = minimum else {
            continue;
        };
        let below = match (value.as_u64(), value.as_i64()) {
            (Some(v), _) if v >= minimum => {
                if let Some(k) =
                    LedgerBudgetKey::from_id(&key.member).filter(|_| section == LEDGER_BUDGETS)
                {
                    ledger.insert(k, v);
                }
                None
            }
            (Some(v), _) => Some(i64::try_from(v).unwrap_or(i64::MAX)),
            (None, Some(negative)) => Some(negative),
            (None, None) => None,
        };
        if let (Some(found), Some(pointer)) = (below, pointer) {
            errors.push(below_minimum(found, minimum, (*pointer).clone()));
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
