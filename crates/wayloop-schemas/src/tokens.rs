//! The two units of tokens of the contracts, each its own type, never converted into the other
//! (SPEC-0002, Limits and budgets; SPEC-0003, Contracts of the ledger).
//!
//! In the contracts a member that counts provider tokens is named `tokens_in`, `tokens_out` or
//! `provider_tokens`, and a member named `tokens` counts size tokens.
//!
//! ```compile_fail,E0308
//! use wayloop_schemas::tokens::{ProviderTokens, SizeTokens};
//! let size: SizeTokens = ProviderTokens::new(1_300);
//! ```
//!
//! ```compile_fail,E0308
//! use wayloop_schemas::tokens::{ProviderTokens, SizeTokens};
//! let provider: ProviderTokens = SizeTokens::new(1_300);
//! ```

crate::count_integer! {
    /// Provider tokens, a count from 0: the tokens the provider of a model reports for an
    /// executor call, `tokens_in` plus `tokens_out`. The budgets of steps, sprints and
    /// milestones count them. Never converted into size tokens.
    pub struct ProviderTokens;
}

crate::count_integer! {
    /// Size tokens, a count from 0: the size of a stored document, the bytes of its canonical
    /// JSON divided by four, rounded up (SPEC-0001 Q6). Hand-overs, summaries and the budgets of
    /// the ledger count them. Never converted into provider tokens.
    pub struct SizeTokens;
}

#[cfg(test)]
mod tests {
    use super::{ProviderTokens, SizeTokens};
    use schemars::JsonSchema;
    use serde_json::json;

    #[test]
    fn each_unit_reads_and_writes_an_integer_from_zero() {
        let provider: ProviderTokens = serde_json::from_value(json!(1_300.0)).unwrap();
        assert_eq!(provider.get(), 1_300);
        assert_eq!(serde_json::to_value(provider).unwrap(), json!(1_300));
        let size: SizeTokens = serde_json::from_value(json!(0)).unwrap();
        assert_eq!(size, SizeTokens::default());
        let beyond = json!(crate::number::SAFE_INTEGER + 1);
        for refused in [json!(-1), json!(1.5), json!("3"), json!(null), beyond] {
            assert!(
                serde_json::from_value::<SizeTokens>(refused.clone()).is_err(),
                "{refused}"
            );
            assert!(
                serde_json::from_value::<ProviderTokens>(refused.clone()).is_err(),
                "{refused}"
            );
        }
    }

    #[test]
    fn each_unit_states_itself_in_its_schema() {
        let mut generator = schemars::SchemaGenerator::default();
        for (schema, unit, other) in [
            (
                ProviderTokens::json_schema(&mut generator).to_value(),
                "Provider tokens",
                "Never converted into size tokens",
            ),
            (
                SizeTokens::json_schema(&mut generator).to_value(),
                "Size tokens",
                "Never converted into provider tokens",
            ),
        ] {
            assert_eq!(
                (schema["type"].clone(), schema["minimum"].clone()),
                (json!("integer"), json!(0))
            );
            let description = schema["description"].as_str().unwrap().trim_start();
            assert!(
                description.starts_with(unit) && description.contains(other),
                "{description}"
            );
        }
        assert!(ProviderTokens::inline_schema() && SizeTokens::inline_schema());
    }
}
