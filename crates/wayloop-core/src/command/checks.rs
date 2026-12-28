//! The classes of SPEC-0004 R40 that the engine checks before it reads the input: (1) the
//! version of the command requested by the context, (2) the configuration given as the layers
//! of the entry point, (3) a `person_only` command sent through a channel that is not a
//! person's interactive terminal, (4) read-only mode (R25). The errors of one class stop the
//! command, so that no later class runs. The entry point reads the input after them (class 5)
//! and runs the command (class 6); the load and the integrity of the ledger (7), a retry (8), the
//! expected revision (9) and the guards (10) follow in that order once the commands that read
//! and change the ledger exist (plan of SPEC-0004, D6).
//!
//! Classes 3 and 4 read the attributes of a command from its entry in the registry
//! ([`CommandEntry`]: `person_only` and `changes`), never from a list of their own, so that a
//! command added to the registry is checked by what its entry says (R19). Class 2 takes the
//! layers as the `Layering` of the command says, a rule of R36 the core keeps for `config
//! show`, `version`, `steps` and `validate`.

use core::num::NonZeroU32;

use wayloop_schemas::contract::CommandEntry;

use super::{COMMAND_INPUT, CURRENT_COMMAND_VERSION, Context};
use crate::config::{self, Layers};
use crate::{Code, DefaultApplied, Error, ErrorReport, Pointer, Reason};

/// A command that changes files, the tracker or the ledger was requested while read-only mode
/// is in force: reason `state`, pointer `""` (SPEC-0004 R25, section Errors).
pub const READ_ONLY: Code = Code::new("read_only");

/// A command that only a person at an interactive terminal may run was sent through another
/// channel: reason `state`, pointer `""` (SPEC-0004 R19, R40; SPEC-0003, section Person-only
/// commands).
pub const PERSON_ONLY: Code = Code::new("person_only");

/// How a command takes the layers of the configuration at class 2 of R40.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layering {
    /// `config show`: the layers are its input, checked with it at class 6, not at class 2.
    AsInput,
    /// `version`, `steps` and `validate`: a refused user file is dropped with the warning
    /// `user_config_ignored` (R36).
    IgnoresRefusedUserFile,
    /// Every other command: a refused layer refuses the command.
    Strict,
}

/// What the classes 1 to 4 let through: the version that runs, the default of the version when
/// the context requested none, and the warnings of the configuration.
#[derive(Debug)]
pub(crate) struct Admitted {
    /// The version of the command that runs.
    pub(crate) version: NonZeroU32,
    /// The default applied to the version, when the context requested none.
    pub(crate) defaults: Vec<DefaultApplied>,
    /// The warnings of the layers of the configuration, in the order found.
    pub(crate) warnings: Vec<Error>,
    /// The effective configuration of the layers; none for `config show`, whose layers are its
    /// input.
    pub(crate) configuration: Option<config::Effective>,
}

/// Why a command stopped at one of the classes 1 to 4.
#[derive(Debug)]
pub(crate) enum Stop {
    /// Class 1: the version requested is not one the engine runs. The entry point follows it
    /// with the errors of reading the input that have the code `command_input`, the one
    /// exception of R40.
    Version(ErrorReport),
    /// Classes 2 to 4: the refusal, with the version that would have run, its default and the
    /// warnings found before it.
    Refused {
        /// The version of the command that would have run.
        version: NonZeroU32,
        /// The default applied to the version.
        defaults: Vec<DefaultApplied>,
        /// The warnings of the configuration found before the refusal.
        warnings: Vec<Error>,
        /// The errors of the class reached.
        report: ErrorReport,
    },
}

/// The classes 1 to 4 of R40 for the command of `entry`, taking its layers as `layering`
/// says, with the settings of the channel in `context` and the configuration in `layers`.
///
/// # Errors
///
/// The [`Stop`] of the first class that refuses the command.
pub(crate) fn admitted(
    entry: &CommandEntry,
    layering: Layering,
    context: Context,
    layers: &Layers,
) -> Result<Admitted, Box<Stop>> {
    let (version, defaults) = requested(entry, context).map_err(|r| Box::new(Stop::Version(*r)))?;
    let refused = |warnings, report| {
        Box::new(Stop::Refused {
            version,
            defaults: defaults.clone(),
            warnings,
            report,
        })
    };
    let (warnings, read_only_of_layers, configuration) = match layering {
        Layering::AsInput => (Vec::new(), false, None),
        Layering::IgnoresRefusedUserFile | Layering::Strict => {
            let ignores = layering == Layering::IgnoresRefusedUserFile;
            match config::checked(layers, ignores) {
                Ok(checked) => {
                    let effective = config::Effective {
                        data: checked.data,
                        places: checked.places,
                    };
                    (checked.warnings, checked.read_only, Some(effective))
                }
                Err(refusal) => return Err(refused(refusal.warnings, refusal.report)),
            }
        }
    };
    if let Some(error) = channel_refusal(entry, context, read_only_of_layers) {
        return Err(refused(warnings, ErrorReport::single(error)));
    }
    Ok(Admitted {
        version,
        defaults,
        warnings,
        configuration,
    })
}

/// The refusal of classes 3 and 4 for the command of `entry` sent with `context`, with
/// `read_only_of_layers` the value of `channel.read_only` of the configuration; none when the
/// channel may run it. Read-only mode is set by the context, else by the configuration (R25,
/// R36): a context that sets it, to true or to false, wins over the configuration.
fn channel_refusal(
    entry: &CommandEntry,
    context: Context,
    read_only_of_layers: bool,
) -> Option<Error> {
    let id = entry.id();
    if entry.person_only && !context.person_terminal() {
        let message = format!(
            "The command {id} runs only for a person at an interactive terminal, and this \
             channel is not one."
        );
        return Some(Error::new(
            PERSON_ONLY,
            message,
            Pointer::root(),
            Reason::State,
        ));
    }
    let read_only = context.read_only().unwrap_or(read_only_of_layers);
    if read_only && !entry.changes_nothing() {
        let changed: Vec<&str> = entry.changes.iter().map(|c| c.id()).collect();
        let message = format!(
            "Read-only mode is in force, and the command {id} changes {}.",
            changed.join(", ")
        );
        return Some(Error::new(
            READ_ONLY,
            message,
            Pointer::root(),
            Reason::State,
        ));
    }
    None
}

/// The version of the command of `entry` the context requests, with the default applied when
/// it requests none, or the refusal of a version the engine does not run; a failure of the
/// engine when the default cannot be written, never a default dropped.
fn requested(
    entry: &CommandEntry,
    context: Context,
) -> Result<(NonZeroU32, Vec<DefaultApplied>), Box<ErrorReport>> {
    let current = entry.version();
    let Some(version) = context.command_version() else {
        let Some(default) =
            DefaultApplied::new(Pointer::root(), current.get(), CURRENT_COMMAND_VERSION)
        else {
            let message = "The default version of the command is written as null.";
            return Err(Box::new(ErrorReport::single(Error::internal(message))));
        };
        let message = format!("No version of the command was requested: version {current} runs.");
        return Ok((current, vec![default.with_message(message)]));
    };
    if entry.runs(version) {
        return Ok((version, Vec::new()));
    }
    let command = entry.id();
    let known: Vec<u32> = entry.versions().map(NonZeroU32::get).collect();
    let message = format!(
        "The command {command} has no version {version}; the versions it runs are 1 to {current}."
    );
    Err(Box::new(ErrorReport::single(
        Error::new(COMMAND_INPUT, message, Pointer::root(), Reason::Enum).with_expected(known),
    )))
}

#[cfg(test)]
mod tests {
    use super::{Admitted, Layering, PERSON_ONLY, READ_ONLY, Stop, admitted};
    use crate::command::Context;
    use crate::config::Layers;
    use core::num::NonZeroU32;
    use serde_json::json;
    use wayloop_schemas::contract::{Changed, CommandEntry, VERSION_ENTRY};

    /// An entry made in the test: the command `version` with other attributes, since no command
    /// of the registry changes anything or is `person_only` yet (SPEC-0004 T4).
    fn entry(changes: &'static [Changed], person_only: bool) -> CommandEntry {
        CommandEntry {
            changes,
            person_only,
            ..VERSION_ENTRY
        }
    }

    /// The layers with `channel.read_only` set to `value` in the project file.
    fn read_only_layers(value: bool) -> Layers {
        serde_json::from_value(json!({
            "project": {
                "format": "document",
                "document": {"channel": {"read_only": value}},
                "lines": {"/channel": 1, "/channel/read_only": 2}
            }
        }))
        .unwrap()
    }

    /// The code, the reason and the pointer of the only error of a refusal at classes 2 to 4.
    fn refusal(found: Result<Admitted, Box<Stop>>) -> (String, String, String, usize) {
        let Err(stop) = found else {
            panic!("admitted: {found:?}");
        };
        match *stop {
            Stop::Refused { report, .. } => {
                let first = report.first();
                (
                    first.code().id().to_owned(),
                    first.reason().id().to_owned(),
                    first.pointer().as_str().to_owned(),
                    report.errors().count(),
                )
            }
            Stop::Version(report) => panic!("refused version: {report:?}"),
        }
    }

    #[test]
    fn a_command_that_changes_files_is_refused_in_read_only_mode() {
        // R25, AC42: `read_only`, reason `state`, pointer `""`.
        let files = entry(&[Changed::Files], false);
        let context = Context::default().with_read_only(true);
        let empty = Layers::default();
        let found = admitted(&files, Layering::Strict, context, &empty);
        let expected = ("read_only".to_owned(), "state".to_owned(), String::new(), 1);
        assert_eq!(refusal(found), expected);
        assert_eq!(READ_ONLY.id(), "read_only");
        // A command that changes nothing runs as usual in read-only mode.
        let nothing = entry(&[], false);
        assert!(admitted(&nothing, Layering::Strict, context, &empty).is_ok());
        // Out of read-only mode, the command that changes files runs.
        assert!(admitted(&files, Layering::Strict, Context::default(), &empty).is_ok());
    }

    #[test]
    fn a_refused_version_comes_before_read_only_mode() {
        // AC42: with `--command-version 9`, the report holds only `enum`.
        let files = entry(&[Changed::Files, Changed::Ledger], true);
        let nine = NonZeroU32::new(9).unwrap();
        let context = Context::default()
            .with_read_only(true)
            .with_command_version(nine);
        let refused = read_only_layers(true);
        let Err(stop) = admitted(&files, Layering::Strict, context, &refused) else {
            panic!("admitted");
        };
        let Stop::Version(report) = *stop else {
            panic!("{stop:?}");
        };
        let reasons: Vec<&str> = report.errors().map(|e| e.reason().id()).collect();
        assert_eq!(reasons, ["enum"]);
        assert_eq!(report.first().code().id(), "command_input");
    }

    #[test]
    fn read_only_mode_comes_from_the_layers_and_the_context_wins_over_them() {
        // R25, R36: `channel.read_only` of a layer sets read-only mode; the context, set to
        // true or to false, wins over it.
        let files = entry(&[Changed::Files], false);
        let on = read_only_layers(true);
        let off = read_only_layers(false);
        let code = |layers: &Layers, context: Context| {
            admitted(&files, Layering::Strict, context, layers)
                .err()
                .map(|stop| match *stop {
                    Stop::Refused { report, .. } => report.first().code().id().to_owned(),
                    Stop::Version(report) => panic!("{report:?}"),
                })
        };
        let read_only = Some("read_only".to_owned());
        assert_eq!(code(&on, Context::default()), read_only);
        assert_eq!(code(&off, Context::default()), None);
        assert_eq!(code(&on, Context::default().with_read_only(false)), None);
        assert_eq!(
            code(&off, Context::default().with_read_only(true)),
            read_only
        );
        // `config show` takes its layers as its input: they set no mode at class 2.
        let as_input = admitted(&files, Layering::AsInput, Context::default(), &on);
        assert!(as_input.is_ok());
    }

    #[test]
    fn a_person_only_command_runs_only_on_a_person_terminal() {
        // R19, R40 class 3, AC45 on an entry made in the test.
        let person = entry(&[], true);
        let empty = Layers::default();
        let found = admitted(&person, Layering::Strict, Context::default(), &empty);
        let expected = (
            "person_only".to_owned(),
            "state".to_owned(),
            String::new(),
            1,
        );
        assert_eq!(refusal(found), expected);
        assert_eq!(PERSON_ONLY.id(), "person_only");
        let terminal = Context::default().with_person_terminal(true);
        assert!(admitted(&person, Layering::Strict, terminal, &empty).is_ok());
    }

    #[test]
    fn an_ignored_user_file_keeps_its_warning_beside_a_later_refusal() {
        // R36, R40: a refused user file dropped at class 2 gives `user_config_ignored`, which the
        // refusal `person_only` of class 3 keeps among its warnings.
        let person = entry(&[], true);
        let refused: Layers = serde_json::from_value(json!({
            "user": {"format": "document", "document": {"channel": {"x9key": 1}}}
        }))
        .unwrap();
        let found = admitted(
            &person,
            Layering::IgnoresRefusedUserFile,
            Context::default(),
            &refused,
        );
        let Err(stop) = found else {
            panic!("admitted: {found:?}");
        };
        let Stop::Refused {
            warnings, report, ..
        } = *stop
        else {
            panic!("{stop:?}");
        };
        assert_eq!(report.first().code(), &PERSON_ONLY);
        let codes: Vec<&str> = warnings.iter().map(|w| w.code().id()).collect();
        assert_eq!(codes, ["user_config_ignored"]);
    }

    #[test]
    fn the_classes_one_to_four_stop_in_their_order() {
        // AC42 on an entry made in the test that changes files and is `person_only`: every
        // fault at once gives class 1 only; removing them in the order of R40 reveals each class
        // with its code.
        let entry = entry(&[Changed::Files], true);
        let nine = NonZeroU32::new(9).unwrap();
        let unopened: Layers =
            serde_json::from_value(json!({"project": {"format": "unopened"}})).unwrap();
        let read_only = Context::default().with_read_only(true);
        let code = |context: Context, layers: &Layers| match admitted(
            &entry,
            Layering::Strict,
            context,
            layers,
        ) {
            Ok(_) => "admitted".to_owned(),
            Err(stop) => match *stop {
                Stop::Version(report) | Stop::Refused { report, .. } => {
                    report.first().code().id().to_owned()
                }
            },
        };
        let all = read_only.with_command_version(nine);
        assert_eq!(code(all, &unopened), "command_input");
        assert_eq!(code(read_only, &unopened), "input_unreadable");
        let empty = Layers::default();
        assert_eq!(code(read_only, &empty), "person_only");
        let terminal = read_only.with_person_terminal(true);
        assert_eq!(code(terminal, &empty), "read_only");
        assert_eq!(code(terminal.with_read_only(false), &empty), "admitted");
    }

    /// The codes and reasons of the report of `envelope`, with its exit code; none for data.
    fn report(envelope: &crate::Envelope<serde_json::Value>) -> (Vec<(String, String)>, u8) {
        let written = serde_json::to_value(envelope).unwrap();
        let errors = written["error"]["errors"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let found = errors
            .iter()
            .map(|e| {
                (
                    e["code"].as_str().unwrap().to_owned(),
                    e["reason"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        (found, envelope.exit_code().code())
    }

    #[test]
    fn the_classes_of_a_command_that_exists_stop_in_their_order_at_the_entry_point() {
        // AC42 for the commands that exist: classes 1, 2, 5 and 6 at once give class 1 with the
        // errors of reading the input text, `enum` then `syntax` and nothing else; removing the
        // faults in the order of R40 reveals each class with its code and its exit code.
        use crate::{Command, Input, run};
        let nine = NonZeroU32::new(9).unwrap();
        let unopened: Layers =
            serde_json::from_value(json!({"project": {"format": "unopened"}})).unwrap();
        let empty = Layers::default();
        let pair = |code: &str, reason: &str| (code.to_owned(), reason.to_owned());
        let at = |context: Context, layers: &Layers, text: &[u8]| {
            report(&run(Command::Validate, Input::Text(text), &context, layers))
        };
        let all = Context::default().with_command_version(nine);
        let syntax = pair("command_input", "syntax");
        assert_eq!(
            at(all, &unopened, b"{"),
            (vec![pair("command_input", "enum"), syntax.clone()], 1)
        );
        let class_2 = at(Context::default(), &unopened, b"{");
        assert_eq!(class_2, (vec![pair("input_unreadable", "state")], 3));
        assert_eq!(at(Context::default(), &empty, b"{"), (vec![syntax], 1));
        let unknown = br#"{"documents": [], "x": 1}"#;
        let class_6 = at(Context::default(), &empty, unknown);
        assert_eq!(class_6, (vec![pair("command_input", "unknown_field")], 1));
        assert_eq!(
            at(Context::default(), &empty, br#"{"documents": []}"#),
            (vec![], 0)
        );
    }

    #[test]
    fn an_unknown_and_a_missing_member_are_reported_together() {
        // AC15: `error` with both errors, no `data`, exit code 1.
        let envelope = crate::test_support::run_value(
            crate::Command::Validate,
            &json!({"x": 1}),
            Context::default(),
        );
        let (mut found, code) = report(&envelope);
        found.sort();
        let expected = [
            ("command_input", "missing"),
            ("command_input", "unknown_field"),
        ]
        .map(|(c, r)| (c.to_owned(), r.to_owned()));
        assert_eq!((found.as_slice(), code), (&expected[..], 1));
        assert!(envelope.outcome().data().is_none());
    }

    #[test]
    fn a_dry_run_of_a_command_that_changes_nothing_gives_its_data() {
        // R26: the command runs as usual, with `meta.dry_run` true; nothing reads state, so
        // `meta.revision` is absent (R12).
        let changing = crate::Command::ALL
            .into_iter()
            .filter(|c| !c.entry().changes_nothing());
        assert_eq!(changing.collect::<Vec<_>>(), [crate::Command::Init]);
        // `init` changes files and the ledger: its dry run is in the tests of `init`.
        for command in crate::Command::ALL
            .into_iter()
            .filter(|c| c.entry().changes_nothing())
        {
            let context = Context::default().with_dry_run(true);
            let input = match command {
                crate::Command::Validate => json!({"documents": []}),
                _ => json!({}),
            };
            let envelope = crate::test_support::run_value(command, &input, context);
            assert_eq!(envelope.exit_code().code(), 0, "{command}");
            assert!(envelope.meta().dry_run(), "{command}");
            assert_eq!(envelope.meta().revision(), None, "{command}");
            assert!(envelope.outcome().data().is_some(), "{command}");
        }
    }
}
