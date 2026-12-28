//! The command `init` (SPEC-0001, Where artifacts live; #5 as scoped by D8 of its plan): the
//! structure of a project and the decision of what a run creates.
//!
//! The structure is one list of the core, [`structure`]: a `README.md` in each folder of
//! YAML artifacts of [`LOCATIONS`] (git keeps no empty folder), then the constitution and the
//! templates of a specification under `specs/`, each file with its content embedded here. The
//! runtime reports which of these files exist, with the SHA-256 of their bytes, and whether a
//! ledger exists ([`InitInput`]); the core decides, in [`plan`], which files to create, which to
//! keep and report with the warning [`INIT_CONFLICT`] (Q1 of the plan of SPEC-0001), and the
//! genesis events of a new ledger (SPEC-0002 R53, through `genesis`). A file that exists is never
//! written: an identical one is left as it is, any other is kept and reported. A ledger that
//! exists is left as it is, and the run says so (#5, decided by the maintainer on 2026-12-22).
//!
//! A project without `wayloop.toml` gets the guide project file alone ([`guide`]): the values the
//! core deduces and the keys left for the person to fill, never a budget (#5, decided by the
//! maintainer on 2026-12-22).
//!
//! The runtime applies the [`Plan`]: it writes only the files it lists, inside the root of the
//! project and never through a symbolic link, then the genesis events through the one writer;
//! on a dry run it applies nothing (SPEC-0004 R26).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::OnceLock;

use core::num::NonZeroU32;

use serde_json::{Map, Value};
use wayloop_schemas::commands::{ConfigShowData, FoundFile, InitData, InitInput, LedgerFound};
use wayloop_schemas::config::Configuration;
use wayloop_schemas::contract::INIT;
use wayloop_schemas::hash::Sha256;
use wayloop_schemas::planned::PlannedChange;
use wayloop_schemas::value::{LedgerId, ProjectPath};

use crate::artifacts::locations::{LOCATIONS, Stored};
use crate::command::{COMMAND_INPUT, Ran, refused_input};
use crate::naming::branch::{SLUG_MAX_WORDS, slug};
use crate::state::config::{
    BUDGET_MIN, BUDGETS, BudgetKey, ENABLED_AUTONOMY_PROFILES, POLICY, PROJECT, PROJECT_FILE,
    PROJECT_NAME, VERIFY_CHECKS, genesis, project_name,
};
use crate::{Code, DefaultApplied, Diagnostics, Error, ErrorReport, Outcome, Pointer, Reason};

/// Warning: a file of the structure exists with other content, or is not a regular file reached
/// without a symbolic link; it is kept and nothing is written at its path (plan of SPEC-0001,
/// Q1). Reason `conflict`, at the entry of the file in `found`.
pub const INIT_CONFLICT: Code = Code::new("init_conflict");

/// The file that describes a folder of the structure, since git keeps no empty folder.
const README: &str = "README.md";

/// The member of the input that lists the files found.
const FOUND: &str = "found";

/// The `README.md` of each folder of YAML artifacts, in the order of [`LOCATIONS`].
const READMES: [&str; 3] = [
    include_str!("../templates/init/plan/briefs.md"),
    include_str!("../templates/init/plan/council.md"),
    include_str!("../templates/init/plan/items.md"),
];

// Each folder of YAML artifacts has its `README.md`: the counts agree when the crate compiles.
const _: () = assert!(yaml_locations() == READMES.len());

/// The number of locations of [`LOCATIONS`] whose files are YAML.
#[expect(
    clippy::indexing_slicing,
    reason = "evaluated when compiled: an index out of bounds does not compile"
)]
const fn yaml_locations() -> usize {
    let mut count = 0;
    let mut i = 0;
    while i < LOCATIONS.len() {
        if matches!(LOCATIONS[i].stored(), Stored::Yaml) {
            count += 1;
        }
        i += 1;
    }
    count
}

/// The files of the structure below the folder of the specifications, in the order of creation,
/// each with its path relative to that folder and its content. `_templates/` is a folder that
/// `wayloop validate` never reads as a specification.
const SPECIFICATION_FILES: [(&str, &str); 4] = [
    (
        "constitution.md",
        include_str!("../templates/init/specs/constitution.md"),
    ),
    (
        "_templates/spec.md",
        include_str!("../templates/init/specs/_templates/spec.md"),
    ),
    (
        "_templates/plan.md",
        include_str!("../templates/init/specs/_templates/plan.md"),
    ),
    (
        "_templates/tasks.md",
        include_str!("../templates/init/specs/_templates/tasks.md"),
    ),
];

/// One file of the structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructureFile {
    /// Its path, relative to the root of the project.
    pub path: ProjectPath,
    /// Its content, as written.
    pub content: &'static str,
    /// The SHA-256 of its content.
    pub sha256: Sha256,
}

/// The files of the structure, in the order of creation, built once for the process: the
/// `README.md` of each folder of YAML artifacts of [`LOCATIONS`], then the constitution and the
/// templates of a specification in the folder of the specifications.
#[must_use]
pub fn structure() -> &'static [StructureFile] {
    static STRUCTURE: OnceLock<Vec<StructureFile>> = OnceLock::new();
    STRUCTURE.get_or_init(|| {
        let yaml = LOCATIONS
            .iter()
            .filter(|l| l.stored() == Stored::Yaml)
            .map(|l| format!("{}/{README}", l.folder().path()))
            .zip(READMES);
        let specs = LOCATIONS
            .iter()
            .filter(|l| l.stored() == Stored::Markdown)
            .flat_map(|l| {
                let folder = l.folder().path();
                SPECIFICATION_FILES
                    .iter()
                    .map(move |(path, content)| (format!("{folder}/{path}"), *content))
            });
        yaml.chain(specs)
            .map(|(path, content)| StructureFile {
                path: ProjectPath::new(path),
                content,
                sha256: Sha256::from_digest(&crate::sha256::sha256(content.as_bytes())),
            })
            .collect()
    })
}

/// The identifier of a new ledger from `random`, sixteen random bytes read by the runtime: a
/// UUID of version 4 of RFC 9562, its version and variant bits set here, written in lower-case
/// hexadecimal with hyphens after the 8th, 12th, 16th and 20th digits, the form `uuid` of the
/// `ledger_id` (SPEC-0003, Events).
#[must_use]
pub fn ledger_id(mut random: [u8; 16]) -> LedgerId {
    random[6] = (random[6] & 0x0f) | 0x40;
    random[8] = (random[8] & 0x3f) | 0x80;
    let mut text = String::with_capacity(36);
    for (i, byte) in random.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        let _ = write!(text, "{byte:02x}");
    }
    LedgerId::new(text)
}

/// What a run of `init` does, decided by the core and applied by the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The files to create, in the order of creation.
    pub create: Vec<&'static StructureFile>,
    /// The index in `found` of each file kept with other content, in the order of the structure.
    pub conflicts: Vec<usize>,
    /// The drafts of the genesis events to write in a new ledger, in order; empty when a ledger
    /// exists.
    pub genesis: Vec<Map<String, Value>>,
    /// The kinds of the genesis events, in order, for the planned changes.
    pub kinds: Vec<wayloop_schemas::event::EventKind>,
    /// The defaults `genesis` applied to the configuration; empty when a ledger exists, since
    /// nothing is recorded.
    pub defaults_applied: Vec<DefaultApplied>,
    /// Whether a ledger existed.
    pub ledger_exists: bool,
    /// The guide project file to write when the project has none: then the only change of the
    /// run (#5, decided by the maintainer on 2026-12-22).
    pub guide: Option<Guide>,
}

/// The guide project file `wayloop.toml` that `init` writes in a project that has none (#5,
/// decided by the maintainer on 2026-12-22): the values the core deduces, and the keys left for
/// the person to fill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guide {
    /// Its path, `wayloop.toml`, at the root of the project.
    pub path: ProjectPath,
    /// Its content.
    pub content: String,
    /// The keys still to fill, spelt as `config show` spells them, in byte order.
    pub to_fill: Vec<String>,
}

/// The template of the guide project file, with the placeholders [`APPROVERS`], [`NAME_LINE`],
/// [`BUDGET_LINES`], [`NAME_WORDS`] and [`LEAST_BUDGET`], each once, so that the numbers it
/// states come from their constants.
const GUIDE: &str = include_str!("../templates/init/wayloop.toml");
/// The placeholder of the approvers in [`GUIDE`].
const APPROVERS: &str = "{approvers}";
/// The placeholder of the line of the name of the project in [`GUIDE`].
const NAME_LINE: &str = "{name}";
/// The placeholder of the lines of the token budgets in [`GUIDE`].
const BUDGET_LINES: &str = "{budgets}";
/// The placeholder of the most words of a project name in [`GUIDE`], [`SLUG_MAX_WORDS`].
const NAME_WORDS: &str = "{name_words}";
/// The placeholder of the least token budget in [`GUIDE`], [`BUDGET_MIN`].
const LEAST_BUDGET: &str = "{budget_min}";

/// The guide project file for `input` (#5, decided by the maintainer on 2026-12-22). The core
/// deduces what it can: the approvers, the person who runs the command; the name of the project,
/// the slug of the name of the root folder when it is a valid project name (the one slug rule of
/// the names of a checkout). It never chooses a token budget nor the checks of `verify`, whose
/// names are the project's own: each budget of the one table [`BudgetKey`] is a commented line,
/// and `policy.verify_checks` an example in a comment. A name it cannot deduce is left to fill
/// too.
///
/// # Errors
///
/// A failure of the engine when a key it lists is not a key of the configuration.
pub fn guide(input: &InitInput) -> Result<Guide, Box<Error>> {
    let name = input
        .root_name
        .as_deref()
        .and_then(slug)
        .and_then(|s| project_name(Some(&s)).ok());
    let name_line = name.as_ref().map_or_else(
        || "# TO FILL: name = \"\"".to_owned(),
        |n| format!("name = \"{}\"", n.as_str()),
    );
    let budgets: Vec<String> = BudgetKey::ALL
        .iter()
        .map(|k| format!("# {} =", k.id()))
        .collect();
    let content = GUIDE
        .replacen(APPROVERS, &format!("\"{}\"", input.run_by.as_str()), 1)
        .replacen(NAME_LINE, &name_line, 1)
        .replacen(BUDGET_LINES, &budgets.join("\n"), 1)
        .replacen(NAME_WORDS, &SLUG_MAX_WORDS.to_string(), 1)
        .replacen(LEAST_BUDGET, &BUDGET_MIN.to_string(), 1);
    let mut keys: Vec<(Option<&str>, &str)> = BudgetKey::ALL
        .iter()
        .map(|k| (Some(BUDGETS), k.id()))
        .collect();
    keys.push((Some(POLICY), VERIFY_CHECKS));
    if name.is_none() {
        keys.push((Some(PROJECT), PROJECT_NAME));
    }
    let mut to_fill = keys
        .into_iter()
        .map(|(section, member)| crate::config::key_name(section, member))
        .collect::<Result<Vec<String>, _>>()?;
    to_fill.sort_unstable();
    Ok(Guide {
        path: ProjectPath::new(PROJECT_FILE),
        content,
        to_fill,
    })
}

impl Plan {
    /// Whether the run creates the ledger: the one predicate the runtime and the channel read,
    /// true exactly when the plan holds genesis events.
    #[must_use]
    pub fn creates_ledger(&self) -> bool {
        !self.genesis.is_empty()
    }

    /// The changes of the plan, in the order the runtime applies them (SPEC-0004 R26): each file
    /// to create, then each event to append to a new ledger.
    #[must_use]
    pub fn changes(&self) -> Vec<PlannedChange> {
        let guide = self.guide.iter().map(|g| g.path.clone());
        let files = guide
            .chain(self.create.iter().map(|f| f.path.clone()))
            .map(PlannedChange::CreateFile);
        let events = self.kinds.iter().cloned().map(PlannedChange::AppendEvent);
        files.chain(events).collect()
    }
}

/// The plan of `init` for `input` with `configuration`, the configuration the layers give
/// without the defaults ([`crate::config::given`]), or none when the project has no project file.
/// The rules of the input first: every entry of `found` names a file of the structure, each once
/// (`command_input`). Without a project file, the plan is the guide project file alone, with no
/// other file and no ledger (#5, decided by the maintainer on 2026-12-22). Otherwise `genesis`,
/// which checks the configuration whether a ledger exists or not, so that `init` accepts the same
/// configurations on every run; then the files.
///
/// # Errors
///
/// The refusal of the input, or of the configuration by `genesis`, with every error found; or a
/// failure of the engine.
pub fn plan(
    input: &InitInput,
    configuration: Option<&Configuration>,
) -> Result<Plan, Box<ErrorReport>> {
    let files = structure();
    let found = found_files(input, files)?;
    let ledger_exists = input.ledger == LedgerFound::Present;
    let Some(configuration) = configuration else {
        let guide = guide(input).map_err(|e| Box::new(ErrorReport::single(*e)))?;
        return Ok(Plan {
            create: Vec::new(),
            conflicts: Vec::new(),
            genesis: Vec::new(),
            kinds: Vec::new(),
            defaults_applied: Vec::new(),
            ledger_exists,
            guide: Some(guide),
        });
    };
    let decided = genesis(
        configuration,
        &input.run_by,
        input.ledger_id.clone(),
        &input.at,
        ENABLED_AUTONOMY_PROFILES,
    )?;
    let mut create = Vec::new();
    let mut conflicts = Vec::new();
    for file in files {
        match found.get(file.path.as_str()) {
            None => create.push(file),
            Some((_, Some(hash))) if *hash == file.sha256 => {}
            Some((index, _)) => conflicts.push(*index),
        }
    }
    let (genesis, kinds, defaults_applied) = if ledger_exists {
        (Vec::new(), Vec::new(), Vec::new())
    } else {
        let kinds = decided.events.iter().map(|e| e.kind.clone()).collect();
        (decided.drafts, kinds, decided.defaults_applied)
    };
    Ok(Plan {
        create,
        conflicts,
        genesis,
        kinds,
        defaults_applied,
        ledger_exists,
        guide: None,
    })
}

/// The plan of `init` for `input` with the configuration of `layers`, for the runtime that
/// applies a run whose envelope succeeded: the same decision as the entry point, from the same
/// arguments, so that what is applied is what the envelope reports.
///
/// # Errors
///
/// The refusal of the configuration, of the input or of `genesis`; or a failure of the engine.
pub fn work(input: &InitInput, layers: &crate::config::Layers) -> Result<Plan, Box<ErrorReport>> {
    let checked =
        crate::config::checked(layers, false).map_err(|refusal| Box::new(refusal.report))?;
    let configuration = crate::config::given(&checked.effective.data)
        .map_err(|e| Box::new(ErrorReport::single(*e)))?;
    let project_file = crate::config::has_project_file(layers);
    plan(input, project_file.then_some(&configuration))
}

/// The refusal of `input`, an input given whole to the channel (`--input`), when it contradicts
/// what the runtime finds on the disk, `ledger` and `found`, before anything is written (T20-Q7;
/// #5, decided by the maintainer on 2026-12-22): one error `command_input`, reason `conflict`,
/// at `/ledger` when the ledger differs, and one at `/found` when the files differ in path or
/// hash, in any order; none when both agree. The comparison is linear in the entries.
#[must_use]
pub fn disagreement(
    input: &InitInput,
    ledger: LedgerFound,
    found: &[FoundFile],
) -> Option<ErrorReport> {
    let mut errors = Vec::new();
    if input.ledger != ledger {
        errors.push(Error::new(
            COMMAND_INPUT,
            format!(
                "The input says that the ledger is {}, and the channel finds it {}.",
                input.ledger.id(),
                ledger.id()
            ),
            Pointer::root().join("ledger"),
            Reason::Conflict,
        ));
    }
    let by_path = |files: &[FoundFile]| -> BTreeMap<String, Option<Sha256>> {
        files
            .iter()
            .map(|f| (f.path.as_str().to_owned(), f.sha256.clone()))
            .collect()
    };
    let given = input.found.as_deref().unwrap_or_default();
    if given.len() != found.len() || by_path(given) != by_path(found) {
        errors.push(Error::new(
            COMMAND_INPUT,
            "The files of the structure in the input differ from those the channel finds.",
            Pointer::root().join(FOUND),
            Reason::Conflict,
        ));
    }
    ErrorReport::from_errors(errors)
}

/// The entries of `found` by path: each with its index in `found` and its hash, if any.
type FoundByPath<'a> = BTreeMap<&'a str, (usize, Option<Sha256>)>;

/// The entries of `found` by path, each with its index and its hash, after the rules of the
/// input: a path that is not a file of `files` is refused with the reason `enum` and the paths of
/// the structure in `expected`, a path given twice with the reason `duplicate`. The map of the
/// structure is built once, so the work is linear in the entries.
fn found_files<'a>(
    input: &'a InitInput,
    files: &[StructureFile],
) -> Result<FoundByPath<'a>, Box<ErrorReport>> {
    let known: BTreeSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    let mut found = FoundByPath::new();
    let mut errors = Vec::new();
    for (index, entry) in input.found.iter().flatten().enumerate() {
        let path = entry.path.as_str();
        let pointer = Pointer::root().join(FOUND).join_index(index).join("path");
        if !known.contains(path) {
            errors.push(
                Error::new(
                    COMMAND_INPUT,
                    "The path is not a file of the structure of `wayloop init`.",
                    pointer,
                    Reason::Enum,
                )
                .with_expected(files.iter().map(|f| f.path.as_str())),
            );
        } else if let Some((first, _)) = found.get(path) {
            let first = Pointer::root().join(FOUND).join_index(*first).join("path");
            errors.push(
                Error::new(
                    COMMAND_INPUT,
                    "The path is given twice in found.",
                    pointer,
                    Reason::Duplicate,
                )
                .with_pointers([first]),
            );
        } else {
            found.insert(path, (index, entry.sha256.clone()));
        }
    }
    match ErrorReport::from_errors(errors) {
        Some(report) => Err(Box::new(report)),
        None => Ok(found),
    }
}

/// The error of an `operation` on the file of the structure at `path` that the file system of
/// the project refused with `detail`, while the runtime applied a plan: the code
/// `storage_failed` of an operation of a storage, reason `state`, exit code 3, so that one
/// condition has one code (T20-Q4; #5, decided by the maintainer on 2026-12-22). The operations
/// are those of the file system of the project, not of the storage of the ledger (SPEC-0003
/// R62): `create_dir`, `create`, `write` and `flush`. What was written before stays; a second
/// run completes the structure.
#[must_use]
pub fn write_failed(operation: &str, path: &ProjectPath, detail: &str) -> Error {
    Error::new(
        crate::ledger::STORAGE_FAILED,
        format!(
            "The file system of the project refused the operation {operation} on {}: {detail}. \
             Run `wayloop \
             init` again once the cause is removed.",
            path.as_str()
        ),
        Pointer::root(),
        Reason::State,
    )
}

/// The warning of the file of the structure at `path`, kept at the entry `index` of `found`.
fn conflict(index: usize, path: &str) -> Error {
    Error::new(
        INIT_CONFLICT,
        format!(
            "The file {path} exists with other content, or is not a regular file reached without \
             a symbolic link: it is kept, and nothing is written at its path."
        ),
        Pointer::root().join(FOUND).join_index(index),
        Reason::Conflict,
    )
}

/// The outcome of `version` of `init` on `input`, with the effective configuration of its
/// layers and whether they hold a project file: its data, the warnings of the files kept and the
/// defaults of `genesis`.
pub(crate) fn ran(
    version: NonZeroU32,
    input: &Value,
    configuration: Option<&ConfigShowData>,
    project_file: bool,
) -> Ran {
    let none = |outcome| (outcome, Diagnostics::default(), Vec::new());
    match refused_input(&INIT, version, input) {
        Err(failure) => return none(crate::reported(ErrorReport::single(*failure))),
        Ok(Some(report)) => return none(crate::reported(report)),
        Ok(None) => {}
    }
    let read = serde_json::from_value::<InitInput>(input.clone())
        .map_err(|e| format!("The input of init passed its schema and does not read: {e}."));
    let given = configuration
        .ok_or_else(|| "The configuration of init was not resolved.".to_owned())
        .and_then(|data| crate::config::given(data).map_err(|e| e.message().to_owned()));
    let (input, configuration) = match (read, given) {
        (Ok(input), Ok(configuration)) => (input, configuration),
        (Err(message), _) | (_, Err(message)) => return none(Outcome::internal(message)),
    };
    let plan = match plan(&input, project_file.then_some(&configuration)) {
        Ok(plan) => plan,
        Err(report) => return none(crate::reported(*report)),
    };
    let found = input.found.as_deref().unwrap_or_default();
    let warnings = plan
        .conflicts
        .iter()
        .filter_map(|i| found.get(*i).map(|f| conflict(*i, f.path.as_str())))
        .collect();
    let data = InitData {
        changes: plan.changes(),
        ledger_exists: plan.ledger_exists,
        to_fill: plan.guide.as_ref().map(|g| g.to_fill.clone()),
    };
    let outcome = Outcome::success(data).map_or_else(
        || Outcome::internal("The data of init is written as null."),
        crate::as_value,
    );
    (
        outcome,
        Diagnostics::new(warnings, Vec::new(), Vec::new()),
        plan.defaults_applied,
    )
}

#[cfg(test)]
mod tests;
