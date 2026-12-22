//! The process test of SPEC-0004 R23 (#500): every code of section Errors of SPEC-0004 has, in
//! the engine, the exit code that its row gives; the row of the codes the loader of the ledger
//! reports (R40, class 7) lists the codes of the lists of the loader, `BROKEN_CHAIN`,
//! `UNSUPPORTED` and `event_schema`, and its errors are located at a line of the ledger, as the
//! verifier locates them; every code of `ENVIRONMENT` is in a row of exit code 3; and only the
//! verifier of the ledger builds a source of kind ledger, so that no refusal of a command input
//! exits with 3 for it. Each report goes through `wayloop_core::not_applied`, and `usage`
//! through `wayloop_core::usage_error`, so that the engine decides each exit code as it does for
//! a command. The test lives here because a test of the core reads no file.
// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test reads the section Errors of the specification"
)]

use std::fs;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};

use wayloop_core::ledger::{BROKEN_CHAIN, EVENT_SCHEMA, UNSUPPORTED};
use wayloop_core::{
    Code, ENVIRONMENT, Envelope, Error, ErrorReport, Pointer, Reason, Source, USAGE,
};
use wayloop_schemas::value::{CommonDirPath, Line};

/// The specification whose section Errors is checked.
const SPEC: &str = "specs/0004-cli-and-contracts/spec.md";

/// The words of the first cell of the row of the codes the loader of the ledger reports.
const LOADER_ROW: &str = "the loader of the ledger reports";

/// The codes of section Errors that no code of the engine reports yet, with the requirement
/// that builds them: their exit code is not compared, and the test fails once one of them is in
/// a list of the engine, so that it leaves this list when it is built.
const NOT_BUILT: [&str; 2] = [
    // SPEC-0003 R51 adds it to `wayloop_schemas::ENVIRONMENT`.
    "ledger_storage_unsupported",
    // SPEC-0003 R49, R50.
    "ledger_regressed",
];

/// The files of the shipped code that may build a source of kind ledger: the verifier of the
/// ledger, and the contract type that reads one back.
const LEDGER_SOURCES: [&str; 2] = [
    "crates/wayloop-core/src/ledger/verify.rs",
    "crates/wayloop-schemas/src/error.rs",
];

/// `event_schema`, held in a static so that its identifier lives as long as the lists.
static SCHEMA: Code = EVENT_SCHEMA;

/// The root of the repository.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The identifiers of the lists of the engine: the loader of the ledger and the environment.
fn listed() -> (Vec<&'static str>, Vec<&'static str>) {
    let loader = BROKEN_CHAIN
        .iter()
        .map(|code| code.code().id())
        .chain(UNSUPPORTED.iter().map(|code| code.id()))
        .chain([SCHEMA.id()])
        .collect();
    let environment = ENVIRONMENT.iter().map(|code| code.id()).collect();
    (loader, environment)
}

/// One row of the table of codes of section Errors: its codes, its first reason, whether the
/// loader of the ledger reports them, and its exit code.
struct Row {
    codes: Vec<String>,
    reason: Reason,
    loader: bool,
    exit_code: u8,
}

/// The identifiers quoted in `cell`, each between backticks.
fn quoted(cell: &str) -> Vec<String> {
    cell.split('`')
        .skip(1)
        .step_by(2)
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
        .map(str::to_owned)
        .collect()
}

/// The rows of the first table of section Errors of `text`: the codes common to every command.
fn rows(text: &str) -> Vec<Row> {
    let section = text
        .split_once("\n## Errors\n")
        .map(|(_, after)| after)
        .unwrap();
    let section = section.split_once("\n## ").map_or(section, |(s, _)| s);
    let table = section
        .lines()
        .skip_while(|line| !line.starts_with("| Code | Reasons | Exit code |"))
        .skip(2)
        .take_while(|line| line.starts_with('|'));
    table
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split(" | ").collect();
            let reason = quoted(cells[1]).first().map_or(Reason::State, |id| {
                serde_json::from_value(serde_json::Value::String(id.clone())).unwrap()
            });
            Row {
                codes: quoted(cells[0]),
                reason,
                loader: cells[0].contains(LOADER_ROW),
                exit_code: cells[2].trim().parse().unwrap(),
            }
        })
        .collect()
}

/// The exit code the engine gives to a report of the one error `code` with `reason`, located at
/// a line of the ledger when `loader` holds, as the verifier of the ledger locates its errors.
fn exit_code(code: &str, reason: Reason, loader: bool) -> u8 {
    let accepted: Envelope<_> = wayloop_core::usage_error("init", "A stand-in for a run.");
    if code == USAGE.id() {
        return accepted.exit_code().code();
    }
    // A code of the engine is a static identifier; the test leaks the few it reads.
    let mut error = Error::new(
        Code::new(code.to_owned().leak()),
        "Refused.",
        Pointer::root(),
        reason,
    );
    if loader {
        error = error.with_location(Source::Ledger {
            ledger: CommonDirPath::new("wayloop/ledger/000000000000.jsonl"),
            line: Line::new(NonZeroU64::MIN),
        });
    }
    let report = ErrorReport::single(error);
    wayloop_core::not_applied(&accepted, report)
        .exit_code()
        .code()
}

/// The text of the shipped code of `file`: up to its first module of tests.
fn shipped(file: &Path) -> String {
    let text = fs::read_to_string(file).unwrap();
    match text.find("#[cfg(test)]") {
        Some(at) => text[..at].to_owned(),
        None => text,
    }
}

/// The Rust files under `folder`, recursively.
fn rust_files(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
}

#[test]
fn every_code_of_section_errors_has_the_exit_code_of_its_row() {
    let text = fs::read_to_string(root().join(SPEC)).unwrap();
    let rows = rows(&text);
    let (loader, environment) = listed();
    let mut differing = Vec::new();
    let mut checked = 0_usize;
    for row in &rows {
        for code in &row.codes {
            if NOT_BUILT.contains(&code.as_str()) {
                let built = loader.contains(&code.as_str()) || environment.contains(&code.as_str());
                assert!(!built, "{code} is built: remove it from NOT_BUILT");
                continue;
            }
            checked += 1;
            let given = exit_code(code, row.reason, row.loader);
            if given != row.exit_code {
                differing.push(format!(
                    "{code}: the engine gives {given}, section Errors gives {}",
                    row.exit_code
                ));
            }
        }
    }
    assert_ne!(checked, 0);
    assert_eq!(differing, Vec::<String>::new());
}

#[test]
fn the_row_of_the_loader_lists_the_codes_of_the_loader_and_every_code_of_the_environment_exits_with_3()
 {
    let text = fs::read_to_string(root().join(SPEC)).unwrap();
    let rows = rows(&text);
    let (loader, environment) = listed();
    let mut of_loader: Vec<&str> = rows
        .iter()
        .filter(|row| row.loader)
        .flat_map(|row| row.codes.iter().map(String::as_str))
        .filter(|code| !NOT_BUILT.contains(code))
        .collect();
    of_loader.sort_unstable();
    let mut expected = loader.clone();
    expected.sort_unstable();
    assert_eq!(of_loader, expected);
    let of_three: Vec<&str> = rows
        .iter()
        .filter(|row| row.exit_code == 3 && !row.loader)
        .flat_map(|row| row.codes.iter().map(String::as_str))
        .collect();
    let missing: Vec<&&str> = environment
        .iter()
        .filter(|c| !of_three.contains(c))
        .collect();
    assert_eq!(missing, Vec::<&&str>::new());
}

#[test]
fn only_the_verifier_of_the_ledger_builds_a_source_of_kind_ledger() {
    // A refusal of a command input never carries a source of kind ledger, which would give it
    // exit code 3 (SPEC-0004 R23; #500): a pattern that only matches one, `{ .. }`, is no build.
    let mut files = Vec::new();
    for krate in [
        "wayloop-schemas",
        "wayloop-core",
        "wayloop-runtime",
        "wayloop-cli",
    ] {
        rust_files(&root().join("crates").join(krate).join("src"), &mut files);
    }
    let mut building = Vec::new();
    for file in &files {
        let relative = file
            .strip_prefix(root())
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let is_test = relative.ends_with("/tests.rs") || relative.contains("/tests/");
        if is_test || LEDGER_SOURCES.contains(&relative.as_str()) {
            continue;
        }
        let text = shipped(file);
        let built = text
            .match_indices("Source::Ledger {")
            .any(|(at, _)| !text[at..].starts_with("Source::Ledger { .. }"));
        if built {
            building.push(relative);
        }
    }
    assert_ne!(files.len(), 0);
    assert_eq!(building, Vec::<String>::new());
}
