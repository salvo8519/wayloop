//! Contract cases of every command version of the registry (`tests/contract/<command>/v<N>/`,
//! SPEC-0001 plan D6, SPEC-0004 plan D9; format in `tests/contract/README.md`).
//!
//! The runner reads the cases of every version of every command of the registry,
//! `wayloop_schemas::contract::COMMANDS`, and fails on a folder of `tests/contract/` that names
//! no command or no version of it (SPEC-0004 R19, R37). Each case is sent to the entry point of
//! the core, with the context it names and the layers of the configuration of its member
//! `config`, and to the built binary, run in an empty working folder with an empty home folder
//! and no `WAYLOOP_` variable, so that it reads no configuration; a case with `config` goes to
//! the entry point only, since the binary reads its layers from its files and its environment,
//! and so does a case with `context.read_only` or `context.person_terminal`, which the command
//! line has no flag for. The test checks the expectation of the case on the envelope of the
//! entry point; checks that envelope against the
//! open output snapshot of its command version, and, for the current version, against the
//! schema of the same type generated for the input direction, where every object is closed, so
//! that the engine writes no member its contract does not describe; reads each envelope back
//! into its type and each accepted input into the input type of the command (ADR 0030 G1);
//! recomputes `meta.input_hash` with its own canonical JSON and the `sha2` crate, independently
//! of the core; and checks that the binary prints the same envelope byte for byte and exits
//! with its code (SPEC-0004 R14, R16, AC10).
// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the runner reads the case files and runs the built binary: a test of an adapter"
)]

use core::fmt::Write as _;
use core::num::NonZeroU32;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use wayloop_core::config::Layers;
use wayloop_core::schema::Schema;
use wayloop_core::{
    CURRENT_COMMAND_VERSION, Code, Command, Context, Envelope, Input, envelope_json, run,
};
use wayloop_schemas::contract::{
    ContractFile, Direction, EXAMPLE_CASES, Part, VALIDATE, case_path,
};

/// One contract case: the command and the version of its folder, its name and its document.
struct Case {
    command: Command,
    version: NonZeroU32,
    name: String,
    document: Value,
}

impl Case {
    /// The case named for a message: `<command>/v<N>/<name>`.
    fn label(&self) -> String {
        format!("{}/v{}/{}", self.command, self.version, self.name)
    }

    /// Whether the case is of the current version of its command, whose types exist.
    fn current(&self) -> bool {
        self.version == self.command.version()
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The file of `part` of the current version of `command` in the registry.
fn file(command: Command, part: Part) -> &'static ContractFile {
    command
        .contract()
        .files
        .iter()
        .find(|f| f.part == part)
        .unwrap_or_else(|| panic!("{command}: no file {part}"))
}

/// The text of the output snapshot of `command` at `version`.
fn output_snapshot(command: Command, version: NonZeroU32) -> &'static str {
    command
        .contract()
        .embedded(Part::Output, version)
        .unwrap_or_else(|| panic!("{command} v{version}: the output snapshot is not embedded"))
        .text
}

/// The entries of `dir` in the byte order of their names, each with its name.
fn entries(dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let read = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut found = Vec::new();
    for entry in read {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("{}: a name that is not UTF-8", path.display()))?
            .to_owned();
        found.push((name, path));
    }
    found.sort();
    Ok(found)
}

/// The version a folder `v<N>` names, from 1 and without a leading zero.
fn folder_version(name: &str) -> Option<NonZeroU32> {
    let digits = name.strip_prefix('v')?;
    if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    NonZeroU32::new(digits.parse().ok()?)
}

/// Every case under `dir`, a folder laid out as `tests/contract/`: `<command>/v<N>/<case>.json`
/// for every version of every command of the registry, in the order of the registry, then of
/// the versions and of the names of the cases. A folder that names no command of the registry,
/// or no version of its command, a version without its cases `minimal` and `maximal`, and a
/// command version of the registry without a folder are refused, each named. Files beside the
/// folders of the commands, such as the README, are not cases.
fn discover(dir: &Path) -> Result<Vec<Case>, String> {
    let mut found = Vec::new();
    for (name, path) in entries(dir)? {
        if !path.is_dir() {
            continue;
        }
        let command = Command::from_id(&name)
            .ok_or_else(|| format!("tests/contract/{name}: names no command of the registry"))?;
        for (folder, path) in entries(&path)? {
            let version = folder_version(&folder)
                .filter(|v| command.runs(*v))
                .ok_or_else(|| {
                    format!("tests/contract/{name}/{folder}: names no version of {command}")
                })?;
            for (file, path) in entries(&path)? {
                let Some(stem) = file.strip_suffix(".json") else {
                    return Err(format!("tests/contract/{name}/{folder}/{file}: not a case"));
                };
                let text = std::fs::read_to_string(&path).map_err(|e| format!("{file}: {e}"))?;
                let case = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
                found.push(Case {
                    command,
                    version,
                    name: stem.to_owned(),
                    document: case,
                });
            }
        }
    }
    for command in Command::ALL {
        for version in command.entry().versions() {
            for example in EXAMPLE_CASES {
                let given = found
                    .iter()
                    .any(|c| c.command == command && c.version == version && c.name == example);
                if !given {
                    return Err(format!(
                        "tests/contract/{command}/v{version}: the case {example}.json is missing"
                    ));
                }
            }
        }
    }
    found.sort_by(|a, b| (a.command, a.version, &a.name).cmp(&(b.command, b.version, &b.name)));
    Ok(found)
}

/// Every case of the repository.
fn cases() -> Vec<Case> {
    discover(&root().join("tests/contract")).unwrap_or_else(|e| panic!("{e}"))
}

/// The cases of the current version of `command`, by name.
fn cases_of(command: Command) -> std::collections::BTreeMap<String, Value> {
    cases()
        .into_iter()
        .filter(|c| c.command == command && c.current())
        .map(|c| (c.name, c.document))
        .collect()
}

/// The bytes the case sends: its text, or its input written as JSON.
fn bytes(case: &Value) -> Vec<u8> {
    match (case.get("input"), case.get("input_text")) {
        (Some(input), None) => serde_json::to_vec(input).unwrap(),
        (None, Some(Value::String(text))) => text.clone().into_bytes(),
        _ => panic!("a case has exactly one of input and input_text"),
    }
}

/// The members of `context` a case may give (SPEC-0004, section Contract runner): those of
/// the context of the entry point that exist today; `output_budget` comes with T7.
const CONTEXT_MEMBERS: [&str; 4] = ["command_version", "dry_run", "read_only", "person_terminal"];

/// The members of `context` the command line has no flag for: read-only mode comes from
/// `channel.read_only` of its configuration, and `person_terminal` from its standard input
/// (SPEC-0004 R19, R25, R39).
const CONTEXT_WITHOUT_FLAG: [&str; 2] = ["read_only", "person_terminal"];

/// The requested version of the command, from the member `context` of the case; none when
/// absent. A value that is not an integer from 1 fails the case, never runs as if absent.
fn version(case: &Value) -> Option<NonZeroU32> {
    let given = case.get("context")?.get("command_version")?;
    let version = given
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .and_then(NonZeroU32::new);
    assert!(
        version.is_some(),
        "context.command_version is not an integer from 1: {given}"
    );
    version
}

/// The boolean `member` of the context of the case; none when absent. A value that is not a
/// boolean fails the case, never runs as if absent.
fn flag(case: &Value, member: &str) -> Option<bool> {
    let given = case.get("context")?.get(member)?;
    let value = given.as_bool();
    assert!(
        value.is_some(),
        "context.{member} is not a boolean: {given}"
    );
    value
}

/// The context of the entry point for the case, from its member `context`.
fn context(case: &Value) -> Context {
    let mut context = Context::default();
    if let Some(version) = version(case) {
        context = context.with_command_version(version);
    }
    if let Some(read_only) = flag(case, "read_only") {
        context = context.with_read_only(read_only);
    }
    context
        .with_dry_run(flag(case, "dry_run").unwrap_or(false))
        .with_person_terminal(flag(case, "person_terminal").unwrap_or(false))
}

/// The arguments of the binary for the case, after `<command> --input <path>`.
fn context_args(case: &Value) -> Vec<String> {
    let mut args = version(case).map_or_else(Vec::new, |v| {
        vec!["--command-version".to_owned(), v.to_string()]
    });
    if flag(case, "dry_run") == Some(true) {
        args.push("--dry-run".to_owned());
    }
    args
}

/// Whether the case runs on the built binary too: not when it gives `config`, whose layers the
/// binary reads from its files and its environment, nor a member of `context` that has no flag,
/// nor when its command is `person_only`, whose binary cases need a terminal (SPEC-0004 plan,
/// D9; the pseudo-terminal comes with the runner crate, T10).
fn runs_on_the_binary(case: &Case) -> bool {
    let without_flag = case.document.get("context").is_some_and(|context| {
        CONTEXT_WITHOUT_FLAG
            .iter()
            .any(|member| context.get(member).is_some())
    });
    case.document.get("config").is_none() && !without_flag && !case.command.entry().person_only
}

/// The layers of the configuration of the case, from its member `config`; none without it.
fn layers(case: &Value) -> Layers {
    case.get("config").map_or_else(Layers::default, |config| {
        serde_json::from_value(config.clone()).unwrap()
    })
}

/// The envelope of the entry point for the case.
fn envelope(case: &Case) -> Envelope<Value> {
    let context = context(&case.document);
    let layers = layers(&case.document);
    let text = bytes(&case.document);
    let from_bytes = run(case.command, Input::Text(&text), &context, &layers);
    if let Some(input) = case.document.get("input") {
        let from_value = run(case.command, Input::Value(input), &context, &layers);
        assert_eq!(from_value, from_bytes, "the value and its text disagree");
    }
    from_bytes
}

/// The envelope of the entry point for the case, as written.
fn written(case: &Case) -> Value {
    serde_json::from_str(&envelope_json(&envelope(case)).unwrap()).unwrap()
}

fn check_expectation(name: &str, case: &Value, envelope: &Envelope<Value>) {
    let expect = &case["expect"];
    let written: Value = serde_json::from_str(&envelope_json(envelope).unwrap()).unwrap();
    assert_eq!(
        Value::from(envelope.exit_code().code()),
        expect["exit_code"],
        "{name}: exit code of {written}"
    );
    for (pointer, value) in expect["values"].as_object().unwrap() {
        assert_eq!(
            written.pointer(pointer),
            Some(value),
            "{name}: {pointer} of {written}"
        );
    }
    for pointer in expect["absent"].as_array().unwrap() {
        let pointer = pointer.as_str().unwrap();
        assert_eq!(
            written.pointer(pointer),
            None,
            "{name}: {pointer} of {written}"
        );
    }
    for (pointer, length) in expect["lengths"].as_object().unwrap() {
        let found = written
            .pointer(pointer)
            .and_then(Value::as_array)
            .map(Vec::len);
        assert_eq!(
            found.map(Value::from).as_ref(),
            Some(length),
            "{name}: {pointer} of {written}"
        );
    }
}

/// A new empty folder of this process named `name`, for the working folder or the home folder of
/// the binary: numbered, since the tests run the binary in parallel.
fn empty_folder(name: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let process = std::process::id();
    let dir = std::env::temp_dir().join(format!("wayloop-contract-{process}-{number}-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs the binary with `args`, `stdin` on its standard input, in an empty working folder, with
/// an empty home folder and no other variable than the search path, so that it reads no
/// configuration (SPEC-0004 plan, D9); gives its standard output and exit code.
fn binary(args: &[&str], stdin: &[u8]) -> (String, i32) {
    let mut process = Process::new(env!("CARGO_BIN_EXE_wayloop"));
    process.env_clear();
    if let Some(path) = std::env::var_os("PATH") {
        process.env("PATH", path);
    }
    let (cwd, home) = (empty_folder("cwd"), empty_folder("home"));
    let mut child = process
        .current_dir(&cwd)
        .env("HOME", &home)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    let output = child.wait_with_output().unwrap();
    for folder in [cwd, home] {
        std::fs::remove_dir_all(folder).unwrap();
    }
    (
        String::from_utf8(output.stdout).unwrap(),
        output.status.code().unwrap(),
    )
}

#[test]
fn every_case_meets_its_expectation_on_the_entry_point() {
    for case in cases() {
        check_expectation(&case.label(), &case.document, &envelope(&case));
    }
}

#[test]
fn every_envelope_has_the_members_of_adr_0009_c1() {
    // AC38 (R1, R3): `command`, exactly one of `data` and `error`, `diagnostics` with its three
    // lists and `meta` with its members, every default listed with its pointer, value and
    // reason; `meta.revision` only for a command that reads the ledger (R12), so for none of the
    // commands that exist.
    let meta_members = [
        "engine_version",
        "envelope_version",
        "command_version",
        "input_hash",
        "dry_run",
        "defaults_applied",
    ];
    for case in cases() {
        let name = case.label();
        let written = written(&case);
        assert_eq!(written["command"], case.command.id(), "{name}");
        let given = ["data", "error"].map(|m| written.get(m).is_some());
        assert_eq!(given.iter().filter(|g| **g).count(), 1, "{name}: {written}");
        for list in ["warnings", "not_done", "checks"] {
            assert!(written["diagnostics"][list].is_array(), "{name}: {list}");
        }
        let meta = written["meta"].as_object().unwrap();
        for member in meta_members {
            assert!(meta.contains_key(member), "{name}: meta.{member}");
        }
        assert_eq!(
            meta.contains_key("revision"),
            case.command.entry().reads_ledger,
            "{name}: meta.revision"
        );
        assert_eq!(
            meta["dry_run"],
            flag(&case.document, "dry_run").unwrap_or(false),
            "{name}"
        );
        for default in meta["defaults_applied"].as_array().unwrap() {
            for member in ["pointer", "value", "reason"] {
                assert!(default.get(member).is_some(), "{name}: {default}");
            }
        }
        // The default of the version is listed exactly when the context requests none.
        let version_default = meta["defaults_applied"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["reason"] == CURRENT_COMMAND_VERSION.id());
        assert_eq!(version_default, version(&case.document).is_none(), "{name}");
    }
}

/// The open output snapshot of `command` at `version`.
fn open_schema(command: Command, version: NonZeroU32) -> Schema {
    let open: Value = serde_json::from_str(output_snapshot(command, version)).unwrap();
    Schema::load(&open).unwrap()
}

/// The strict schema of the output of the current version of `command`: its type generated for
/// the input direction, every object closed. A test, not a contract, and not written to a
/// file: it comes from the one type.
fn strict_schema(command: Command) -> Schema {
    let strict = (file(command, Part::Output).registered.schema)(Direction::Input).unwrap();
    Schema::load(&strict).unwrap()
}

#[test]
fn every_envelope_conforms_to_the_output_snapshot_and_its_closed_form() {
    for case in cases() {
        let written = written(&case);
        let name = case.label();
        let open = open_schema(case.command, case.version);
        assert_eq!(
            open.validate(&written, Code::new("output")).kept(),
            [],
            "{name}: {written}"
        );
        // Earlier versions keep their snapshot only, not their types (ADR 0030 G5).
        if case.current() {
            let strict = strict_schema(case.command);
            assert_eq!(
                strict.validate(&written, Code::new("strict")).kept(),
                [],
                "{name}: {written}"
            );
        }
        assert!(!output_snapshot(case.command, case.version).contains("additionalProperties"));
    }
}

#[test]
fn every_envelope_and_every_accepted_input_read_into_their_types() {
    // ADR 0030 G1, both ways: what the engine writes reads back into its type unchanged, and
    // an input that passed the schema and the rules of the input reads into the input type of
    // its command, without its members set to null, which are not given (SPEC-0001 R1).
    for case in cases().into_iter().filter(Case::current) {
        let written = written(&case);
        let name = case.label();
        let output = file(case.command, Part::Output).registered.reread;
        assert_eq!(output(&written).unwrap(), written, "{name}");
        let refused_input = written["error"]["code"] == "command_input";
        if let (Some(input), false) = (case.document.get("input"), refused_input) {
            let mut given = String::new();
            canonical(input, &mut given);
            let given: Value = serde_json::from_str(&given).unwrap();
            let read = (file(case.command, Part::Schema).registered.reread)(&given)
                .unwrap_or_else(|e| panic!("{name}: the input does not read: {e}"));
            assert!(read.is_object(), "{name}");
        }
    }
}

/// The canonical JSON of RFC 8785 for the values of the cases, written apart from the core, a
/// deliberate independent oracle of its input hash (SPEC-0004 R11), which
/// `the_input_hash_of_every_case_agrees_with_an_independent_computation` keeps equal to the core:
/// members without null, keys sorted by UTF-16 code units, integers only (a case with another
/// number fails here), strings escaped by `serde_json`, which escapes them as `JSON.stringify`
/// does.
fn canonical(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            let text = n
                .as_i64()
                .map(|i| i.to_string())
                .or_else(|| n.as_u64().map(|u| u.to_string()))
                .expect("integers only");
            out.push_str(&text);
        }
        Value::String(text) => out.push_str(&serde_json::to_string(text).unwrap()),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical(item, out);
            }
            out.push(']');
        }
        Value::Object(members) => {
            let mut members: Vec<(&String, &Value)> =
                members.iter().filter(|(_, v)| !v.is_null()).collect();
            members.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
            out.push('{');
            for (i, (key, member)) in members.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical(&Value::String(key.clone()), out);
                out.push(':');
                canonical(member, out);
            }
            out.push('}');
        }
    }
}

/// The input hash of every case, computed apart from the core (SPEC-0004 R11): the SHA-256 of
/// the canonical JSON of `input`, or of the bytes of `input_text`, which the cases use only for
/// text the engine refuses to read as JSON (not JSON, a repeated key, a number beyond a double).
#[test]
fn the_input_hash_of_every_case_agrees_with_an_independent_computation() {
    use sha2::{Digest, Sha256};
    let (mut json, mut text) = (0, 0);
    for case in cases() {
        let name = case.label();
        let hashed = if refused_configuration(&case) || refused_for_the_channel(&case) {
            // No input was read (SPEC-0004 R36, R40 classes 2 to 4): the hash of no bytes.
            String::new()
        } else if let Some(input) = case.document.get("input") {
            let mut written = String::new();
            canonical(&hashed_input(case.command, input), &mut written);
            json += 1;
            written
        } else {
            text += 1;
            case.document["input_text"].as_str().unwrap().to_owned()
        };
        let digest = Sha256::digest(hashed.as_bytes());
        let hex = digest.iter().fold(String::new(), |mut hex, byte| {
            write!(hex, "{byte:02x}").unwrap();
            hex
        });
        assert_eq!(envelope(&case).meta().input_hash().as_str(), hex, "{name}");
        assert_eq!(
            case.document["expect"]["values"]["/meta/input_hash"], hex,
            "{name}"
        );
    }
    assert!(json > 0 && text > 0);
    // Members set to null are not given: the two cases differ only by nulls.
    let all = cases_of(Command::Validate);
    assert_eq!(
        all["null-is-absent"]["expect"]["values"]["/meta/input_hash"],
        all["brief-valid"]["expect"]["values"]["/meta/input_hash"]
    );
    // SPEC-0004 AC43: two inputs of `config show` that differ only in the value of a variable
    // have one hash.
    let config = cases_of(Command::ConfigShow);
    let hash = |name: &str| config[name]["expect"]["values"]["/meta/input_hash"].clone();
    assert_eq!(
        hash("environment-attempts-4"),
        hash("environment-attempts-7")
    );
    assert_ne!(hash("environment-attempts-4"), hash("minimal"));
    // Review of #56, S9: the cases differ only in the name of the variable, which is hashed.
    let names = |name: &str| -> Vec<String> {
        config[name]["input"]["environment"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    };
    let values = |name: &str| {
        config[name]["input"]["environment"]
            .as_object()
            .unwrap()
            .values()
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_ne!(
        names("environment-attempts-4"),
        names("environment-other-variable")
    );
    assert_eq!(
        values("environment-attempts-4"),
        values("environment-other-variable")
    );
    assert_ne!(
        hash("environment-attempts-4"),
        hash("environment-other-variable")
    );
}

/// Whether the case expects its command refused for the layers of its member `config` (R36,
/// R40 class 2): its first error points into the layers, which a command other than `config
/// show` reads before its input, so no input was read, and has a code of the checks of the
/// layers. A guard of the command that refuses a value of the configuration after the input
/// was read, such as a list of the project policy of `validate` (class 10), points into the
/// layers too, with a code of its own (#540, decided by the maintainer on 2026-12-28).
fn refused_configuration(case: &Case) -> bool {
    let values = &case.document["expect"]["values"];
    let pointer = values["/error/pointer"].as_str();
    let layered = [
        wayloop_core::config::CONFIG_SCHEMA,
        wayloop_core::config::CONFIG_NOT_PERSONAL,
        wayloop_core::INPUT_UNREADABLE,
        wayloop_core::COMMAND_INPUT,
    ];
    let code = values["/error/code"].as_str();
    case.document.get("config").is_some()
        && layered.iter().any(|c| code == Some(c.to_string().as_str()))
        && pointer.is_some_and(|p| {
            ["/project", "/user", "/environment", "/flags"]
                .iter()
                .any(|layer| p == *layer || p.starts_with(&format!("{layer}/")))
        })
}

/// Whether the case expects its command refused for its channel (R40 classes 3 and 4): a
/// `person_only` command through a channel that is not a person's, or a command that changes
/// something in read-only mode, both before the input is read (#5).
fn refused_for_the_channel(case: &Case) -> bool {
    let code = case.document["expect"]["values"]["/error/code"].as_str();
    [wayloop_core::PERSON_ONLY, wayloop_core::READ_ONLY]
        .iter()
        .any(|c| code == Some(c.to_string().as_str()))
}

/// The input whose canonical JSON a case of `command` hashes: the input itself, except for
/// `config show`, whose hash leaves out the value of every variable of `environment`, each
/// replaced by the empty string (SPEC-0004 R41), written apart from the core as the oracle.
fn hashed_input(command: Command, input: &Value) -> Value {
    let mut hashed = input.clone();
    if command != Command::ConfigShow {
        return hashed;
    }
    if let Some(Value::Object(variables)) = hashed.get_mut("environment") {
        variables
            .values_mut()
            .for_each(|v| *v = Value::String(String::new()));
    }
    hashed
}

#[test]
fn the_binary_prints_the_envelope_of_the_entry_point_byte_for_byte() {
    let dir = std::env::temp_dir().join(format!("wayloop-contract-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A case with `config` gives the entry point layers the binary reads from its files and its
    // environment, which the runner leaves empty, and a member of `context` without a flag has
    // no form on the command line: such cases run on the entry point only.
    for case in cases().into_iter().filter(runs_on_the_binary) {
        let name = case.label();
        let expected = envelope(&case);
        let text = format!("{}\n", envelope_json(&expected).unwrap());
        let code = i32::from(expected.exit_code().code());
        let file = dir.join(format!("{}.json", name.replace('/', "-")));
        std::fs::write(&file, bytes(&case.document)).unwrap();
        let extra = context_args(&case.document);
        // The words of the command: its identifier split at underscores (SPEC-0004 plan D2).
        let words: Vec<&str> = case.command.entry().words().collect();
        let mut args = words.clone();
        args.extend(["--input", file.to_str().unwrap()]);
        args.extend(extra.iter().map(String::as_str));
        let (stdout, exit) = binary(&args, b"");
        assert_eq!((stdout.as_str(), exit), (text.as_str(), code), "{name}");
        let mut args = words;
        args.extend(["--input", "-"]);
        args.extend(extra.iter().map(String::as_str));
        let (stdout, exit) = binary(&args, &bytes(&case.document));
        assert_eq!(
            (stdout.as_str(), exit),
            (text.as_str(), code),
            "{name} on standard input"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The member of a case that declares that its layers give the envelope of no layers: a
/// boolean that is only `true`, and only beside `config` (review of #551, S2).
const SAME_AS_WITHOUT_CONFIG: &str = "same_as_without_config";

/// Whether the case declares that its layers give the envelope of no layers. A member that is
/// not `true`, or that is given without `config`, fails the case, never runs as if absent.
fn same_as_without_config(case: &Value) -> bool {
    let Some(given) = case.get(SAME_AS_WITHOUT_CONFIG) else {
        return false;
    };
    assert_eq!(given, &Value::Bool(true), "{SAME_AS_WITHOUT_CONFIG}");
    assert!(
        case.get("config").is_some(),
        "{SAME_AS_WITHOUT_CONFIG} without config"
    );
    true
}

#[test]
fn a_case_with_config_runs_on_the_entry_point_only() {
    // SPEC-0004 plan D9, T3: the layers of `config` reach the entry point. The envelope of the
    // case is compared, on the entry point, with the envelope of the same case under no layers:
    // they differ, unless the case declares `same_as_without_config`, whose layers give what no
    // layers give, such as a section `policy` without keys; then they are equal (review of
    // #551, S2).
    let with_config: Vec<Case> = cases()
        .into_iter()
        .filter(|c| c.document.get("config").is_some())
        .collect();
    assert_ne!(with_config.len(), 0);
    let mut same = 0;
    for case in with_config {
        let name = case.label();
        let text = bytes(&case.document);
        let context = context(&case.document);
        let without = run(
            case.command,
            Input::Text(&text),
            &context,
            &Layers::default(),
        );
        if same_as_without_config(&case.document) {
            same += 1;
            assert_eq!(
                envelope(&case),
                without,
                "{name}: the layers of the case change the envelope"
            );
        } else {
            assert_ne!(
                envelope(&case),
                without,
                "{name}: the layers of the case change nothing"
            );
        }
    }
    assert_ne!(same, 0, "no case declares {SAME_AS_WITHOUT_CONFIG}");
}

#[test]
fn usage_and_unreadable_input_print_an_envelope_with_exit_codes_2_and_3() {
    // M7: the binary always prints an envelope; the message for a person is on stderr.
    let open = open_schema(Command::Validate, VALIDATE.version);
    let strict = strict_schema(Command::Validate);
    for (args, code, error) in [
        (&["validate", "--input"][..], 2, "usage"),
        (&["validate", "/nonexistent/wayloop.yaml"][..], 2, "usage"),
        (
            &["validate", "--input", "-", "--command-version", "0"][..],
            2,
            "usage",
        ),
        (
            &["validate", "--input", "/nonexistent/wayloop.json"][..],
            3,
            "input_unreadable",
        ),
        (&["nope"][..], 2, "usage"),
        (&["config", "nope"][..], 2, "usage"),
    ] {
        let (stdout, exit) = binary(args, b"");
        assert_eq!(exit, code, "{args:?}");
        let written: Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(written["error"]["code"], error, "{args:?}");
        assert!(written.get("data").is_none());
        assert_eq!(
            open.validate(&written, Code::new("output")).kept(),
            [],
            "{args:?}"
        );
        if args[0] == "validate" {
            assert_eq!(
                strict.validate(&written, Code::new("strict")).kept(),
                [],
                "{args:?}"
            );
        }
    }
}

#[test]
fn a_member_of_the_context_of_another_type_fails_the_case() {
    // Review of #55: a malformed member never runs as if it were absent.
    for context in [
        serde_json::json!({"read_only": "yes"}),
        serde_json::json!({"dry_run": 1}),
        serde_json::json!({"person_terminal": null}),
        serde_json::json!({"command_version": 0}),
        serde_json::json!({"command_version": "1"}),
        serde_json::json!({"command_version": 4_294_967_296_u64}),
    ] {
        let case = serde_json::json!({"context": context});
        let read = std::panic::catch_unwind(|| {
            version(&case);
            for member in ["dry_run", "read_only", "person_terminal"] {
                flag(&case, member);
            }
        });
        assert!(read.is_err(), "{context}");
    }
    let given = serde_json::json!({"context": {"command_version": 2, "read_only": false}});
    assert_eq!(version(&given), NonZeroU32::new(2));
    assert_eq!(flag(&given, "read_only"), Some(false));
    assert_eq!(flag(&given, "dry_run"), None);
}

#[test]
fn a_case_names_what_it_covers_and_nothing_else() {
    let allowed = [
        "description",
        "covers",
        "context",
        "config",
        SAME_AS_WITHOUT_CONFIG,
        "input",
        "input_text",
        "expect",
    ];
    let expect = ["exit_code", "values", "absent", "lengths"];
    for found in cases() {
        let (name, case) = (found.label(), &found.document);
        let keys: Vec<&String> = case.as_object().unwrap().keys().collect();
        assert!(keys.iter().all(|k| allowed.contains(&k.as_str())), "{name}");
        if let Some(context) = case.get("context") {
            let members = context.as_object().unwrap();
            assert!(
                members
                    .keys()
                    .all(|k| CONTEXT_MEMBERS.contains(&k.as_str())),
                "{name}: context"
            );
            // Each member has its type: reading it fails the case otherwise.
            version(case);
            for member in ["dry_run", "read_only", "person_terminal"] {
                flag(case, member);
            }
        }
        // The member has its type and its place: reading it fails the case otherwise.
        same_as_without_config(case);
        assert!(case["description"].is_string(), "{name}");
        assert_ne!(
            case["covers"].as_array().unwrap().len(),
            0,
            "{name}: covers"
        );
        let given: Vec<&String> = case["expect"].as_object().unwrap().keys().collect();
        assert_eq!(given.len(), expect.len(), "{name}");
        assert!(given.iter().all(|k| expect.contains(&k.as_str())), "{name}");
    }
}

/// The members `schema` declares, sorted; none when it declares no `properties`.
fn declared(schema: &Value) -> Vec<String> {
    let mut keys: Vec<String> = schema
        .get("properties")
        .and_then(Value::as_object)
        .map(|p| p.keys().cloned().collect())
        .unwrap_or_default();
    keys.sort();
    keys
}

/// The input schema of `command` at `version`.
fn input_schema(command: Command, version: NonZeroU32) -> Value {
    let embedded = command.contract().embedded(Part::Schema, version).unwrap();
    serde_json::from_str(embedded.text).unwrap()
}

#[test]
fn the_maximal_case_gives_every_member_of_the_input() {
    // Review of #320: a new member of the input must reach the maximal case of its command
    // version, as its description says, or this test names it.
    for case in cases().into_iter().filter(|c| c.name == "maximal") {
        let schema = input_schema(case.command, case.version);
        let input = case.document["input"].as_object().unwrap();
        let mut given: Vec<String> = input.keys().cloned().collect();
        given.sort();
        assert_eq!(given, declared(&schema), "{}", case.label());
    }
    let schema = input_schema(Command::Validate, VALIDATE.version);
    let input = &cases_of(Command::Validate)["maximal"]["input"];
    let mut members: Vec<String> = input["documents"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|entry| entry.as_object().unwrap().keys().cloned())
        .collect();
    members.sort();
    members.dedup();
    let entry = declared(&schema["$defs"]["DocumentEntry"]);
    let not_in_case: Vec<&String> = entry.iter().filter(|m| !members.contains(m)).collect();
    // `text` and `error` belong to other formats, `input_kind` to inputs, not to artifacts.
    assert_eq!(not_in_case, ["error", "input_kind", "text"]);
}

#[test]
fn no_case_asserts_what_changes_as_the_engine_grows() {
    // tests/contract/README.md, Format: a case does not assert the version of the engine, the
    // wording of a message, or the lists of checks run and not run. Two cases did (#307,
    // #320), and the next artifact type broke one of them; this test keeps the rule.
    let forbidden = |pointer: &str| {
        pointer == "/meta/engine_version"
            || pointer.ends_with("/message")
            || pointer.starts_with("/diagnostics/checks")
            || pointer.starts_with("/diagnostics/not_done")
    };
    for case in cases() {
        let name = case.label();
        let expect = &case.document["expect"];
        let mut pointers: Vec<&str> = Vec::new();
        for list in ["values", "lengths"] {
            if let Some(map) = expect[list].as_object() {
                pointers.extend(map.keys().map(String::as_str));
            }
        }
        if let Some(absent) = expect["absent"].as_array() {
            pointers.extend(absent.iter().filter_map(Value::as_str));
        }
        let found: Vec<&str> = pointers.into_iter().filter(|p| forbidden(p)).collect();
        assert_eq!(found, Vec::<&str>::new(), "{name}");
    }
}

#[test]
fn the_message_of_an_unreadable_roadmap_file_reaches_its_warning() {
    // SPEC-0001 R28: the warning carries what the parser or the platform reported. A case
    // does not assert the wording of a message, so the carriage is checked here, on every
    // case that gives a message no longer than the bound of a quote.
    let mut seen = 0;
    for case in cases() {
        let name = case.label();
        let Some(said) = case.document["input"]["roadmap_unreadable"]["message"].as_str() else {
            continue;
        };
        let written = written(&case);
        let warnings = written["diagnostics"]["warnings"].as_array().unwrap();
        let carried = warnings.iter().any(|w| {
            w["code"] == "roadmap_unreadable"
                && w["message"].as_str().is_some_and(|m| m.contains(said))
        });
        assert!(carried, "{name}: {written}");
        seen += 1;
    }
    assert_ne!(seen, 0);
}

/// A folder laid out as `tests/contract/`, named by `tag`, with the cases `minimal` and
/// `maximal` of every command version of the registry, and the folders `extra` (a path under
/// it) besides.
fn layout(tag: &str, extra: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "wayloop-contract-layout-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    for command in Command::ALL {
        for version in command.entry().versions() {
            for example in EXAMPLE_CASES {
                let file = dir.join(case_path(command.id(), version, example));
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, "{}").unwrap();
            }
        }
    }
    std::fs::write(dir.join("README.md"), "Not a case.").unwrap();
    for path in extra {
        std::fs::create_dir_all(dir.join(path)).unwrap();
    }
    dir
}

#[test]
fn a_folder_of_the_cases_that_names_no_command_or_no_version_fails() {
    // SPEC-0004 T1: the runner fails on a folder of tests/contract/ that names no entry.
    let dir = layout("complete", &[]);
    assert_eq!(
        discover(&dir).unwrap().len(),
        Command::ALL.len() * EXAMPLE_CASES.len()
    );
    std::fs::remove_dir_all(&dir).unwrap();
    for (extra, named) in [
        (
            "nope/v1",
            "tests/contract/nope: names no command of the registry",
        ),
        (
            "version/v2",
            "tests/contract/version/v2: names no version of version",
        ),
        (
            "version/v01",
            "tests/contract/version/v01: names no version of version",
        ),
        (
            "steps/latest",
            "tests/contract/steps/latest: names no version of steps",
        ),
    ] {
        let dir = layout(&extra.replace('/', "-"), &[extra]);
        let refused = discover(&dir).map(|c| c.len()).unwrap_err();
        assert_eq!(refused, named, "{extra}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn a_command_version_without_its_minimal_or_maximal_case_fails() {
    // SPEC-0004 R38: the two cases whose inputs are the examples of its tool definition.
    for example in EXAMPLE_CASES {
        let dir = layout(example, &[]);
        std::fs::remove_file(dir.join("steps/v1").join(format!("{example}.json"))).unwrap();
        let refused = discover(&dir).map(|c| c.len()).unwrap_err();
        assert_eq!(
            refused,
            format!("tests/contract/steps/v1: the case {example}.json is missing")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
