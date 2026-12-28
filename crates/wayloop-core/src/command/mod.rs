//! The commands of the entry point (ADR 0028) and the context a channel passes with them.
//!
//! The enum [`Command`] is declared from the one list of the registry of `wayloop-schemas`
//! (SPEC-0004 R19, ADR 0030 G5), so that it has exactly the commands of the registry; each
//! command has its module here, which gives its data (plan of SPEC-0004, D5). The bounds of the
//! input of every command and the reading of an input sent as JSON text are in [`bounds`]; the
//! classes of SPEC-0004 R40 checked before the input is read, in [`checks`].

pub mod bounds;
pub mod checks;
mod config_show;
mod steps;
mod version;

use core::fmt;
use core::num::NonZeroU32;

use serde::Serialize;
use serde_json::Value;
use wayloop_schemas::contract::{Contract, Part};

use crate::{Code, DefaultApplied, DefaultReason, Diagnostics, Error, ErrorReport, Outcome};

pub use bounds::parse_json;
pub(crate) use config_show::hashed;

/// The input of a command is refused: it is not JSON, repeats a key, or breaks the input
/// schema of the command or one of the rules of its input. No other check runs.
pub const COMMAND_INPUT: Code = Code::new("command_input");

/// Why the engine applied the current version of a command: the channel did not request one
/// (ADR 0028, amended on 2026-11-20).
pub const CURRENT_COMMAND_VERSION: DefaultReason = DefaultReason::new("current_command_version");

wayloop_schemas::command_enum! {
    /// A command of the engine, one value per entry of the registry of `wayloop-schemas`, in
    /// its order. Its identifier, its versions and its attributes are those of its entry
    /// (ADR 0030 G5): one source for all of them.
    #[non_exhaustive]
    pub enum Command
}

impl Command {
    /// The contract of the command.
    #[must_use]
    pub const fn contract(self) -> &'static Contract {
        self.entry().contract
    }

    /// Identifier of the command, written in `command` of the envelope: the name of its
    /// contract.
    #[must_use]
    pub const fn id(self) -> &'static str {
        self.entry().id()
    }

    /// Current version of the input and output schemas of the command.
    #[must_use]
    pub const fn version(self) -> NonZeroU32 {
        self.entry().version()
    }

    /// Whether the engine runs `version` of the command: one of its versions
    /// (`CommandEntry::versions`), since a contract never drops a version (ADR 0030 G5).
    #[must_use]
    pub const fn runs(self, version: NonZeroU32) -> bool {
        self.entry().runs(version)
    }

    /// Whether the command runs without a refused user file, with the warning
    /// `user_config_ignored`, instead of being refused: `version`, `steps` and `validate`, so
    /// that a person can always ask the version and check the project (R36, R40 class 2). Every
    /// other command is refused for it.
    #[must_use]
    pub const fn ignores_refused_user_file(self) -> bool {
        matches!(self, Command::Version | Command::Steps | Command::Validate)
    }

    /// How the command takes the layers of the configuration at class 2 of R40: `config show`
    /// as its input, the commands of [`Command::ignores_refused_user_file`] without a refused
    /// user file, every other strictly.
    pub(crate) const fn layering(self) -> checks::Layering {
        if matches!(self, Command::ConfigShow) {
            checks::Layering::AsInput
        } else if self.ignores_refused_user_file() {
            checks::Layering::IgnoresRefusedUserFile
        } else {
            checks::Layering::Strict
        }
    }

    /// The command whose identifier is `id`.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.id() == id)
    }

    /// The command that the first words of a command line name, with the number of words it
    /// takes: the command whose words (`CommandEntry::words`) are the longest prefix of `words`,
    /// so that `config show` names `config_show` (plan of SPEC-0004, D2); none when no prefix
    /// names one. A command has one spelling on the command line, its words: its identifier
    /// written as one word, such as `config_show`, names nothing.
    #[must_use]
    pub fn from_words<S: AsRef<str>>(words: &[S]) -> Option<(Self, usize)> {
        let named: Vec<Vec<&str>> = Self::ALL
            .iter()
            .map(|c| c.entry().words().collect())
            .collect();
        let named: Vec<&[&str]> = named.iter().map(Vec::as_slice).collect();
        let (index, taken) = longest_prefix(words, &named)?;
        Self::ALL.get(index).map(|command| (*command, taken))
    }
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// The index in `named` of the command whose words are the longest prefix of `words`, word by
/// word, with the number of those words. Each command is compared once, on at most its own
/// words, so the work is bounded by the registry, whatever the number of words given.
fn longest_prefix<S: AsRef<str>>(words: &[S], named: &[&[&str]]) -> Option<(usize, usize)> {
    named
        .iter()
        .enumerate()
        .filter(|(_, own)| {
            !own.is_empty()
                && words.len() >= own.len()
                && own.iter().zip(words).all(|(w, given)| *w == given.as_ref())
        })
        .max_by_key(|(_, own)| own.len())
        .map(|(index, own)| (index, own.len()))
}

/// The settings of a channel, passed to the entry point with the command (ADR 0028; SPEC-0004,
/// section Interfaces): the engine computes their effect and reports them in the envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Context {
    dry_run: bool,
    command_version: Option<NonZeroU32>,
    read_only: Option<bool>,
    person_terminal: bool,
}

impl Context {
    /// The context with the version of the command the channel requests (ADR 0028, amended
    /// on 2026-11-20). Without one, the engine runs the current version and lists it in
    /// `meta.defaults_applied`; an unknown version is refused.
    #[must_use]
    pub const fn with_command_version(mut self, version: NonZeroU32) -> Self {
        self.command_version = Some(version);
        self
    }

    /// The version of the command the channel requested, if any.
    #[must_use]
    pub const fn command_version(self) -> Option<NonZeroU32> {
        self.command_version
    }

    /// The context with `dry_run` set: the command only reports the changes it would make.
    #[must_use]
    pub const fn with_dry_run(mut self, dry_run: bool) -> Self {
        self.dry_run = dry_run;
        self
    }

    /// Whether the command only reports the changes it would make, written in `meta.dry_run`.
    #[must_use]
    pub const fn dry_run(self) -> bool {
        self.dry_run
    }

    /// The context with read-only mode set to `read_only` (SPEC-0004 R25): true refuses every
    /// command that changes files, the tracker or the ledger, and false lifts the mode that
    /// `channel.read_only` of the configuration sets, since the context wins over it (R36).
    #[must_use]
    pub const fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = Some(read_only);
        self
    }

    /// The read-only mode the context sets, if any; without one, `channel.read_only` of the
    /// configuration decides.
    #[must_use]
    pub const fn read_only(self) -> Option<bool> {
        self.read_only
    }

    /// The context with `person_terminal` set: the channel is a person at an interactive
    /// terminal, the only channel that runs a `person_only` command (SPEC-0004 R19). The command
    /// line sets it when its standard input is a terminal; every other channel leaves it unset.
    #[must_use]
    pub const fn with_person_terminal(mut self, person_terminal: bool) -> Self {
        self.person_terminal = person_terminal;
        self
    }

    /// Whether the channel is a person at an interactive terminal.
    #[must_use]
    pub const fn person_terminal(self) -> bool {
        self.person_terminal
    }
}

/// What a command gave on an input within its bounds: its outcome, its diagnostics and the
/// defaults it applied to the input.
pub(crate) type Ran = (Outcome<Value>, Diagnostics, Vec<DefaultApplied>);

/// The outcome of `version` of `command` on `input`, an input within the bounds of an input,
/// from the module of the command; `version` is the version that runs, which the entry point
/// resolved from the context, `configuration` the effective configuration of its layers, none
/// for `config show`, which `init` records and `validate` reads its policy from (SPEC-0001
/// R21; #540), and `project_file` whether the layers hold a project file.
pub(crate) fn ran(
    command: Command,
    version: NonZeroU32,
    input: &Value,
    configuration: Option<&crate::config::Effective>,
    project_file: bool,
) -> Ran {
    match command {
        Command::Init => {
            let data = configuration.map(|effective| &effective.data);
            crate::init::ran(version, input, data, project_file)
        }
        Command::Validate => {
            let (outcome, diagnostics, defaults) =
                crate::artifacts::run(input, version, configuration);
            (crate::as_value(outcome), diagnostics, defaults)
        }
        Command::ConfigShow => config_show::ran(version, input),
        Command::Version => with_input(command, version, input, version::data),
        Command::Steps => with_input(command, version, input, steps::data),
    }
}

/// The outcome of a command whose data `data` gives once `input` passed the input schema of
/// `version`, with no diagnostics and no defaults.
fn with_input<D: Serialize>(
    command: Command,
    version: NonZeroU32,
    input: &Value,
    data: impl FnOnce() -> D,
) -> Ran {
    let outcome = match refused_input(command.contract(), version, input) {
        Err(failure) => Outcome::failed(ErrorReport::single(*failure)),
        Ok(Some(report)) => Outcome::refused(report),
        Ok(None) => Outcome::success(data()).map(crate::as_value),
    };
    let outcome = outcome.unwrap_or_else(|| {
        Outcome::internal("The engine wrote a report that mixes refusals and failures.")
    });
    (outcome, Diagnostics::default(), Vec::new())
}

/// The errors of `input` against the input schema of `version` of `contract`, its frozen
/// snapshot for an earlier version (ADR 0030 G5), each with the code [`COMMAND_INPUT`], in the
/// order found; none when it passes; the internal error that says why not when the schema is
/// not embedded or cannot be loaded.
pub(crate) fn refused_input(
    contract: &Contract,
    version: NonZeroU32,
    input: &Value,
) -> Result<Option<ErrorReport>, Box<Error>> {
    let Some(snapshot) = contract.embedded(Part::Schema, version) else {
        let path = contract.path(Part::Schema, version);
        return Err(Box::new(Error::internal(format!(
            "The schema {path} is not embedded."
        ))));
    };
    let schema = crate::artifacts::kinds::load(snapshot)?;
    Ok(schema.validate(input, COMMAND_INPUT).into_report())
}

#[cfg(test)]
mod tests {
    use super::{Command, Context};
    use serde_json::json;

    #[test]
    fn a_command_has_an_identifier_and_a_version() {
        assert_eq!(
            Command::ALL.map(Command::id),
            ["config_show", "init", "steps", "validate", "version"]
        );
        assert_eq!(Command::Validate.to_string(), "validate");
        assert_eq!(Command::Validate.version().get(), 1);
    }

    #[test]
    fn a_command_line_names_a_command_by_the_longest_prefix_of_its_words() {
        // SPEC-0004 plan D2: the words joined by `_` name an identifier of the registry.
        assert_eq!(
            Command::from_words(&["version"]),
            Some((Command::Version, 1))
        );
        assert_eq!(
            Command::from_words(&["steps", "x"]),
            Some((Command::Steps, 1))
        );
        assert_eq!(
            Command::from_words(&["validate", "--input", "-"]),
            Some((Command::Validate, 1))
        );
        for words in [&["nope"][..], &["config", "nope"], &[], &["Version"]] {
            assert_eq!(Command::from_words(words), None, "{words:?}");
        }
        // The longest prefix wins, and a prefix is never longer than the longest identifier.
        let named: [&[&str]; 3] = [&["config"], &["config", "show"], &["ledger", "verify"]];
        let found = |words: &[&str]| super::longest_prefix(words, &named);
        assert_eq!(found(&["config", "show", "x"]), Some((1, 2)));
        assert_eq!(found(&["config", "nope"]), Some((0, 1)));
        assert_eq!(found(&["ledger", "verify"]), Some((2, 2)));
        assert_eq!(found(&["ledger"]), None);
        // Review of #54, finding 3: a command has one spelling on the command line, its words;
        // its identifier written as one word names nothing.
        assert_eq!(found(&["config_show"]), None);
        assert_eq!(found(&["ledger_verify", "x"]), None);
    }

    #[test]
    fn the_context_carries_the_dry_run_and_the_command_version() {
        assert!(!Context::default().dry_run());
        assert!(Context::default().with_dry_run(true).dry_run());
        // SPEC-0004, section Interfaces: `read_only` is unset until a channel sets it, and
        // `person_terminal` is false.
        assert_eq!(Context::default().read_only(), None);
        assert_eq!(
            Context::default().with_read_only(false).read_only(),
            Some(false)
        );
        assert!(!Context::default().person_terminal());
        assert!(
            Context::default()
                .with_person_terminal(true)
                .person_terminal()
        );
        assert_eq!(Context::default().command_version(), None);
        let two = core::num::NonZeroU32::new(2).unwrap();
        assert_eq!(
            Context::default()
                .with_command_version(two)
                .command_version(),
            Some(two)
        );
    }

    /// The envelope of `command` run on `input` with the default context, as written.
    fn written(command: Command, input: &serde_json::Value) -> (serde_json::Value, u8) {
        let envelope = crate::test_support::run_value(command, input, Context::default());
        let code = envelope.exit_code().code();
        (serde_json::to_value(&envelope).unwrap(), code)
    }

    #[test]
    fn version_gives_the_name_of_the_engine_and_steps_the_steps_in_order() {
        // SPEC-0004, section version and steps; Q2.
        let (version, code) = written(Command::Version, &json!({}));
        assert_eq!(code, 0);
        assert_eq!(version["command"], "version");
        assert_eq!(version["data"], json!({"name": "wayloop"}));
        assert_eq!(version["meta"]["engine_version"], crate::VERSION);
        assert_eq!(version["meta"]["command_version"], 1);
        let (steps, code) = written(Command::Steps, &json!({}));
        assert_eq!(code, 0);
        let expected: Vec<&str> = crate::IssueStep::ALL.map(crate::IssueStep::id).to_vec();
        assert_eq!(steps["data"], json!({"issue_steps": expected}));
        assert_eq!(expected.first(), Some(&"claim"));
        assert_eq!(expected.last(), Some(&"merge"));
    }

    #[test]
    fn version_and_steps_refuse_a_member_their_input_does_not_have() {
        // Their input is the empty object, closed like every input (ADR 0009 C5).
        for command in [Command::Version, Command::Steps] {
            let (written, code) = written(command, &json!({"verbose": true}));
            assert_eq!(code, 1, "{command}");
            assert_eq!(written["error"]["code"], "command_input", "{command}");
            assert_eq!(written["error"]["reason"], "unknown_field", "{command}");
            assert_eq!(written["error"]["pointer"], "/verbose", "{command}");
            assert!(written.get("data").is_none(), "{command}");
        }
    }

    #[test]
    fn the_input_is_checked_against_the_schema_of_the_version_that_runs() {
        // Review of #54, finding 4: an earlier version is checked against its own frozen
        // snapshot (ADR 0030 G5), not against the current one. The fixture is `version` at a
        // version 2, whose snapshot does not exist; its version 1 is embedded.
        use crate::Reason;
        use core::num::NonZeroU32;
        use wayloop_schemas::contract::{Contract, VERSION};
        let two = NonZeroU32::new(2).unwrap();
        let fixture = Contract {
            version: two,
            ..VERSION
        };
        let refused = super::refused_input(&fixture, NonZeroU32::MIN, &json!({"x": 1}))
            .unwrap()
            .unwrap();
        assert_eq!(refused.first().reason(), Reason::UnknownField);
        assert_eq!(refused.first().pointer().as_str(), "/x");
        let accepted = super::refused_input(&fixture, NonZeroU32::MIN, &json!({})).unwrap();
        assert!(accepted.is_none());
        let missing = super::refused_input(&fixture, two, &json!({})).unwrap_err();
        assert!(
            missing.message().contains("commands/version/v2.json"),
            "{missing:?}"
        );
    }

    #[test]
    fn a_command_is_found_by_its_identifier_and_runs_its_versions() {
        assert_eq!(Command::from_id("validate"), Some(Command::Validate));
        assert_eq!(Command::from_id("Validate"), None);
        assert_eq!(Command::from_id(""), None);
        let current = Command::Validate.version();
        assert!(Command::Validate.runs(core::num::NonZeroU32::MIN));
        assert!(Command::Validate.runs(current));
        assert!(!Command::Validate.runs(current.saturating_add(1)));
        assert_eq!(Command::Validate.contract().name, "validate");
    }
}
