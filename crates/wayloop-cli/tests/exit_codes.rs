//! The process test of SPEC-0004 R23: every code of section Errors of SPEC-0004 has, in the
//! engine, the exit code that its row gives (#500). A row of the codes the loader of the ledger
//! reports (R40, class 7) is checked through `wayloop_core::not_loaded`, every other row through
//! `wayloop_core::not_applied`, and `usage` through `wayloop_core::usage_error`, so that the
//! engine decides each exit code as it does for a command. The test lives here because a test of
//! the core reads no file.
// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test reads the section Errors of the specification"
)]

use std::fs;
use std::path::Path;

use wayloop_core::{Code, Envelope, Error, ErrorReport, Pointer, Reason, USAGE};

/// The specification whose section Errors is checked.
const SPEC: &str = "../../specs/0004-cli-and-contracts/spec.md";

/// The words of the first cell of the row of the codes the loader of the ledger reports.
const LOADER_ROW: &str = "the loader of the ledger reports";

/// The codes of section Errors that no code of the engine reports yet, with the requirement
/// that builds them: the test asserts that each still has another exit code than its row, so
/// that it fails, and the code leaves this list, once it is built.
const NOT_BUILT: [&str; 1] = [
    // SPEC-0003 R51 adds it to `wayloop_schemas::ENVIRONMENT`.
    "ledger_storage_unsupported",
];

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

/// The exit code the engine gives to a report of the one error `code` with `reason`, reported
/// by the loader of the ledger when `loader` holds.
fn exit_code(code: &str, reason: Reason, loader: bool) -> u8 {
    let accepted: Envelope<_> = wayloop_core::usage_error("init", "A stand-in for a run.");
    if code == USAGE.id() {
        return accepted.exit_code().code();
    }
    let error = Error::new(
        // A code of the engine is a static identifier; the test leaks the few it reads.
        Code::new(code.to_owned().leak()),
        "Refused.",
        Pointer::root(),
        reason,
    );
    let report = ErrorReport::single(error);
    let envelope = if loader {
        wayloop_core::not_loaded(&accepted, report)
    } else {
        wayloop_core::not_applied(&accepted, report)
    };
    envelope.exit_code().code()
}

#[test]
fn every_code_of_section_errors_has_the_exit_code_of_its_row() {
    let text = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(SPEC)).unwrap();
    let rows = rows(&text);
    assert_ne!(rows.iter().filter(|row| row.loader).count(), 0);
    let mut differing = Vec::new();
    let mut checked = 0_usize;
    for row in &rows {
        for code in &row.codes {
            checked += 1;
            let given = exit_code(code, row.reason, row.loader);
            let built = !NOT_BUILT.contains(&code.as_str());
            if built == (given != row.exit_code) {
                differing.push(format!(
                    "{code}: the engine gives {given}, section Errors gives {}{}",
                    row.exit_code,
                    if built { "" } else { " (listed as not built)" }
                ));
            }
        }
    }
    assert_ne!(checked, 0);
    assert_eq!(differing, Vec::<String>::new());
}
