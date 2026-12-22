//! `wayloop` command-line interface. An adapter: it parses arguments, calls the core and
//! prints JSON. It holds no decision logic (ADR 0001, ADR 0028).
//!
//! Every command of the registry is named by its words, its identifier split at underscores:
//! the core maps the first words of the command line to a command by the longest prefix
//! (`Command::from_words`, plan of SPEC-0004, D2); when no prefix names one, the usage envelope
//! names the first word. `wayloop --version` is the alias of `wayloop version` (SPEC-0004 Q2).
//! Every command takes its canonical input from `--input <file|->`, the requested version from
//! `--command-version <n>` and a dry run from `--dry-run` (SPEC-0004 R26, R39); the context also
//! says whether the channel is a person at an interactive terminal, true when standard input is
//! a terminal (R19), which the engine reads to refuse a `person_only` command; without
//! `--input`, `config show` sends the layers of the configuration it reads, and a command other
//! than `validate` sends the empty object, the input of `version` and `steps`.
//!
//! The configuration (SPEC-0004 R7, R34 to R36, R39): the command line reads the project file
//! `wayloop.toml` of the current folder, the user file at the place of section Configuration,
//! every environment variable whose name starts with `WAYLOOP_` and no other, and the values of
//! `--set <section>.<key>=<value>`, given once per key in the order given, with `wayloop-runtime`,
//! and passes them to the entry point as its layers; `config show` takes them as its input
//! instead, and with `--input` it reads nothing else, so `--set` is then a usage error (two forms
//! together). Why a file was not opened, with its path, goes to standard error when the command
//! does not succeed.
//!
//! `wayloop validate [<path>...] [--base <ref>] [--command-version <n>]` reads the stored
//! artifacts of the project in the current folder with `wayloop-runtime`: every artifact at the
//! locations of the core, or the files named, as one set, with the statuses of the stored
//! artifacts at the git reference `--base`, by default the default branch (SPEC-0001 R13,
//! R19). `wayloop validate --input <file|->` reads the canonical input as JSON instead, from a
//! regular file or standard input, at most one byte beyond the bound of an input of the core,
//! which refuses a longer one (#416). Either way the input goes to the entry point of the core
//! with the requested version in the context, and the command line prints the envelope exactly
//! as the core writes it and exits with the exit code of the envelope. A command line that is
//! not understood, a path named outside the project included (exit code 2), and an input or a
//! file that cannot be read (exit code 3) also print an envelope, built by the core; the
//! message for a person, with the path, goes to standard error.
//!
//! `wayloop init [--run-by <handle>]` gathers what exists of the structure of the project and of
//! its ledger, with the time of the clock and the random bytes of a new ledger identifier, as the
//! input of `init`, and applies the plan of the core when the envelope succeeds (module `init`).
//!
//! No path panics: `println!` would panic when standard output is closed, so the output is
//! written with `writeln!` and every failure becomes an exit code of ADR 0009 C7, read from the
//! one table of the numbers, `wayloop_core::ExitCode::code`.

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "an adapter performs I/O: the lists of clippy.toml bind the pure crates only"
)]

use core::num::NonZeroU32;
use std::ffi::OsString;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::Value;
use wayloop_core::artifacts::locations::{self, Refused};
use wayloop_core::command::bounds::MAX_INPUT_BYTES;
use wayloop_core::config::{Flag, Layers};
use wayloop_core::{
    Command, Context, Envelope, Input, Reason, envelope_json, is_default_ignorable, usage_error,
};
use wayloop_runtime::config::{Gathered, UserPlace, gather, is_configuration_variable, user_place};
use wayloop_runtime::project::{self, LoadError};
use wayloop_runtime::regular::{FinalLink, open_regular};

mod init;

/// The alias of `wayloop version` (SPEC-0004 Q2).
const VERSION_FLAG: &str = "--version";

/// The options of every command, for a person.
const OPTIONS: &str = "[--input <file|->] [--command-version <n>] [--dry-run] \
     [--set <section>.<key>=<value>]...";

/// The options of `validate`, for a person.
const VALIDATE_OPTIONS: &str = "The options are --input <file|->, --base <ref>, \
     --command-version <n> and --dry-run, each once, and --set <section>.<key>=<value>, once \
     per key; paths and --base without --input.";

/// The options of every other command, for a person.
const COMMAND_OPTIONS: &str = "The options are --input <file|->, --command-version <n> and \
     --dry-run, each once, and --set <section>.<key>=<value>, once per key; config show takes \
     --set without --input.";

/// The options of `init`, for a person.
const INIT_OPTIONS: &str = "The options are --run-by <handle>, --input <file|->, \
     --command-version <n> and --dry-run, each once, and --set <section>.<key>=<value>, once per \
     key; --run-by without --input.";

/// The usage error of a `--set` without `=` (R39).
const SET_WITHOUT_VALUE: &str = "--set takes <section>.<key>=<value>, with =.";

/// The usage line, for a person, on standard error: every command of the registry by its
/// words, with the options of every command and those of `validate`.
fn usage_line() -> String {
    let commands: Vec<String> = Command::ALL
        .iter()
        .map(|c| c.entry().words().collect::<Vec<_>>().join(" "))
        .collect();
    format!(
        "Commands: {}, each with {OPTIONS}; validate also [<path>...] [--base <ref>] without \
         --input; init also --run-by <handle> without --input.",
        commands.join(", ")
    )
}

/// What a run did: its exit code and a message for a person, if any, for standard error.
#[derive(Debug)]
struct Ran {
    code: ExitCode,
    message: Option<String>,
}

/// Why a run of the command line could not print its result, and the exit code of ADR 0009
/// C7 for each case.
#[derive(Debug)]
enum Failure {
    /// Standard output could not be written, for example a closed pipe: exit code 3.
    Output(io::Error),
    /// The envelope could not be written as JSON: exit code 5.
    Envelope(String),
    /// The input read from the project could not be written as JSON: exit code 5.
    Input(String),
}

impl Failure {
    /// The exit code, from the one table of the numbers.
    fn exit_code(&self) -> ExitCode {
        let code = match self {
            Failure::Output(_) => wayloop_core::ExitCode::EnvironmentError,
            Failure::Envelope(_) | Failure::Input(_) => wayloop_core::ExitCode::InternalError,
        };
        ExitCode::from(code.code())
    }
}

/// What the command line reads around the command: the folder of the project, the place of the
/// user file, the environment variables and whether standard input is a terminal, from the
/// process in `main` and given by the tests.
struct World {
    root: PathBuf,
    user: UserPlace,
    variables: Vec<(OsString, OsString)>,
    /// Whether standard input is an interactive terminal: the channel is then a person's
    /// (SPEC-0004 R19), passed as `person_terminal` in the context.
    terminal: bool,
    /// The clock, in seconds since 1970, read by `init` for the time of the genesis events.
    clock: fn() -> Option<u64>,
    /// The random bytes of the identifier of a new ledger, read by `init`.
    random: fn() -> io::Result<[u8; 16]>,
}

impl World {
    /// `context`, the context of the options of the command line, with what the world says of
    /// the channel: a person at an interactive terminal when standard input is one (R19).
    const fn context(&self, context: Context) -> Context {
        context.with_person_terminal(self.terminal)
    }

    /// The world of this process: its current folder, the user file at the place its variables
    /// give, and its variables.
    fn of_process() -> Self {
        Self {
            root: PathBuf::from("."),
            user: user_place(|name| std::env::var_os(name), cfg!(windows)),
            // The variables of the configuration only (R35): no other is kept or copied.
            variables: std::env::vars_os()
                .filter(|(name, _)| is_configuration_variable(name))
                .collect(),
            terminal: io::stdin().is_terminal(),
            clock: wayloop_runtime::init::unix_seconds,
            random: wayloop_runtime::init::random_bytes,
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut stdout = io::stdout().lock();
    let world = World::of_process();
    let (code, message) = match run(&args, &world, &mut io::stdin().lock(), &mut stdout) {
        Ok(ran) => (ran.code, ran.message),
        Err(failure) => {
            let message = match &failure {
                Failure::Output(error) => format!("cannot write the output: {error}"),
                Failure::Envelope(error) => format!("cannot write the envelope: {error}"),
                Failure::Input(error) => format!("cannot write the input: {error}"),
            };
            (failure.exit_code(), Some(message))
        }
    };
    if let Some(message) = message {
        // A failure to write the message to standard error leaves nothing else to report to:
        // the exit code still carries the outcome.
        let _ = writeln!(io::stderr().lock(), "wayloop: {}", printable(&message));
    }
    code
}

/// `text` with its control characters and the characters ignorable by default (zero-width
/// spaces and joiners, marks, embeddings, overrides and isolates of direction, and the others
/// of the one list of the core) escaped as Rust writes them (a line break as `\n`, an escape as
/// `\u{1b}`), so that a path or a name read from the project can neither move the cursor nor
/// show other text than it holds.
fn printable(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() || is_default_ignorable(c) {
                c.escape_default().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// Runs one command in `world`, reading standard input from `stdin`, and writes its JSON result
/// to `out`.
fn run(
    args: &[String],
    world: &World,
    stdin: &mut impl Read,
    out: &mut impl Write,
) -> Result<Ran, Failure> {
    let first = args.first().map(String::as_str);
    let named = if first == Some(VERSION_FLAG) {
        Some((Command::Version, 1))
    } else {
        Command::from_words(args)
    };
    let Some((command, taken)) = named else {
        // The usage envelope names the first word given, even an option (plan of SPEC-0004, D2).
        let command = first.unwrap_or_default();
        let detail = if command.is_empty() {
            "No command was given."
        } else if command.starts_with("--") {
            "An option was given before a command."
        } else {
            "The command is not known."
        };
        return usage(command, detail, out);
    };
    let options = match Options::parse(command, args.get(taken..).unwrap_or_default()) {
        Ok(options) => options,
        Err(detail) => return usage(command.id(), detail, out),
    };
    // `config show` with `--input` takes its layers whole from the input and reads nothing.
    let gathered = if command == Command::ConfigShow && options.input.is_some() {
        Gathered {
            layers: Layers::default(),
            notes: Vec::new(),
        }
    } else {
        gather(
            &world.root,
            &world.user,
            world.variables.clone(),
            options.flags,
        )
    };
    let at = Call {
        root: &world.root,
        command,
        context: world.context(options.context),
        layers: &gathered.layers,
        notes: &gathered.notes,
    };
    if command == Command::Init {
        return init::run(&at, world, (options.input, options.run_by), stdin, out);
    }
    match options.input {
        Some(path) => from_input(&at, path, stdin, out),
        None if options.project => from_project(&at, &options.paths, options.reference, out),
        // `config show`: its layers are its input (SPEC-0004 R39).
        None if command == Command::ConfigShow => {
            let input = serde_json::to_value(&gathered.layers)
                .map_err(|e| Failure::Input(e.to_string()))?;
            at.print_run(Input::Value(&input), out, None)
        }
        // A command without a member in its input: the empty object (SPEC-0004, section
        // version and steps).
        None => at.print_run(
            Input::Value(&Value::Object(serde_json::Map::new())),
            out,
            None,
        ),
    }
}

/// A command to run, with its context, the layers of the configuration and the notes of the
/// files that were not opened.
struct Call<'a> {
    /// The folder of the project.
    root: &'a Path,
    command: Command,
    context: Context,
    layers: &'a Layers,
    notes: &'a [String],
}

impl Call<'_> {
    /// Runs the command on `input` and prints its envelope, with `message` for a person and the
    /// notes of the files not opened when the command did not succeed (exit codes 0 and 4 print
    /// nothing on standard error, R39).
    fn print_run(
        &self,
        input: Input<'_>,
        out: &mut impl Write,
        message: Option<String>,
    ) -> Result<Ran, Failure> {
        let envelope = wayloop_core::run(self.command, input, &self.context, self.layers);
        let quiet = matches!(envelope.exit_code().code(), 0 | 4);
        let lines: Vec<String> = message
            .into_iter()
            .chain(self.notes.iter().cloned())
            .collect();
        let message = (!quiet && !lines.is_empty()).then(|| lines.join("; "));
        print(&envelope, out, message)
    }
}

/// The options of a command line after the words of its command.
struct Options<'a> {
    /// Whether the command gathers its input from the project when `--input` is not given:
    /// `validate` only; it alone takes `--base` and paths.
    project: bool,
    /// The file of `--input`, `-` for standard input.
    input: Option<&'a str>,
    /// The git reference of `--base`, for `validate` only.
    reference: Option<&'a str>,
    /// The paths named, for `validate` only.
    paths: Vec<&'a str>,
    /// The context, with the version of `--command-version` and the dry run of `--dry-run`.
    context: Context,
    /// The values of `--set`, in the order given.
    flags: Vec<Flag>,
    /// The tracker handle of `--run-by`, for `init` only: the person who runs it.
    run_by: Option<&'a str>,
}

impl<'a> Options<'a> {
    /// The options of `command` in `args`, or the detail of the usage error: an option given
    /// twice, unknown or without its value, a `--set` without `=`, for `validate` paths or
    /// `--base` with `--input`, and for `config show` `--set` with `--input`; `--base` and
    /// paths belong to `validate` only. A key given twice in `--set` is the engine's to refuse
    /// (R39).
    fn parse(command: Command, args: &'a [String]) -> Result<Self, &'static str> {
        let (project, refused) = match command {
            Command::Validate => (true, VALIDATE_OPTIONS),
            Command::Init => (false, INIT_OPTIONS),
            _ => (false, COMMAND_OPTIONS),
        };
        let mut options = Options {
            project,
            input: None,
            reference: None,
            paths: Vec::new(),
            context: Context::default(),
            flags: Vec::new(),
            run_by: None,
        };
        let (mut version_given, mut dry_run_given) = (false, false);
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--input" if options.input.is_none() => {
                    options.input = Some(args.next().ok_or(refused)?.as_str());
                }
                "--base" if options.project && options.reference.is_none() => {
                    options.reference = Some(args.next().ok_or(refused)?.as_str());
                }
                "--run-by" if command == Command::Init && options.run_by.is_none() => {
                    options.run_by = Some(args.next().ok_or(refused)?.as_str());
                }
                "--command-version" if !version_given => {
                    let version = args
                        .next()
                        .and_then(|n| n.parse::<u32>().ok())
                        .and_then(NonZeroU32::new)
                        .ok_or("--command-version takes an integer from 1.")?;
                    options.context = options.context.with_command_version(version);
                    version_given = true;
                }
                "--dry-run" if !dry_run_given => {
                    options.context = options.context.with_dry_run(true);
                    dry_run_given = true;
                }
                "--set" => {
                    let set = args.next().ok_or(SET_WITHOUT_VALUE)?;
                    let (key, value) = set.split_once('=').ok_or(SET_WITHOUT_VALUE)?;
                    options.flags.push(Flag {
                        key: key.to_owned(),
                        value: value.to_owned(),
                    });
                }
                path if options.project && !path.starts_with("--") => options.paths.push(path),
                _ => return Err(refused),
            }
        }
        let gathered =
            !options.paths.is_empty() || options.reference.is_some() || options.run_by.is_some();
        if options.input.is_some() && gathered {
            return Err(refused);
        }
        if command == Command::ConfigShow && options.input.is_some() && !options.flags.is_empty() {
            return Err(refused);
        }
        Ok(options)
    }
}

/// Runs the command on the canonical input read from the file `path`, or from `stdin` for `-`.
fn from_input(
    at: &Call<'_>,
    path: &str,
    stdin: &mut impl Read,
    out: &mut impl Write,
) -> Result<Ran, Failure> {
    match read_input(path, stdin) {
        Ok(bytes) => at.print_run(Input::Text(&bytes), out, None),
        Err(error) => unreadable(
            at,
            &error,
            format!("cannot read the input {path}: {error}"),
            out,
        ),
    }
}

/// The bytes of the canonical input in the file `path`, or in `stdin` for `-`, read to one byte
/// beyond the bound of the core, which then refuses the input (#416).
fn read_input(path: &str, stdin: &mut impl Read) -> io::Result<Vec<u8>> {
    let limit = u64::try_from(MAX_INPUT_BYTES)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let mut bytes = Vec::new();
    if path == "-" {
        stdin.take(limit).read_to_end(&mut bytes)?;
    } else {
        // A file a person names may be a link: it is followed.
        open_regular(Path::new(path), FinalLink::Follow)?
            .take(limit)
            .read_to_end(&mut bytes)?;
    }
    Ok(bytes)
}

/// Validates the stored artifacts of the project in the current folder: those at the
/// locations of the core, or the files at `paths`, against the statuses of the git reference
/// `reference`, or of the default branch when it is `None`.
fn from_project(
    at: &Call<'_>,
    paths: &[&str],
    reference: Option<&str>,
    out: &mut impl Write,
) -> Result<Ran, Failure> {
    let (command, root) = (at.command, at.root);
    let loaded = if paths.is_empty() {
        project::discovered_input(root)
    } else {
        let named = paths.iter().map(|p| project::segments(Path::new(p)));
        match locations::given(named) {
            Ok(files) => project::project_input(root, files),
            Err((index, refused)) => {
                let path = index.and_then(|i| paths.get(i)).copied();
                return refuse(command, path, refused, out);
            }
        }
    };
    let loaded = loaded.and_then(|mut input| {
        input.base = project::base(root, reference)?;
        Ok(input)
    });
    let input = match loaded {
        Ok(input) => input,
        Err(LoadError::Refused { path, refused }) => {
            let path = path.map(|p| p.as_str().to_owned());
            return refuse(command, path.as_deref(), refused, out);
        }
        Err(LoadError::Read(error)) => {
            let message = format!("cannot read {error}");
            return unreadable(at, error.error(), message, out);
        }
        Err(LoadError::Base(error)) => {
            let message = format!("cannot read {error}");
            let kind = io::Error::from(error.kind());
            return unreadable(at, &kind, message, out);
        }
    };
    // By value: the typed input is freed before the command runs.
    let input = serde_json::to_value(input).map_err(|e| Failure::Input(e.to_string()))?;
    at.print_run(Input::Value(&input), out, None)
}

/// Prints the usage envelope of a set of paths that is `refused`, at the path `path` when one
/// is refused, with the path on standard error only (SPEC-0004 R15).
fn refuse(
    command: Command,
    path: Option<&str>,
    refused: Refused,
    out: &mut impl Write,
) -> Result<Ran, Failure> {
    let envelope = usage_error(command.id(), &refused.message());
    let line = usage_line();
    let message = match path {
        Some(path) => format!("{path}: {refused} {line}"),
        None => format!("{refused} {line}"),
    };
    print(&envelope, out, Some(message))
}

/// Prints the envelope of an input or a file that cannot be read, with `message` for a
/// person. The envelope holds no path and no message of the platform (SPEC-0004 R15).
fn unreadable(
    at: &Call<'_>,
    error: &io::Error,
    message: String,
    out: &mut impl Write,
) -> Result<Ran, Failure> {
    let reason = if error.kind() == io::ErrorKind::NotFound {
        Reason::Missing
    } else {
        Reason::State
    };
    at.print_run(Input::Unreadable(reason), out, Some(message))
}

/// Prints the envelope of a command line that is not understood, with the usage line.
fn usage(command: &str, detail: &str, out: &mut impl Write) -> Result<Ran, Failure> {
    let envelope = usage_error(command, detail);
    print(&envelope, out, Some(format!("{detail} {}", usage_line())))
}

/// Prints `envelope` and gives its exit code, with `message` for standard error.
fn print(
    envelope: &Envelope<Value>,
    out: &mut impl Write,
    message: Option<String>,
) -> Result<Ran, Failure> {
    let text = envelope_json(envelope).map_err(|e| Failure::Envelope(e.to_string()))?;
    write(out, &text)?;
    Ok(Ran {
        code: ExitCode::from(envelope.exit_code().code()),
        message,
    })
}

/// Writes `text` and a new line to `out`.
fn write(out: &mut impl Write, text: &str) -> Result<(), Failure> {
    writeln!(out, "{text}").map_err(Failure::Output)?;
    out.flush().map_err(Failure::Output)
}

#[cfg(test)]
mod tests {
    use super::{Context, Failure, PathBuf, UserPlace, World, run};
    use serde_json::Value;
    use std::io::{self, Write};
    use std::process::ExitCode;

    /// A world without configuration: no project file, no user file and no variable.
    fn empty() -> World {
        World {
            root: PathBuf::from("/nonexistent/wayloop/project"),
            user: UserPlace::At(PathBuf::from("/nonexistent/wayloop/config.toml")),
            variables: Vec::new(),
            terminal: false,
            clock: || Some(1_800_000_000),
            random: || Ok([0x5a; 16]),
        }
    }

    fn with_stdin(args: &[&str], stdin: &[u8]) -> Result<(String, ExitCode), Failure> {
        let args: Vec<String> = args.iter().map(ToString::to_string).collect();
        let mut out = Vec::new();
        let ran = run(&args, &empty(), &mut &stdin[..], &mut out)?;
        Ok((String::from_utf8(out).unwrap(), ran.code))
    }

    fn output(args: &[&str]) -> String {
        with_stdin(args, b"").unwrap().0
    }

    /// The envelope printed for `args` and the exit code.
    fn envelope(args: &[&str], stdin: &[u8]) -> (Value, ExitCode) {
        let (text, code) = with_stdin(args, stdin).unwrap();
        assert!(
            text.ends_with('\n') && text.matches('\n').count() == 1,
            "{text}"
        );
        (serde_json::from_str(&text).unwrap(), code)
    }

    /// A sink that refuses every write, like a closed pipe.
    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn version_and_steps_print_their_envelope_with_data_and_exit_with_0() {
        // SPEC-0004 R19, AC16, Q2: both are commands of the registry and print the envelope.
        let (version, code) = envelope(&["version"], b"");
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(version["command"], "version");
        assert_eq!(version["data"]["name"], "wayloop");
        assert_eq!(version["meta"]["engine_version"], wayloop_core::VERSION);
        assert!(version.get("error").is_none());
        let (steps, code) = envelope(&["steps"], b"");
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(steps["command"], "steps");
        assert_eq!(
            steps["data"]["issue_steps"],
            serde_json::json!([
                "claim",
                "reanalysis",
                "counter_review",
                "checklist",
                "build",
                "verify",
                "review",
                "pull_request",
                "merge"
            ])
        );
    }

    #[test]
    fn the_version_flag_prints_the_envelope_of_the_version_command_byte_for_byte() {
        // SPEC-0004 AC16: `wayloop --version` is an alias of `wayloop version`.
        let version = output(&["version"]);
        assert_eq!(output(&["--version"]), version);
        assert!(version.starts_with("{\"command\":\"version\""), "{version}");
    }

    #[test]
    fn version_and_steps_read_their_input_and_version_as_every_command() {
        for command in ["version", "steps"] {
            let (by_default, _) = envelope(&[command], b"");
            let (from_stdin, code) = envelope(&[command, "--input", "-"], b"{}");
            assert_eq!(code, ExitCode::SUCCESS, "{command}");
            assert_eq!(from_stdin, by_default, "{command}");
            let (refused, code) = envelope(&[command, "--input", "-"], br#"{"x": 1}"#);
            assert_eq!(code, ExitCode::from(1), "{command}");
            assert_eq!(refused["error"]["reason"], "unknown_field", "{command}");
            let (unknown, code) = envelope(&[command, "--command-version", "2"], b"");
            assert_eq!(code, ExitCode::from(1), "{command}");
            assert_eq!(unknown["error"]["reason"], "enum", "{command}");
        }
    }

    #[test]
    fn the_dry_run_flag_reaches_the_context_once() {
        // SPEC-0004 R26, R39: `--dry-run` is a generic flag; a command that changes nothing
        // runs as usual with `meta.dry_run` true. Given twice, it is a usage error.
        for args in [
            &["version", "--dry-run"][..],
            &["validate", "--dry-run", "--input", "-"],
        ] {
            let (value, code) = envelope(args, br#"{"documents": []}"#.as_slice());
            assert_eq!(code, ExitCode::SUCCESS, "{args:?}: {value}");
            assert_eq!(value["meta"]["dry_run"], true, "{args:?}");
            assert!(value.get("data").is_some(), "{args:?}");
        }
        let (value, code) = envelope(&["version"], b"");
        assert_eq!(
            (value["meta"]["dry_run"].clone(), code),
            (Value::Bool(false), ExitCode::SUCCESS)
        );
        let (value, code) = envelope(&["version", "--dry-run", "--dry-run"], b"");
        assert_eq!(code, ExitCode::from(2));
        assert_eq!(value["error"]["code"], "usage");
    }

    #[test]
    fn the_terminal_of_standard_input_is_the_person_terminal_of_the_context() {
        // SPEC-0004 R19: the command line passes `person_terminal` when its standard input is a
        // terminal, and keeps the other settings of the options; the engine decides the refusal
        // of a `person_only` command (`wayloop_core::command::checks`).
        let options = Context::default().with_dry_run(true);
        for terminal in [false, true] {
            let world = World {
                terminal,
                ..empty()
            };
            let context = world.context(options);
            assert_eq!(context.person_terminal(), terminal);
            assert!(context.dry_run());
        }
    }

    #[test]
    fn a_command_line_not_understood_prints_a_usage_envelope_and_exits_with_2() {
        for (args, command) in [
            (&[][..], ""),
            (&["nope"][..], "nope"),
            // No prefix of the words names a command: the command named is the first word.
            (&["config", "nope"][..], "config"),
            (&["version", "extra"][..], "version"),
            (&["steps", "--base", "main"][..], "steps"),
            (&["--version", "--input"][..], "version"),
            (&["validate", "--input"][..], "validate"),
            (&["validate", "--command-version"][..], "validate"),
            (&["validate", "a.yaml", "--input", "-"][..], "validate"),
            (&["validate", "/etc/a.yaml"][..], "validate"),
            (&["validate", "../a.yaml"][..], "validate"),
            (&["validate", "plan/a.txt"][..], "validate"),
            // An unknown option is refused as an option, even when it reads as a file.
            (&["validate", "--strict.yaml"][..], "validate"),
            (&["validate", "--file", "-"][..], "validate"),
            (&["validate", "--input", "-", "extra"][..], "validate"),
            (
                &["validate", "--input", "-", "--input", "-"][..],
                "validate",
            ),
            (
                &["validate", "--input", "-", "--command-version", "0"][..],
                "validate",
            ),
            (
                &["validate", "--input", "-", "--command-version", "x"][..],
                "validate",
            ),
            (
                &[
                    "validate",
                    "--command-version",
                    "1",
                    "--command-version",
                    "1",
                    "--input",
                    "-",
                ][..],
                "validate",
            ),
        ] {
            let (value, code) = envelope(args, b"{}");
            assert_eq!(code, ExitCode::from(2), "{args:?}");
            assert_eq!(value["command"], command, "{args:?}");
            assert_eq!(value["error"]["code"], "usage", "{args:?}");
            assert_eq!(value["error"]["reason"], "syntax", "{args:?}");
            assert!(value.get("data").is_none(), "{args:?}");
            assert!(
                !value.to_string().contains("/etc"),
                "no path in the envelope"
            );
        }
    }

    #[test]
    fn an_option_before_a_command_is_a_usage_error_that_says_so() {
        // Review of #54, finding 7: the command named is still the first word (plan D2), and
        // the message says what was not understood.
        let (value, code) = envelope(&["--input", "x"], b"");
        assert_eq!(code, ExitCode::from(2));
        assert_eq!(value["command"], "--input");
        assert_eq!(
            value["error"]["message"],
            "An option was given before a command."
        );
        let (value, _) = envelope(&["nope"], b"");
        assert_eq!(value["error"]["message"], "The command is not known.");
        let (value, _) = envelope(&[], b"");
        assert_eq!(value["error"]["message"], "No command was given.");
    }

    #[test]
    fn a_closed_output_is_an_environment_error_not_a_panic() {
        for args in [
            &["version"][..],
            &["validate", "--input", "-"][..],
            &["nope"][..],
        ] {
            let args: Vec<String> = args.iter().map(ToString::to_string).collect();
            let failure = run(&args, &empty(), &mut &b"{}"[..], &mut Closed).unwrap_err();
            assert!(matches!(failure, Failure::Output(_)));
            assert_eq!(failure.exit_code(), ExitCode::from(3));
        }
    }

    #[test]
    fn validate_prints_the_envelope_and_exits_with_its_code() {
        let (value, code) = envelope(&["validate", "--input", "-"], br#"{"documents": []}"#);
        assert_eq!(value["data"]["documents"], serde_json::json!([]));
        assert_eq!(code, ExitCode::from(0));
        let (value, code) = envelope(&["validate", "--input", "-"], b"{");
        assert_eq!(value["error"]["reason"], "syntax");
        assert_eq!(code, ExitCode::from(1));
        let (value, code) = envelope(
            &["validate", "--command-version", "2", "--input", "-"],
            br#"{"documents": []}"#,
        );
        assert_eq!(value["error"]["code"], "command_input");
        assert_eq!(value["error"]["expected"], serde_json::json!([1]));
        assert_eq!(code, ExitCode::from(1));
    }

    #[test]
    fn an_input_file_that_cannot_be_read_prints_an_envelope_and_exits_with_3() {
        let path = "/nonexistent/wayloop/input.json";
        let (value, code) = envelope(&["validate", "--input", path], b"");
        assert_eq!(code, ExitCode::from(3));
        assert_eq!(value["error"]["code"], "input_unreadable");
        assert_eq!(value["error"]["reason"], "missing");
        assert!(!value.to_string().contains(path), "no path in the envelope");
        // A folder exists but cannot be read as a file.
        let (value, code) = envelope(&["validate", "--input", "/"], b"");
        assert_eq!(code, ExitCode::from(3));
        assert_eq!(value["error"]["reason"], "state");
    }

    #[test]
    fn an_input_beyond_its_bound_is_read_only_up_to_the_bound_and_refused() {
        // #416: standard input is read through `take`, one byte beyond the bound of the core,
        // which refuses it with `length` at the root.
        use wayloop_core::command::bounds::MAX_INPUT_BYTES;
        let mut stdin = vec![b' '; MAX_INPUT_BYTES + 4096];
        stdin[0] = b'{';
        let mut source = &stdin[..];
        let args = vec!["validate".to_owned(), "--input".to_owned(), "-".to_owned()];
        let mut out = Vec::new();
        let ran = run(&args, &empty(), &mut source, &mut out).unwrap();
        assert_eq!(ran.code, ExitCode::from(1));
        // What was not read is left in the source.
        assert_eq!(source.len(), 4095);
        let value: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(value["error"]["code"], "command_input");
        assert_eq!(value["error"]["reason"], "length");
    }

    #[cfg(unix)]
    #[test]
    fn an_input_that_is_not_a_regular_file_is_not_read() {
        // #416: a device or a pipe could block or never end; it is opened without blocking and
        // refused before any byte is read.
        let (value, code) = envelope(&["validate", "--input", "/dev/null"], b"");
        assert_eq!(code, ExitCode::from(3));
        assert_eq!(value["error"]["code"], "input_unreadable");
        assert_eq!(value["error"]["reason"], "state");
    }

    #[test]
    fn control_characters_are_escaped_for_standard_error() {
        assert_eq!(
            super::printable("plan/\u{1b}[2Jx\n.yaml: é"),
            "plan/\\u{1b}[2Jx\\n.yaml: é"
        );
    }

    #[test]
    fn invisible_format_characters_are_escaped_for_standard_error() {
        for (c, written) in [
            ('\u{200b}', "\\u{200b}"),
            ('\u{200f}', "\\u{200f}"),
            ('\u{202a}', "\\u{202a}"),
            ('\u{202e}', "\\u{202e}"),
            ('\u{2066}', "\\u{2066}"),
            ('\u{2069}', "\\u{2069}"),
        ] {
            assert_eq!(super::printable(&format!("a{c}b")), format!("a{written}b"));
        }
        // The other characters ignorable by default are escaped too, from the one list of the
        // core (#416).
        for (c, written) in [
            ('\u{ad}', "\\u{ad}"),
            ('\u{2065}', "\\u{2065}"),
            ('\u{feff}', "\\u{feff}"),
        ] {
            assert_eq!(super::printable(&format!("a{c}b")), format!("a{written}b"));
        }
        // Their neighbours are shown as they are.
        for c in [
            '\u{200a}', '\u{2010}', '\u{2029}', '\u{202f}', '\u{2070}', '\u{fe10}',
        ] {
            let text = format!("a{c}b");
            assert_eq!(super::printable(&text), text, "{c:?}");
        }
    }

    #[test]
    fn a_failure_to_write_the_envelope_is_an_internal_error() {
        for failure in [
            Failure::Envelope(String::new()),
            Failure::Input(String::new()),
        ] {
            assert_eq!(failure.exit_code(), ExitCode::from(5));
        }
    }
}
