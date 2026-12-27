//! Wayloop core: the deterministic engine behind the spec-driven agentic loop.
//!
//! This crate holds all decision logic and performs no I/O. Adapters (CLI, Python and
//! TypeScript SDKs, MCP server) translate requests into calls to this crate and never
//! decide anything themselves (ADR 0001). The single entry point of ADR 0028 (command, input,
//! context and the layers of the configuration in, envelope out) is [`run`], at the root of
//! this crate, and every channel calls it, with the input as a value, as JSON text or as an
//! input it could not read ([`Input`]). Its commands are the
//! entries of the registry of `wayloop-schemas` ([`Command`]): [`Command::Validate`], which
//! validates artifacts against their schemas ([`artifacts`]), [`Command::Init`], which decides
//! the structure of a project and its genesis ([`init`]), [`Command::ConfigShow`], which
//! resolves the configuration ([`config`]), [`Command::Version`] and [`Command::Steps`].
//! `wayloop-runtime` executes the work this crate decides (ADR 0006).
//!
//! The crate may depend only on the crates of its reviewed allowlist (`wayloop-schemas`, and
//! `serde`, `serde_json`, `schemars`, `unicode-normalization` and `caseless` with the crates
//! they reach), checked by `scripts/check_core_io.py`; I/O of the standard library in its
//! source is refused by the Clippy lints forbidden below, with the paths listed in the
//! `clippy.toml` of the workspace.
//!
//! The crate decides on the steps of the issue cycle ([`IssueStep`], a contract type of
//! `wayloop-schemas` re-exported here, since the hand-over records it; [`is_approval`]), and
//! holds the parts of the envelope of ADR 0009 that the entry point needs: the canonical JSON
//! of RFC 8785 ([`canonical`]), a hand-written SHA-256 ([`sha256`]) and the hash of the input
//! with the meta of a result ([`envelope`]). The envelope types themselves are contract types
//! of `wayloop-schemas`, re-exported here; [`Envelope`] is generic over the data of a command.
//! The lines of the ledger, finished with their hash chain and verified, and the folds that
//! compare an event with the events before it, the checklist of an issue first, are in
//! [`ledger`]. The state machine of SPEC-0002 is in [`state`], as data: the transition table of
//! the slice with its guards, selectors and named conditions.

// I/O is refused by the compiler: these lints read the clippy.toml of the workspace, and
// forbid, unlike deny, cannot be lifted by an inner allow. `scripts/check_core_io.py` keeps
// them here.
#![forbid(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::dbg_macro,
    clippy::disallowed_methods,
    clippy::disallowed_types
)]

pub mod artifacts;
pub mod canonical;
pub mod command;
pub mod config;
pub mod envelope;
pub mod init;
pub mod ledger;
mod naming;
mod policy;
pub mod schema;
pub mod sha256;
pub mod state;
#[cfg(test)]
mod test_support;
pub mod time;

use core::num::NonZeroU32;

use serde::Serialize;
use serde_json::Value;

pub use command::checks::{PERSON_ONLY, READ_ONLY};
pub use command::{COMMAND_INPUT, CURRENT_COMMAND_VERSION, Command, Context, parse_json};
pub use envelope::envelope_json;
pub use naming::pull_request::closing_issues;
pub use naming::unicode::is_default_ignorable;
pub use wayloop_schemas::{
    Check, Code, DefaultApplied, DefaultReason, Diagnostics, ENVELOPE_VERSION, ENVIRONMENT,
    Envelope, Error, ErrorReport, ExitCode, Found, FoundCode, INPUT_UNREADABLE, INTERNAL_ERROR,
    IssueStep, Meta, NotDone, NotDoneReason, Outcome, Pointer, Reason, Related, Source, USAGE,
};

/// The input of a command as a channel has it (plan of SPEC-0004, D6): the canonical input as a
/// JSON value, its text as received, or an input the channel could not read, with the reason.
/// The engine reads it at class 5 of R40, after the version and the configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input<'a> {
    /// The canonical input as a JSON value.
    Value(&'a Value),
    /// The input as JSON text, read by the engine: text that is not JSON, that repeats a key in
    /// one object or that holds a number beyond a double is refused with [`COMMAND_INPUT`], and
    /// `meta.input_hash` is then the SHA-256 of the bytes received, since they have no canonical
    /// JSON (SPEC-0004 R11). Two channels that send the same value with other bytes (line
    /// endings, a byte order mark) get the same envelope only when the bytes are JSON.
    Text(&'a [u8]),
    /// An input the channel could not read from the environment, for example a file (ADR 0009
    /// C7, exit code 3): [`Reason::Missing`] when it does not exist and [`Reason::State`] when it
    /// cannot be read. Any other reason is not a reason of [`INPUT_UNREADABLE`]: the envelope is
    /// then a failure of the engine. No input was received, so `meta.input_hash` is the SHA-256
    /// of no bytes; the message, with no path, is the engine's.
    Unreadable(Reason),
}

/// The entry point of the engine (ADR 0028, SPEC-0004 R14): runs `command` on its `input` with
/// the settings of the channel in `context` and the configuration in `layers`, and gives the
/// envelope of ADR 0009 C1, with the data of the command as a JSON value, in the shape of its
/// output contract. It never panics: a refused input and a failure of the engine are outcomes of
/// the envelope, whose [`Envelope::exit_code`] the command line exits with.
///
/// The checks follow the order of R40, each class stopping the command; classes 1 to 4 are in
/// [`command::checks`]. (1) The version of the command comes from the context (ADR 0028, amended
/// on 2026-11-20): when the channel requests none, the current version runs and is listed in
/// `meta.defaults_applied` with the pointer `""`, since the version is a setting of the context
/// and has no place in the input; a version the engine does not run is refused with
/// [`COMMAND_INPUT`], reason `enum`, the known versions in `expected` and the pointer `""`,
/// followed in the same report by the errors of reading the input with the code
/// [`COMMAND_INPUT`], and its envelope reports the current version in `meta.command_version`.
/// (2) The configuration in `layers`, in the form of the input of `config show` (R36), for every
/// command but `config show`, whose layers are its input (`config::checked`): a refused
/// configuration returns its errors with no input read; its warnings come first among the
/// warnings of the command. (3) A `person_only` command without `person_terminal` in the context
/// is refused with [`command::checks::PERSON_ONLY`]. (4) In read-only mode, set by the context,
/// else by `channel.read_only` of the configuration, a command that changes files, the tracker
/// or the ledger is refused with [`command::checks::READ_ONLY`] (R25). A command stopped at
/// classes 2 to 4 read no input, and `meta.input_hash` is the SHA-256 of no bytes. (5) The
/// input: an input of more than [`command::bounds::MAX_INPUT_BYTES`] counted bytes, or with a
/// value at [`command::bounds::MAX_INPUT_NESTING`] levels, is refused with [`COMMAND_INPUT`],
/// reason `length` at the root, and no check runs (#416). (6) Then the command runs;
/// `meta.input_hash` is the SHA-256 of the canonical JSON of the input without its members set
/// to null, and the defaults the command applies to the documents of the input follow the
/// default of the version, each with its `document`. `meta.dry_run` is the dry run of the
/// context: a command that changes nothing runs as usual (R26).
#[must_use]
pub fn run(
    command: Command,
    input: Input<'_>,
    context: &Context,
    layers: &config::Layers,
) -> Envelope<Value> {
    let admitted =
        match command::checks::admitted(command.entry(), command.layering(), *context, layers) {
            Ok(admitted) => admitted,
            Err(stop) => return stopped_before_input(command, *stop, input, *context),
        };
    let command::checks::Admitted {
        version,
        defaults,
        mut warnings,
        configuration,
    } = admitted;
    let configuration = configuration.as_ref();
    let project_file = config::has_project_file(layers);
    let (outcome, diagnostics, meta) = match input {
        Input::Unreadable(reason) => {
            let meta = envelope::meta_of_bytes(version, b"", context.dry_run(), defaults);
            (unreadable(reason), Diagnostics::default(), meta)
        }
        Input::Text(text) => match parse_json(text) {
            Err(report) => {
                let meta = envelope::meta_of_bytes(version, text, context.dry_run(), defaults);
                (reported(*report), Diagnostics::default(), meta)
            }
            Ok(value) => {
                let configured = (configuration, project_file);
                ran_on(command, version, &value, *context, defaults, configured)
            }
        },
        Input::Value(value) => {
            let configured = (configuration, project_file);
            ran_on(command, version, value, *context, defaults, configured)
        }
    };
    let diagnostics = if warnings.is_empty() {
        diagnostics
    } else {
        warnings.extend(diagnostics.warnings().iter().cloned());
        Diagnostics::new(
            warnings,
            diagnostics.not_done().to_vec(),
            diagnostics.checks().to_vec(),
        )
    };
    Envelope::new(command.id(), outcome, diagnostics, meta)
}

/// The envelope of `command` stopped at one of the classes 1 to 4 of R40 by `stop`: a refused
/// version with the errors of reading `input`, or a refusal of classes 2 to 4 with no input
/// read, so that `meta.input_hash` is the SHA-256 of no bytes.
fn stopped_before_input(
    command: Command,
    stop: command::checks::Stop,
    input: Input<'_>,
    context: Context,
) -> Envelope<Value> {
    match stop {
        command::checks::Stop::Version(report) => refused_version(command, report, input, context),
        command::checks::Stop::Refused {
            version,
            defaults,
            warnings,
            report,
        } => {
            let meta = envelope::meta_of_bytes(version, b"", context.dry_run(), defaults);
            let diagnostics = Diagnostics::new(warnings, Vec::new(), Vec::new());
            Envelope::new(command.id(), reported(report), diagnostics, meta)
        }
    }
}

/// The outcome, the diagnostics and the meta of `version` of `command` on `input`, a value: an
/// input beyond the bounds of an input is refused before any check (#416); otherwise the
/// defaults of the input itself, `defaults`, come first, then those of the command, for
/// `validate` those of its documents, in the order of the documents, then in the byte order of
/// their pointers. `configuration` is the effective configuration of the layers, none for
/// `config show`, with whether they hold a project file.
fn ran_on(
    command: Command,
    version: NonZeroU32,
    input: &Value,
    context: Context,
    mut defaults: Vec<DefaultApplied>,
    (configuration, project_file): (Option<&wayloop_schemas::commands::ConfigShowData>, bool),
) -> (Outcome<Value>, Diagnostics, Meta) {
    let (outcome, diagnostics) = if let Some(beyond) = command::bounds::beyond_bounds(input) {
        (
            reported(ErrorReport::single(beyond)),
            Diagnostics::default(),
        )
    } else {
        let (outcome, diagnostics, of_command) =
            command::ran(command, version, input, configuration, project_file);
        defaults.extend(of_command);
        (outcome, diagnostics)
    };
    let hashed = command::hashed(command, input);
    let meta = envelope::meta(version, &hashed, context.dry_run(), defaults);
    (outcome, diagnostics, meta)
}

/// The envelope of a version of `command` the engine does not run, `stop`, followed by the
/// errors of reading `input` with the code [`COMMAND_INPUT`], when it holds any: its text that is
/// not JSON, or its value beyond the bounds of an input. No later class runs.
fn refused_version(
    command: Command,
    stop: ErrorReport,
    input: Input<'_>,
    context: Context,
) -> Envelope<Value> {
    let version = command.version();
    let dry_run = context.dry_run();
    let stopped = |report, bytes: &[u8]| {
        let meta = envelope::meta_of_bytes(version, bytes, dry_run, Vec::new());
        Envelope::new(command.id(), reported(report), Diagnostics::default(), meta)
    };
    // Text is read as JSON first, so that a value and its text take one branch below.
    let parsed;
    let value = match input {
        Input::Value(value) => value,
        Input::Text(text) => match parse_json(text) {
            Ok(value) => {
                parsed = value;
                &parsed
            }
            Err(report) => return stopped(with_refused_version(stop, Some(*report)), text),
        },
        Input::Unreadable(_) => return stopped(stop, b""),
    };
    let beyond = command::bounds::beyond_bounds(value).map(ErrorReport::single);
    let report = with_refused_version(stop, beyond);
    let meta = envelope::meta(
        version,
        &command::hashed(command, value),
        dry_run,
        Vec::new(),
    );
    Envelope::new(command.id(), reported(report), Diagnostics::default(), meta)
}

/// The outcome of an input the channel could not read for `reason`.
fn unreadable(reason: Reason) -> Outcome<Value> {
    let message = match reason {
        Reason::Missing => "The input does not exist.",
        Reason::State => "The input cannot be read.",
        other => {
            return Outcome::internal(format!(
                "An unreadable input was reported with the reason {other}."
            ));
        }
    };
    reported(ErrorReport::single(Error::new(
        INPUT_UNREADABLE,
        message,
        Pointer::root(),
        reason,
    )))
}

/// `outcome` with its data written as a JSON value: the one place where the data of a command
/// leaves its type.
fn as_value<D: Serialize>(outcome: Outcome<D>) -> Outcome<Value> {
    let written = outcome.data().map(serde_json::to_value);
    match written {
        None => outcome.map(|_| Value::Null),
        Some(Ok(value)) => Outcome::success(value)
            .unwrap_or_else(|| Outcome::internal("The data of the result is written as null.")),
        Some(Err(e)) => {
            Outcome::internal(format!("The data of the result cannot be written: {e}."))
        }
    }
}

/// Whether `report` is a failure of the engine: its first error has the reason `internal`.
fn is_failure(report: &ErrorReport) -> bool {
    report.first().reason() == Reason::Internal
}

/// The outcome `report` tells, by the one rule of the exit code of a report,
/// [`Outcome::of_report`] (SPEC-0004 R23): a usage error, an error of the environment (each
/// error with a code of [`ENVIRONMENT`] or a source of kind ledger, exit code 3), a failure of
/// the engine or a refusal of the input; a report that mixes them is itself a failure.
pub(crate) fn reported(report: ErrorReport) -> Outcome<Value> {
    Outcome::of_report(report)
        .unwrap_or_else(|| Outcome::internal("The engine wrote a report that mixes outcomes."))
}

/// The report of `stop`, the refusal of the version of the command, followed by the errors of
/// `input`, the refusal of the input when there is one: a refused version comes first, and a
/// failure of the engine stands alone.
fn with_refused_version(stop: ErrorReport, input: Option<ErrorReport>) -> ErrorReport {
    let Some(input) = input else {
        return stop;
    };
    if is_failure(&stop) {
        return stop;
    }
    let errors = stop.errors().chain(input.errors()).cloned();
    ErrorReport::from_errors(errors).unwrap_or(stop)
}

/// The envelope of a channel that was not used as documented, for example a command line its
/// adapter does not understand (ADR 0009 C7, exit code 2): code [`USAGE`], reason `syntax`, at
/// the root. `command` is the command the channel named, empty when it named none; `detail`
/// says what was not understood. No input was received, so `meta.input_hash` is the SHA-256 of
/// no bytes; `meta.command_version` is the current version of the command named, and 1 when it
/// names no known command, since there is then no data whose shape a version would describe.
#[must_use]
pub fn usage_error(command: &str, detail: &str) -> Envelope<Value> {
    let error = Error::new(USAGE, detail, Pointer::root(), Reason::Syntax);
    let outcome = Outcome::unusable(ErrorReport::single(error));
    stopped(command, outcome)
}

/// The envelope of a command whose result `envelope` the runtime could not apply, or whose
/// environment refused it after the engine decided, for `report`: the storage of a file or of
/// the ledger failed, or the ledger that exists cannot be loaded (#5). It keeps the command, the
/// meta and the warnings of `envelope`, and gives the outcome of `report` in place of its data,
/// with the exit code the envelope tells (R23): 3 for a refusal of the loader of the ledger,
/// whose errors have a source of kind ledger, so that no change is reported as applied.
#[must_use]
pub fn not_applied(envelope: &Envelope<Value>, report: ErrorReport) -> Envelope<Value> {
    Envelope::new(
        envelope.command(),
        reported(report),
        envelope.diagnostics().clone(),
        envelope.meta().clone(),
    )
}

/// The envelope `envelope` with `warnings` added after its own: what the runtime reports after it
/// applied the result, such as a projection of the ledger that the storage refused to rewrite
/// once the events were recorded (SPEC-0003 R25; #528, decided by the maintainer on 2026-12-27).
#[must_use]
pub fn warned(envelope: &Envelope<Value>, warnings: Vec<Error>) -> Envelope<Value> {
    let diagnostics = envelope.diagnostics();
    let mut all = diagnostics.warnings().to_vec();
    all.extend(warnings);
    Envelope::new(
        envelope.command(),
        envelope.outcome().clone(),
        Diagnostics::new(
            all,
            diagnostics.not_done().to_vec(),
            diagnostics.checks().to_vec(),
        ),
        envelope.meta().clone(),
    )
}

/// The envelope of a command stopped before it ran, with no input received, or a failure when
/// `outcome` is none.
fn stopped(command: &str, outcome: Option<Outcome<Value>>) -> Envelope<Value> {
    let outcome =
        outcome.unwrap_or_else(|| Outcome::internal("The engine wrote a stop of another code."));
    let version = Command::from_id(command).map_or(NonZeroU32::MIN, Command::version);
    let meta = envelope::meta_of_bytes(version, b"", false, Vec::new());
    Envelope::new(command, outcome, Diagnostics::default(), meta)
}

/// Version of the engine, taken from the workspace manifest.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether the loop must stop and wait for a person at `step`.
#[must_use]
pub const fn is_approval(step: IssueStep) -> bool {
    matches!(step, IssueStep::Merge)
}

#[cfg(test)]
mod tests {
    use super::{
        COMMAND_INPUT, Error, ErrorReport, INTERNAL_ERROR, IssueStep, Pointer, Reason, Source,
        is_approval, reported,
    };
    use wayloop_schemas::value::{CommonDirPath, Line};

    /// An input beyond the counted bytes of an input in few bytes of text: more values than the
    /// bound allows, each counted [`VALUE_COST_BYTES`] for a text of two bytes. Its canonical
    /// JSON, which the envelope hashes, takes about 1 MiB, where one string beyond the bound
    /// takes 64 MiB and most of the time of the unit tests in a debug build (#430). The bound of
    /// one long string is tested where it is counted
    /// (`command::bounds::tests::a_value_is_within_the_bound_of_an_input_by_its_counted_bytes`).
    ///
    /// [`VALUE_COST_BYTES`]: crate::artifacts::locations::VALUE_COST_BYTES
    fn beyond_the_bound() -> serde_json::Value {
        use crate::artifacts::locations::VALUE_COST_BYTES;
        use crate::command::bounds::MAX_INPUT_BYTES;
        let many = MAX_INPUT_BYTES / VALUE_COST_BYTES + 1;
        let zeros = serde_json::Value::Array(vec![serde_json::Value::from(0); many]);
        let input = serde_json::json!({"documents": [], "x": zeros});
        assert!(serde_json::to_vec(&input).unwrap().len() < MAX_INPUT_BYTES / 32);
        input
    }

    #[test]
    fn warnings_of_the_runtime_follow_those_of_the_envelope_and_nothing_else_changes() {
        use core::num::NonZeroU32;
        use wayloop_schemas::{Check, Diagnostics, Envelope, NotDone, NotDoneReason, Outcome};
        let first = Error::new(COMMAND_INPUT, "First.", Pointer::root(), Reason::Type);
        let later = Error::new(COMMAND_INPUT, "Later.", Pointer::root(), Reason::State);
        let check = Check::new("document_kind");
        let envelope = Envelope::new(
            "init",
            Outcome::success(serde_json::json!({"changes": []})).unwrap(),
            Diagnostics::new(
                vec![first.clone()],
                vec![NotDone::new(check.clone(), NotDoneReason::NotBuilt)],
                vec![check],
            ),
            crate::envelope::meta_of_bytes(NonZeroU32::MIN, b"{}", false, Vec::new()),
        );
        let warned = super::warned(&envelope, vec![later.clone()]);
        assert_eq!(warned.diagnostics().warnings(), [first, later]);
        assert_eq!(
            warned.diagnostics().not_done(),
            envelope.diagnostics().not_done()
        );
        assert_eq!(
            warned.diagnostics().checks(),
            envelope.diagnostics().checks()
        );
        assert_eq!(warned.outcome(), envelope.outcome());
        assert_eq!(warned.meta(), envelope.meta());
        assert_eq!(warned.command(), envelope.command());
    }

    #[test]
    fn a_report_tells_its_outcome_and_a_mixed_one_is_a_failure() {
        let refusal = Error::new(COMMAND_INPUT, "Refused.", Pointer::root(), Reason::Type);
        let failure = Error::internal("Broken.");
        let refused = reported(ErrorReport::single(refusal.clone()));
        assert_eq!(refused.exit_code().code(), 1);
        let failed = reported(ErrorReport::single(failure.clone()));
        assert_eq!(failed.exit_code().code(), 5);
        assert_eq!(failed.report().unwrap().first().message(), "Broken.");
        for mixed in [[refusal.clone(), failure.clone()], [failure, refusal]] {
            let outcome = reported(ErrorReport::from_errors(mixed).unwrap());
            let first = outcome.report().unwrap().first().clone();
            assert_eq!(
                (first.code(), first.reason()),
                (&INTERNAL_ERROR, Reason::Internal)
            );
            assert!(first.message().contains("mixes"), "{first:?}");
        }
    }

    #[test]
    fn a_code_keeps_its_meaning_and_a_source_of_kind_ledger_gives_exit_code_3() {
        // SPEC-0004 R23, R40 class 7 (#500, decided by the maintainer on 2026-12-22):
        // `event_schema` of a command input exits with 1, the same code located at a line of the
        // ledger, as its verifier reports it, with 3; a failure of the engine exits with 5.
        let schema = Error::new(
            crate::ledger::EVENT_SCHEMA,
            "Refused.",
            Pointer::root(),
            Reason::UnknownField,
        );
        let line = Source::Ledger {
            ledger: CommonDirPath::new("wayloop/ledger/000000000000.jsonl"),
            line: Line::new(core::num::NonZeroU64::MIN),
        };
        let accepted = super::usage_error("init", "A stand-in for the envelope of a run.");
        let input = super::not_applied(&accepted, ErrorReport::single(schema.clone()));
        assert_eq!(input.exit_code().code(), 1);
        let located = schema.clone().with_location(line.clone());
        let loaded = super::not_applied(&accepted, ErrorReport::single(located.clone()));
        assert_eq!(loaded.exit_code().code(), 3);
        assert_eq!(loaded.outcome().report().unwrap().first(), &located);
        assert_eq!(
            (loaded.command(), loaded.meta()),
            (accepted.command(), accepted.meta())
        );
        let failure = Error::internal("Broken.").with_location(line);
        let failed = super::not_applied(&accepted, ErrorReport::single(failure));
        assert_eq!(failed.exit_code().code(), 5);
        let mixed = ErrorReport::from_errors([located, schema]).unwrap();
        let mixed = super::not_applied(&accepted, mixed);
        assert_eq!(mixed.exit_code().code(), 5);
        let message = mixed
            .outcome()
            .report()
            .unwrap()
            .first()
            .message()
            .to_owned();
        assert!(message.contains("mixes"), "{message}");
    }

    #[test]
    fn a_report_of_usage_errors_only_is_a_usage_error() {
        // SPEC-0004 R23: `reported` follows the one rule of `Outcome::of_report` (#500).
        let usage = Error::new(
            super::USAGE,
            "Not understood.",
            Pointer::root(),
            Reason::Syntax,
        );
        let report = ErrorReport::from_errors([usage.clone(), usage]).unwrap();
        assert_eq!(reported(report).exit_code().code(), 2);
    }

    #[test]
    fn a_value_beyond_the_bound_of_an_input_is_refused_before_any_check() {
        // #416: the entry point refuses an input value larger than the bound, with `length` at
        // the root, and runs no check.
        let written = refused_for_length(&beyond_the_bound());
        assert_eq!(written["diagnostics"]["checks"], serde_json::json!([]));
    }

    /// The envelope of `validate` on `input`, written as JSON, once checked to refuse the input
    /// with `command_input` and `length` at the root, exit code 1.
    fn refused_for_length(input: &serde_json::Value) -> serde_json::Value {
        let validate = super::Command::Validate;
        let envelope = crate::test_support::run_value(validate, input, super::Context::default());
        let written = serde_json::to_value(&envelope).unwrap();
        assert_eq!(written["error"]["code"], "command_input");
        assert_eq!(written["error"]["reason"], "length");
        assert_eq!(written["error"]["pointer"], "");
        assert_eq!(envelope.exit_code().code(), 1);
        written
    }

    #[test]
    fn a_value_nested_beyond_the_bound_gives_an_envelope_not_a_crash() {
        // #416: a value 200000 levels deep is refused with `length` at the root; its hash is
        // computed without recursion, and the test drops it without recursion too.
        use crate::command::bounds::tests::{dismantle, nested_value};
        // Not `json!`, which would copy the value by recursion.
        let mut input = serde_json::json!({"documents": []});
        input["x"] = nested_value(200_000);
        let written = refused_for_length(&input);
        assert_eq!(written["error"]["errors_omitted"], 0);
        dismantle(input["x"].take());
    }

    #[test]
    fn a_refused_version_and_a_value_beyond_the_bound_are_reported_together() {
        // #416, audit: `run` reports both errors, the version first, for a value and for its text.
        let input = beyond_the_bound();
        let context =
            super::Context::default().with_command_version(core::num::NonZeroU32::new(9).unwrap());
        let by_value = crate::test_support::run_value(super::Command::Validate, &input, context);
        let text = serde_json::to_vec(&input).unwrap();
        let by_text = crate::test_support::run_text(super::Command::Validate, &text, context);
        for envelope in [by_value, by_text] {
            let written = serde_json::to_value(&envelope).unwrap();
            let reasons: Vec<&str> = written["error"]["errors"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["reason"].as_str().unwrap())
                .collect();
            assert_eq!(reasons, ["enum", "length"], "{}", written["error"]);
        }
    }

    #[test]
    fn only_merge_is_an_approval_state() {
        let approvals: Vec<IssueStep> = IssueStep::ALL
            .into_iter()
            .filter(|s| is_approval(*s))
            .collect();
        assert_eq!(approvals, vec![IssueStep::Merge]);
    }
}
