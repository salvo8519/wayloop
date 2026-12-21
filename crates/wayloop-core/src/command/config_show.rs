//! The command `config show` (SPEC-0004 R13, R33, R41): the effective configuration of the
//! layers it takes as its input, with the source of every value. Its layers are its input, so
//! their errors are those of its input (R40, class 6).

use std::borrow::Cow;
use std::num::NonZeroU32;

use serde_json::Value;
use wayloop_schemas::config::Layers;

use super::{Command, Ran, refused_input};
use crate::config::{Schemas, resolve};
use crate::{Diagnostics, ErrorReport, Outcome};

/// The outcome of `version` of `config show` on `input`, an input within the bounds of an input.
pub(super) fn ran(version: NonZeroU32, input: &Value) -> Ran {
    let outcome = match outcome(version, input) {
        Ok(outcome) => outcome,
        Err(failure) => (Outcome::failed(ErrorReport::single(*failure)), Vec::new()),
    };
    let (outcome, warnings) = outcome;
    let outcome = outcome.unwrap_or_else(|| {
        Outcome::internal("The engine wrote a report that mixes refusals and failures.")
    });
    (
        outcome,
        Diagnostics::new(warnings, Vec::new(), Vec::new()),
        Vec::new(),
    )
}

/// The outcome of a command, none when its report mixes refusals and failures, with its
/// warnings.
type Warned = (Option<Outcome<Value>>, Vec<crate::Error>);

/// The outcome and the warnings, or the failure of the engine.
fn outcome(version: NonZeroU32, input: &Value) -> Result<Warned, Box<crate::Error>> {
    if let Some(report) = refused_input(Command::ConfigShow.contract(), version, input)? {
        return Ok((Outcome::refused(report), Vec::new()));
    }
    let layers: Layers = serde_json::from_value(input.clone()).map_err(|e| {
        Box::new(crate::Error::internal(format!(
            "An input of config show that passed its schema does not read as its type: {e}."
        )))
    })?;
    let schemas = Schemas::embedded()?;
    Ok(match resolve(&layers, schemas) {
        Ok(resolution) => (
            Outcome::success(resolution.data).map(crate::as_value),
            resolution.warnings,
        ),
        Err(refusal) => (Some(crate::reported(refusal.report)), refusal.warnings),
    })
}

/// The input whose hash `meta.input_hash` reports: for `config show`, `input` with each value
/// of `environment` replaced by the empty string, so that the hash never depends on the value of
/// a variable (R41); for every other command, `input` itself.
#[must_use]
pub(crate) fn hashed(command: Command, input: &Value) -> Cow<'_, Value> {
    let blanked = input
        .get("environment")
        .and_then(Value::as_object)
        .filter(|_| command == Command::ConfigShow);
    let Some(variables) = blanked else {
        return Cow::Borrowed(input);
    };
    let mut hashed = input.clone();
    if let Some(members) = hashed.as_object_mut() {
        let blank = variables
            .keys()
            .map(|name| (name.clone(), Value::String(String::new())))
            .collect();
        members.insert("environment".to_owned(), Value::Object(blank));
    }
    Cow::Owned(hashed)
}
