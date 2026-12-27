//! `wayloop init [--run-by <handle>]` (SPEC-0001 T20, #5): the command line gathers what the
//! runtime finds of the project and of its ledger, with the time of its clock and the random bytes
//! of a new ledger identifier, as the canonical input of `init`; the core decides the envelope;
//! when it succeeded and is not a dry run, the runtime applies the plan the core gives for the
//! same input, and the envelope reports a failure to apply it in place of its data. The command
//! line decides nothing.
//!
//! With `--input`, the canonical input comes from the file or standard input instead, and the
//! run is applied the same way: the core decides from that input, and no file that exists is
//! ever written, since the runtime creates a file only where nothing exists.

use std::io::{self, Read, Write};

use serde_json::{Value, json};
use wayloop_core::ledger::verify::EventSchemas;
use wayloop_core::{Envelope, ErrorReport, Input};
use wayloop_runtime::init::{Found, apply, found};
use wayloop_runtime::ledger::Files;
use wayloop_runtime::ledger::writer::{Created, Genesis};

use super::{Call, Failure, Ran, World, print, read_input, unreadable};

/// Runs `init` in `world` with the file of `--input` and the handle of `--run-by` in `options`,
/// reading `--input` from `stdin` when it names `-`.
pub(super) fn run(
    at: &Call<'_>,
    world: &World,
    options: (Option<&str>, Option<&str>),
    stdin: &mut impl Read,
    out: &mut impl Write,
) -> Result<Ran, Failure> {
    let (input, run_by) = options;
    let common = match wayloop_runtime::ledger::root(&world.root) {
        Ok(common) => Files::new(common),
        Err(error) => {
            let message = format!("cannot find the git common directory of the project: {error}");
            return unreadable(at, &error, message, out);
        }
    };
    let schemas = match EventSchemas::load() {
        Ok(schemas) => schemas,
        Err(error) => return failed(at, ErrorReport::single(*error), out),
    };
    let found = found(&world.root, &common, &schemas);
    let given = match input {
        Some(path) => match read_input(path, stdin) {
            Ok(bytes) => Given::Text(bytes),
            Err(error) => {
                let message = format!("cannot read the input {path}: {error}");
                return unreadable(at, &error, message, out);
            }
        },
        None => match gathered(world, run_by, &found) {
            Ok(value) => Given::Value(value),
            Err((error, message)) => return unreadable(at, &error, message, out),
        },
    };
    let envelope = decided(at, &given);
    let envelope = applied(at, envelope, &given, &found, &common, &schemas);
    let quiet = matches!(envelope.exit_code().code(), 0 | 4);
    let message = (!quiet && !at.notes.is_empty()).then(|| at.notes.join("; "));
    print(&envelope, out, message)
}

/// The canonical input as the command line has it.
enum Given {
    /// Gathered from the project, as a value.
    Value(Value),
    /// Read from `--input`, as text.
    Text(Vec<u8>),
}

impl Given {
    /// The input of the entry point.
    fn input(&self) -> Input<'_> {
        match self {
            Self::Value(value) => Input::Value(value),
            Self::Text(text) => Input::Text(text),
        }
    }

    /// The input as a value, when it is JSON.
    fn value(&self) -> Option<Value> {
        match self {
            Self::Value(value) => Some(value.clone()),
            Self::Text(text) => wayloop_core::parse_json(text).ok(),
        }
    }
}

/// The canonical input of `init` gathered in `world`: the person of `--run-by`, absent when it
/// is not given, which the core then refuses; a new ledger identifier; the time of the clock;
/// whether a ledger exists; the files of the structure that exist; and the name of the root
/// folder, from which the core deduces the name of the project of a guide project file. The
/// error and the message of a clock or a random device that cannot be read.
fn gathered(
    world: &World,
    run_by: Option<&str>,
    found: &Found,
) -> Result<Value, (io::Error, String)> {
    let at = (world.clock)()
        .and_then(wayloop_core::time::from_unix_seconds)
        .ok_or_else(|| {
            let error = io::Error::other("the clock gives no time from 1970 to 9999");
            let message = format!("cannot read the clock: {error}");
            (error, message)
        })?;
    let random = (world.random)().map_err(|error| {
        let message = format!("cannot read random bytes for the ledger identifier: {error}");
        (error, message)
    })?;
    let mut input = json!({
        "ledger_id": wayloop_core::init::ledger_id(random),
        "at": at,
        "ledger": found.ledger,
    });
    if let Some(members) = input.as_object_mut() {
        if let Some(run_by) = run_by {
            members.insert("run_by".to_owned(), json!(run_by));
        }
        if !found.files.is_empty() {
            members.insert("found".to_owned(), json!(found.files));
        }
        if let Some(name) = &found.root_name {
            members.insert("root_name".to_owned(), json!(name));
        }
    }
    Ok(input)
}

/// The envelope the core decides for `given`.
fn decided(at: &Call<'_>, given: &Given) -> Envelope<Value> {
    wayloop_core::run(at.command, given.input(), &at.context, at.layers)
}

/// `envelope` once applied: unchanged when it holds no data or is a dry run, except that a
/// ledger found and refused, or an input of `--input` that contradicts the disk (T20-Q7),
/// replaces its data, on a dry run too; otherwise the plan of the core for the same input is
/// applied, and a failure replaces its data. When a ledger appeared between what was found and
/// the write, the core decides again with the ledger present, so that the envelope says what was
/// done.
fn applied(
    at: &Call<'_>,
    envelope: Envelope<Value>,
    given: &Given,
    found: &Found,
    storage: &Files,
    schemas: &EventSchemas,
) -> Envelope<Value> {
    if envelope.outcome().data().is_none() {
        return envelope;
    }
    if let Some(report) = &found.refused {
        return wayloop_core::not_applied(&envelope, report.clone());
    }
    let Some(mut value) = given.value() else {
        return envelope;
    };
    // The type of the input is that of `wayloop_core::init::work`, which reads it below.
    let typed = serde_json::from_value(value.clone()).map_err(|e| e.to_string());
    // An input given with `--input` that contradicts the disk is refused before anything is
    // written, on a dry run too (T20-Q7); a gathered input is what was found.
    if let (Given::Text(_), Ok(input)) = (given, &typed) {
        let contradicted = wayloop_core::init::disagreement(input, found.ledger, &found.files);
        if let Some(report) = contradicted {
            return wayloop_core::not_applied(&envelope, report);
        }
    }
    if at.context.dry_run() {
        return envelope;
    }
    let plan = match typed.and_then(|input| {
        wayloop_core::init::work(&input, at.layers).map_err(|r| r.first().message().to_owned())
    }) {
        Ok(plan) => plan,
        Err(message) => {
            let failure = ErrorReport::single(wayloop_core::Error::internal(message));
            return wayloop_core::not_applied(&envelope, failure);
        }
    };
    match apply(at.root, &plan, storage, schemas) {
        Err(report) => wayloop_core::not_applied(&envelope, *report),
        // A ledger created by another process between what was found and the write: the writer
        // wrote nothing under its lock, and the core decides again with the ledger present, so
        // that the envelope reports the files of this run and no event.
        Ok(Genesis {
            created: Created::Exists,
            ..
        }) if plan.creates_ledger() => {
            if let Some(members) = value.as_object_mut() {
                members.insert("ledger".to_owned(), json!("present"));
            }
            wayloop_core::run(at.command, Input::Value(&value), &at.context, at.layers)
        }
        // The ledger is recorded; a projection the storage refused is reported, not a failure.
        Ok(genesis) => wayloop_core::warned(&envelope, genesis.warnings),
    }
}

/// Prints the envelope of a failure of the engine, `report`, such as event schemas that cannot be
/// loaded, which never depends on the project: exit code 5.
fn failed(at: &Call<'_>, report: ErrorReport, out: &mut impl Write) -> Result<Ran, Failure> {
    let empty = Given::Value(Value::Object(serde_json::Map::new()));
    let envelope = wayloop_core::not_applied(&decided(at, &empty), report);
    print(&envelope, out, None)
}

#[cfg(test)]
mod tests;
