//! The parts of the tool definition of every command version that the registry and the
//! contract cases decide (ADR 0024; SPEC-0004 R19, R38; plan of SPEC-0004, D3).
//!
//! For each version of each command of the registry that a channel may expose (not
//! `person_only`, SPEC-0004 R19), [`tool`] gives the name of the tool, its annotations
//! `readOnlyHint` (the command changes nothing), `destructiveHint` and `idempotentHint` and its
//! `_meta` with the version and the status, all from the entry of the registry, never written by
//! hand; and its examples, the inputs of the cases `minimal.json` and `maximal.json` of that
//! version under `tests/contract/` (R38):
//!
//! ```json
//! {"name": "version", "annotations": {"readOnlyHint": true, "destructiveHint": false,
//!   "idempotentHint": true}, "_meta": {"command_version": 1, "status": "preview"},
//!  "examples": [{}, {}]}
//! ```
//!
//! It is not a whole tool definition: the schema inlined without `$ref` and the optional values
//! written as `anyOf` with `null` stay with the adapter that ships the definitions (SPEC-0016).
//! Nothing is written to a file: a published crate cannot embed files of `tests/`.

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the generator reads the contract cases: a tool of the repository, not a pure crate"
)]

use core::fmt;
use core::num::NonZeroU32;
use std::path::Path;

use serde_json::{Value, json};
use wayloop_schemas::contract::CommandEntry;

/// The cases whose inputs are the examples of a tool, in their order (SPEC-0004 R38).
pub const EXAMPLE_CASES: [&str; 2] = ["minimal", "maximal"];

/// Why the parts of a tool could not be built, naming the command version.
#[derive(Debug)]
pub enum ToolFault {
    /// A case of the examples is missing or cannot be read as JSON.
    Case {
        /// The identifier of the command.
        command: &'static str,
        /// The version of the command.
        version: NonZeroU32,
        /// The name of the case, such as `minimal`.
        case: &'static str,
        /// What went wrong.
        detail: String,
    },
    /// A case of the examples has no member `input`, so no example.
    NoInput {
        /// The identifier of the command.
        command: &'static str,
        /// The version of the command.
        version: NonZeroU32,
        /// The name of the case.
        case: &'static str,
    },
}

impl fmt::Display for ToolFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToolFault::Case {
                command,
                version,
                case,
                detail,
            } => write!(f, "{command} v{version}: the case {case}.json {detail}"),
            ToolFault::NoInput {
                command,
                version,
                case,
            } => write!(
                f,
                "{command} v{version}: the case {case}.json has no member `input`"
            ),
        }
    }
}

impl std::error::Error for ToolFault {}

/// The input of the case `case` of `version` of `entry`, under `cases`, a folder laid out as
/// `tests/contract/`.
fn example(
    entry: &CommandEntry,
    version: NonZeroU32,
    case: &'static str,
    cases: &Path,
) -> Result<Value, ToolFault> {
    let fault = |detail: String| ToolFault::Case {
        command: entry.id(),
        version,
        case,
        detail,
    };
    let path = cases
        .join(entry.id())
        .join(format!("v{version}"))
        .join(format!("{case}.json"));
    let text = std::fs::read_to_string(&path).map_err(|e| fault(format!("cannot be read: {e}")))?;
    let mut document: Value =
        serde_json::from_str(&text).map_err(|e| fault(format!("is not JSON: {e}")))?;
    document
        .get_mut("input")
        .map(Value::take)
        .ok_or(ToolFault::NoInput {
            command: entry.id(),
            version,
            case,
        })
}

/// The parts of the tool of `version` of `entry`, with the examples of its cases under `cases`.
///
/// # Errors
///
/// The [`ToolFault`] of the first case of the examples that is missing, is not JSON or has no
/// input.
pub fn tool(entry: &CommandEntry, version: NonZeroU32, cases: &Path) -> Result<Value, ToolFault> {
    let examples = EXAMPLE_CASES
        .into_iter()
        .map(|case| example(entry, version, case, cases))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({
        "name": entry.id(),
        "annotations": {
            "readOnlyHint": entry.changes_nothing(),
            "destructiveHint": entry.destructive,
            "idempotentHint": entry.idempotent,
        },
        "_meta": {
            "command_version": version.get(),
            "status": entry.status.id(),
        },
        "examples": examples,
    }))
}

/// The parts of the tool of every version of every entry of `entries` that a channel may
/// expose, in the order of the entries, then of the versions; a `person_only` command has none
/// (SPEC-0004 R19).
///
/// # Errors
///
/// The [`ToolFault`] of the first command version whose examples cannot be read.
pub fn tools(entries: &[CommandEntry], cases: &Path) -> Result<Vec<Value>, ToolFault> {
    let mut found = Vec::new();
    for entry in entries.iter().filter(|e| !e.person_only) {
        for version in (1..=entry.version().get()).filter_map(NonZeroU32::new) {
            found.push(tool(entry, version, cases)?);
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    // A test stops at the line that failed.
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "a test of the generator reads and writes case files"
    )]

    use core::num::NonZeroU32;
    use std::path::{Path, PathBuf};

    use serde_json::{Value, json};
    use wayloop_schemas::contract::{COMMANDS, Changed, CommandEntry, VERSION_ENTRY};

    use super::{ToolFault, tool, tools};

    fn cases_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/contract")
    }

    /// The input of the case `name` of `id` at version `version`, read here apart from the
    /// function under test.
    fn input_of(root: &Path, id: &str, version: u32, name: &str) -> Value {
        let path = root.join(format!("{id}/v{version}/{name}.json"));
        let case: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        case["input"].clone()
    }

    #[test]
    fn every_tool_takes_its_hints_and_meta_from_the_registry_and_its_examples_from_the_cases() {
        // SPEC-0004 R19, R38, AC16, AC36 (examples clause); ADR 0024; plan D3.
        let root = cases_root();
        let generated = tools(COMMANDS, &root).unwrap();
        let versions: usize = COMMANDS.iter().map(|e| e.version().get() as usize).sum();
        assert_eq!(generated.len(), versions);
        for tool in &generated {
            let name = tool["name"].as_str().unwrap();
            let entry = COMMANDS.iter().find(|e| e.id() == name).unwrap();
            let version = tool["_meta"]["command_version"].as_u64().unwrap();
            assert_eq!(
                tool["annotations"],
                json!({
                    "readOnlyHint": entry.changes.is_empty(),
                    "destructiveHint": entry.destructive,
                    "idempotentHint": entry.idempotent,
                }),
                "{name}"
            );
            assert_eq!(tool["_meta"]["status"], "preview", "{name}");
            let version = u32::try_from(version).unwrap();
            assert!(version >= 1 && version <= entry.version().get(), "{name}");
            assert_eq!(
                tool["examples"],
                json!([
                    input_of(&root, name, version, "minimal"),
                    input_of(&root, name, version, "maximal"),
                ]),
                "{name}"
            );
        }
        // Every command of the registry changes nothing today: each is read-only.
        assert!(
            generated
                .iter()
                .all(|t| t["annotations"]["readOnlyHint"] == true)
        );
        assert_eq!(
            tools(COMMANDS, &root).unwrap(),
            generated,
            "the same every run"
        );
    }

    /// A folder of cases with the cases `minimal` and `maximal` of `version` v1, whose inputs
    /// are `{}` and `{"n": 1}`.
    fn fixture(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "wayloop-schemagen-tools-{tag}-{}",
            std::process::id()
        ));
        let folder = root.join("version/v1");
        std::fs::create_dir_all(&folder).unwrap();
        for (name, input) in [("minimal", json!({})), ("maximal", json!({"n": 1}))] {
            let case = json!({"description": "d", "input": input});
            std::fs::write(folder.join(format!("{name}.json")), case.to_string()).unwrap();
        }
        root
    }

    #[test]
    fn the_hints_follow_the_attributes_of_the_entry() {
        // readOnlyHint is true exactly when the command changes nothing; destructiveHint and
        // idempotentHint are the attributes of the registry (SPEC-0004 R19).
        let root = fixture("hints");
        let v1 = NonZeroU32::MIN;
        let changing = CommandEntry {
            changes: &[Changed::Files, Changed::Ledger],
            destructive: true,
            idempotent: false,
            ..VERSION_ENTRY
        };
        let generated = tool(&changing, v1, &root).unwrap();
        assert_eq!(
            generated["annotations"],
            json!({"readOnlyHint": false, "destructiveHint": true, "idempotentHint": false})
        );
        assert_eq!(generated["examples"], json!([{}, {"n": 1}]));
        assert_eq!(
            generated["_meta"],
            json!({"command_version": 1, "status": "preview"})
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_person_only_command_has_no_tool() {
        // SPEC-0004 R19: no channel but the command line on a terminal exposes it.
        let root = fixture("person");
        let person = CommandEntry {
            person_only: true,
            ..VERSION_ENTRY
        };
        assert_eq!(tools(&[person], &root).unwrap(), Vec::<Value>::new());
        assert_eq!(tools(&[VERSION_ENTRY], &root).unwrap().len(), 1);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_missing_case_or_a_case_without_an_input_is_named() {
        let v1 = NonZeroU32::MIN;
        for name in ["minimal", "maximal"] {
            let root = fixture(name);
            std::fs::remove_file(root.join(format!("version/v1/{name}.json"))).unwrap();
            let fault = tool(&VERSION_ENTRY, v1, &root).unwrap_err();
            assert!(matches!(fault, ToolFault::Case { .. }), "{fault}");
            assert!(
                fault
                    .to_string()
                    .starts_with(&format!("version v1: the case {name}.json")),
                "{fault}"
            );
            std::fs::remove_dir_all(&root).unwrap();
        }
        let root = fixture("text");
        let text = json!({"description": "d", "input_text": "{"}).to_string();
        std::fs::write(root.join("version/v1/maximal.json"), text).unwrap();
        let fault = tool(&VERSION_ENTRY, v1, &root).unwrap_err();
        assert_eq!(
            fault.to_string(),
            "version v1: the case maximal.json has no member `input`"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
