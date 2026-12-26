//! The registry of the contracts (ADR 0030 G5): every contract with its area, its name, its
//! current version and the types of its files. The generator (`wayloop-schemagen`), the
//! snapshots embedded in this crate and, later, the kinds of the core are built from
//! [`CONTRACTS`]; `scripts/schema_snapshots.py` refuses a folder under `schemas/` that it does
//! not list.
//!
//! Beside the contract of each command, the registry holds one [`CommandEntry`] with the
//! attributes of SPEC-0004 R19 (plan of SPEC-0004, D2). The commands are listed once, by the
//! macro `__commands!`, which builds [`COMMANDS`] here and the enum `Command` of `wayloop-core`
//! through [`command_enum!`](crate::command_enum!). The skill `add-command`
//! (`.agents/skills/add-command/SKILL.md`) lists every step of adding a command.

use core::num::NonZeroU32;

use super::events::{EVENT_COUNT, EVENTS};
use super::{
    CONFIG_SHOW_OUTPUT, INIT_OUTPUT, STEPS_OUTPUT, USER_CONFIGURATION_TYPE, VERSION_OUTPUT,
};
use super::{COUNTER_REVIEW_RESULT_TYPE, STEP_RESULT_TYPE, VERIFY_RESULT_TYPE};
use super::{Direction, ENVELOPE, Registered, VALIDATE_OUTPUT, joined, reread, schema_for};
use super::{PROJECTION_TYPE, STATE_TYPE};
use crate::ENVELOPE_VERSION;
use crate::artifact::{
    ArtifactKind, Brief, Change, CouncilReport, Epic, Gate, Handover, HandoverInput, Milestone,
    Specification, Story, Task,
};
use crate::commands::{EmptyInput, InitInput};
use crate::config::{Configuration, Layers};
use crate::input::{Commit, PullRequest};
use crate::result::PullRequestResult;
use crate::validate::{InputKind, ValidateInput};

crate::closed_enum! {
    /// The area of a contract, the first folder of its path under `schemas/`.
    pub enum Area {
        /// A document of the artifact model, read and written by the engine.
        Artifacts = "artifacts",
        /// A document a person or an agent hands to the engine, such as a hand-over.
        Inputs = "inputs",
        /// The input of a command and its envelope with the data of the command.
        Commands = "commands",
        /// A configuration file of a project: the project file and the user file (SPEC-0004,
        /// section Configuration).
        Config = "config",
        /// The envelope of every command, with data of any shape (ADR 0009 C1).
        Envelope = "envelope",
        /// A kind of ledger event: the header with the payload of the kind (SPEC-0003,
        /// Contracts of the ledger).
        Events = "events",
        /// A file of the ledger other than an event: the summary and the snapshot (SPEC-0003,
        /// Contracts of the ledger).
        Ledger = "ledger",
        /// The result of a step that the runtime hands to the engine, named after its step
        /// (SPEC-0002, Inputs, `step_result`).
        Results = "results",
    }
}

impl Area {
    /// Whether every change of a released version of a contract of this area, additive or
    /// not, is a new version: true for the events and the files of the ledger, whose older
    /// engines would refuse an added member of a known version instead of stopping on a version
    /// they do not know (SPEC-0003 R61; ADR 0030, amendment of 2026-11-22). The other areas
    /// follow rule (B): the current version may change additively.
    #[must_use]
    pub const fn every_change_is_a_version(self) -> bool {
        match self {
            Area::Events | Area::Ledger => true,
            Area::Artifacts
            | Area::Inputs
            | Area::Commands
            | Area::Config
            | Area::Envelope
            | Area::Results => false,
        }
    }
}

crate::closed_enum! {
    /// One file of a version of a contract. The spelling names the file: `v<N>.json` for the
    /// schema, `v<N>.<spelling>.json` for the others.
    pub enum Part {
        /// The schema of the contract: the input of a command, an artifact, the envelope.
        Schema = "schema",
        /// The output of a command: the envelope with the data of that command.
        Output = "output",
        /// The input of a document handed to the engine, such as a hand-over (SPEC-0001).
        Input = "input",
    }
}

impl Part {
    /// The name of the file of this part for `version`, for example `v1.output.json`.
    #[must_use]
    pub fn file_name(self, version: NonZeroU32) -> String {
        match self {
            Part::Schema => format!("v{version}.json"),
            other => format!("v{version}.{other}.json"),
        }
    }
}

/// One file of a contract: its part, the direction of its schema and the type that generates
/// it.
#[derive(Debug, Clone, Copy)]
pub struct ContractFile {
    /// Which file of the version.
    pub part: Part,
    /// Whether the engine reads the document (closed objects) or writes it (open objects).
    pub direction: Direction,
    /// The contract type whose schema the file holds.
    pub registered: Registered,
}

/// A contract: where its snapshots live, its current version and the types of its files.
#[derive(Debug, Clone, Copy)]
pub struct Contract {
    /// The first folder of its path under `schemas/`.
    pub area: Area,
    /// The second folder: lower-case letters, digits and underscores, from a letter.
    pub name: &'static str,
    /// The version the generator writes; earlier versions are frozen files (ADR 0030 G5).
    pub version: NonZeroU32,
    /// The files of every version, at most one per part.
    pub files: &'static [ContractFile],
}

impl Contract {
    /// The folder of the contract under `schemas/`, for example `envelope/result`.
    #[must_use]
    pub fn folder(&self) -> String {
        format!("{}/{}", self.area, self.name)
    }

    /// The path under `schemas/` of the file of `part` for `version`, for example
    /// `envelope/result/v1.json`; the `$id` of the snapshot is this path after
    /// [`PUBLISHED_AT`](super::PUBLISHED_AT).
    #[must_use]
    pub fn path(&self, part: Part, version: NonZeroU32) -> String {
        format!("{}/{}", self.folder(), part.file_name(version))
    }

    /// The embedded snapshot of the file `part` of `version`; `None` when it is not embedded.
    #[must_use]
    pub fn embedded(&self, part: Part, version: NonZeroU32) -> Option<Embedded> {
        let path = self.path(part, version);
        super::EMBEDDED.iter().find(|e| e.path == path).copied()
    }
}

/// The contract of a document the engine reads, an artifact type or an input: its schema is an
/// input (closed). `$kinds::$t` is the value that selects the schema, the `kind` of an artifact
/// (`ArtifactKind`) or the `input_kind` of the entry of an input (`InputKind`); its spelling is
/// the name of the contract, and the current version is the `schema_version` a current document
/// of the type carries. `$t` names both that value and the contract type, which share their
/// name. Each further file, `$part => $other`, holds a document the engine also reads, such as
/// the hand-over input, so it is closed too.
macro_rules! document {
    ($area:ident, $kinds:ident :: $t:ident, $version:expr $(, $part:ident => $other:ty)*) => {
        Contract {
            area: Area::$area,
            name: $kinds::$t.id(),
            version: $version,
            files: &[
                ContractFile {
                    part: Part::Schema,
                    direction: Direction::Input,
                    registered: registered!($t),
                },
                $(ContractFile {
                    part: Part::$part,
                    direction: Direction::Input,
                    registered: registered!($other),
                },)*
            ],
        }
    };
}

/// The brief (SPEC-0001, Brief).
pub const BRIEF: Contract = document!(Artifacts, ArtifactKind::Brief, NonZeroU32::MIN);

/// The council report (SPEC-0001, Council report).
pub const COUNCIL_REPORT: Contract =
    document!(Artifacts, ArtifactKind::CouncilReport, NonZeroU32::MIN);

/// The living specification (SPEC-0001, Living specification), in normalised form.
pub const SPECIFICATION: Contract =
    document!(Artifacts, ArtifactKind::Specification, NonZeroU32::MIN);

/// The change delta (SPEC-0001, Change delta).
pub const CHANGE: Contract = document!(Artifacts, ArtifactKind::Change, NonZeroU32::MIN);

/// The gate issue (SPEC-0001, Gate issue).
pub const GATE: Contract = document!(Artifacts, ArtifactKind::Gate, NonZeroU32::MIN);

/// The milestone (SPEC-0001, Milestone).
pub const MILESTONE: Contract = document!(Artifacts, ArtifactKind::Milestone, NonZeroU32::MIN);

/// The epic (SPEC-0001, Epic).
pub const EPIC: Contract = document!(Artifacts, ArtifactKind::Epic, NonZeroU32::MIN);

/// The user story (SPEC-0001, User story).
pub const STORY: Contract = document!(Artifacts, ArtifactKind::Story, NonZeroU32::MIN);

/// The task (SPEC-0001, Task).
pub const TASK: Contract = document!(Artifacts, ArtifactKind::Task, NonZeroU32::MIN);

/// The pull request input (SPEC-0001, Inputs).
pub const PULL_REQUEST: Contract = document!(Inputs, InputKind::PullRequest, NonZeroU32::MIN);

/// The commit input (SPEC-0001, Inputs).
pub const COMMIT: Contract = document!(Inputs, InputKind::Commit, NonZeroU32::MIN);

/// The hand-over (SPEC-0001, Hand-over record): the record, `v<N>.json`, and the input an
/// agent submits, `v<N>.input.json`, of one version (R22).
pub const HANDOVER: Contract =
    document!(Artifacts, ArtifactKind::Handover, NonZeroU32::MIN, Input => HandoverInput);

/// The result of the step `pull_request` (SPEC-0002, Inputs, `step_result`; I44): the pull
/// request and the head of the branch of the issue on the tracker after the step, the head
/// required (decided by the maintainer on 2026-11-28, final check 5). A document the runtime
/// hands to the engine, so an input, in the area `results` under the name of its step (#356,
/// decided by the maintainer on 2026-11-28).
pub const PULL_REQUEST_RESULT: Contract = Contract {
    area: Area::Results,
    name: "pull_request",
    version: NonZeroU32::MIN,
    files: &[ContractFile {
        part: Part::Schema,
        direction: Direction::Input,
        registered: registered!(PullRequestResult),
    }],
};

/// The contract of the result of an executor step named `$name`, an input of the area
/// `results` at version 1, read into `$registered` with its rules (SPEC-0002, the frame of a
/// result; #426, decided by the maintainer on 2026-12-21, Q73).
macro_rules! step_result {
    ($name:literal, $registered:expr) => {
        Contract {
            area: Area::Results,
            name: $name,
            version: NonZeroU32::MIN,
            files: &[ContractFile {
                part: Part::Schema,
                direction: Direction::Input,
                registered: $registered,
            }],
        }
    };
}

/// The result of `build` (SPEC-0002 R92 to R95): the step report.
pub const BUILD_RESULT: Contract = step_result!("build", STEP_RESULT_TYPE);

/// The result of `checklist` (SPEC-0002 R92 to R95, R97): the step report.
pub const CHECKLIST_RESULT: Contract = step_result!("checklist", STEP_RESULT_TYPE);

/// The result of `counter_review` (SPEC-0002 R24, R94): the step report and the objections.
pub const COUNTER_REVIEW_RESULT: Contract =
    step_result!("counter_review", COUNTER_REVIEW_RESULT_TYPE);

/// The result of `reanalysis` (SPEC-0002 R92 to R95): the step report.
pub const REANALYSIS_RESULT: Contract = step_result!("reanalysis", STEP_RESULT_TYPE);

/// The result of a lens of `review` (SPEC-0002 R92 to R95): the step report; the votes come
/// with SPEC-0008 and SPEC-0003, by an amendment of version 1 while no release holds it.
pub const REVIEW_RESULT: Contract = step_result!("review", STEP_RESULT_TYPE);

/// The result of `verify`, `verification_result` (SPEC-0002 R96): the facts of the checks and
/// the items of its dispatch.
pub const VERIFY_RESULT: Contract = step_result!("verify", VERIFY_RESULT_TYPE);

/// The contract of a command named `$name` at `$version`: its canonical input, the type
/// `$input`, closed, and its envelope with its data, `$output`, open (ADR 0009 C5).
macro_rules! command {
    ($name:literal, $version:expr, $input:ty, $output:expr) => {
        Contract {
            area: Area::Commands,
            name: $name,
            version: $version,
            files: &[
                ContractFile {
                    part: Part::Schema,
                    direction: Direction::Input,
                    registered: registered!($input),
                },
                ContractFile {
                    part: Part::Output,
                    direction: Direction::Output,
                    registered: $output,
                },
            ],
        }
    };
}

/// The command `validate` (SPEC-0001): its canonical input and its envelope with its data.
pub const VALIDATE: Contract =
    command!("validate", NonZeroU32::MIN, ValidateInput, VALIDATE_OUTPUT);

/// The command `config show` (SPEC-0004, section config show): the layers of the
/// configuration and the envelope with the effective configuration.
pub const CONFIG_SHOW: Contract =
    command!("config_show", NonZeroU32::MIN, Layers, CONFIG_SHOW_OUTPUT);

/// The command `init` (SPEC-0001, #5): what the channel found and chose, and the envelope with
/// the changes of the run.
pub const INIT: Contract = command!("init", NonZeroU32::MIN, InitInput, INIT_OUTPUT);

/// The command `version` (SPEC-0004, section version and steps): the empty object and the
/// envelope with the name of the engine.
pub const VERSION: Contract = command!("version", NonZeroU32::MIN, EmptyInput, VERSION_OUTPUT);

/// The command `steps` (SPEC-0004, section version and steps): the empty object and the
/// envelope with the steps of the issue cycle.
pub const STEPS: Contract = command!("steps", NonZeroU32::MIN, EmptyInput, STEPS_OUTPUT);

/// The contract of a document of the ledger written by the engine and read back as recorded:
/// `$registered` at version 1 in the area `ledger`, named `$name` (SPEC-0003, Contracts of the
/// ledger). Its depth is that of the state as recorded (ADR 0009, amendment of 2026-12-06).
macro_rules! recorded {
    ($name:literal, $registered:expr) => {
        Contract {
            area: Area::Ledger,
            name: $name,
            version: NonZeroU32::MIN,
            files: &[ContractFile {
                part: Part::Schema,
                direction: Direction::Input,
                registered: $registered,
            }],
        }
    };
}

/// The projection `state.yaml`: the revision, the `seq` and the state with the sizes of the
/// members that grow with the ledger (SPEC-0003 R25, section Storage; #528, decided by the
/// maintainer on 2026-12-26).
pub const PROJECTION: Contract = recorded!("projection", PROJECTION_TYPE);

/// The state with the members that grow with the ledger in full, as a snapshot holds it
/// (SPEC-0003 R31, section Storage; #528, decided by the maintainer on 2026-12-26): the member
/// `state` of the snapshot file `{schema_version, fold_version, engine_version, seq, revision,
/// state}`, whose `seq` and `revision` name the last event the state includes.
pub const STATE: Contract = recorded!("state", STATE_TYPE);

/// The project file `wayloop.toml` (SPEC-0004, section Configuration; R34): every section and
/// the root key `approvers`. It follows rule (B) of ADR 0030, as the area `inputs`.
pub const CONFIG_PROJECT: Contract = Contract {
    area: Area::Config,
    name: "project",
    version: NonZeroU32::MIN,
    files: &[ContractFile {
        part: Part::Schema,
        direction: Direction::Input,
        registered: registered!(Configuration),
    }],
};

/// The user file (SPEC-0004, section Configuration; R34): the personal sections of the one type
/// of the configuration, generated from it.
pub const CONFIG_USER: Contract = Contract {
    area: Area::Config,
    name: "user",
    version: NonZeroU32::MIN,
    files: &[ContractFile {
        part: Part::Schema,
        direction: Direction::Input,
        registered: USER_CONFIGURATION_TYPE,
    }],
};

/// The envelope `envelope/result`: the envelope that wraps the result of every command, with
/// data of any shape, at the version of `meta.envelope_version`. The output snapshot of each
/// command repeats it with the data of that command.
const RESULT: Contract = Contract {
    area: Area::Envelope,
    name: "result",
    version: ENVELOPE_VERSION,
    files: &[ContractFile {
        part: Part::Schema,
        direction: Direction::Output,
        registered: ENVELOPE,
    }],
};

/// Every contract, in the byte order of their folders: the contracts below, with the kinds of
/// event of [`EVENTS`] after `envelope/result`. A contract is never removed and its version
/// never goes back (ADR 0030 G5).
pub const CONTRACTS: &[Contract] = &ALL;

/// The contracts of [`CONTRACTS`] whose folders sort before `events/`.
const ARTIFACTS: [Contract; 10] = [
    BRIEF,
    CHANGE,
    COUNCIL_REPORT,
    EPIC,
    GATE,
    HANDOVER,
    MILESTONE,
    SPECIFICATION,
    STORY,
    TASK,
];

/// The contract of every command of [`COMMANDS`], in its order: the list of the command
/// contracts is the list of the commands, defined once.
const COMMAND_CONTRACTS: [Contract; COMMANDS.len()] = contracts_of(COMMANDS, RESULT);

/// The contract of each of `entries`, in their order; `fill` is overwritten. A length `N` other
/// than the number of entries fails when the constant is compiled.
#[expect(
    clippy::indexing_slicing,
    reason = "evaluated when compiled: an index out of bounds does not compile"
)]
const fn contracts_of<const N: usize>(entries: &[CommandEntry], fill: Contract) -> [Contract; N] {
    let mut all = [fill; N];
    let mut i = 0;
    while i < entries.len() {
        all[i] = *entries[i].contract;
        i += 1;
    }
    assert!(i == N, "the entries do not fill the list");
    all
}

/// The contracts of the area `config`, between the commands and `envelope/result`.
const CONFIGURATION: [Contract; 2] = [CONFIG_PROJECT, CONFIG_USER];

/// The contracts of [`CONTRACTS`] whose folders sort after `events/`.
const AFTER_EVENTS: [Contract; 11] = [
    COMMIT,
    PULL_REQUEST,
    PROJECTION,
    STATE,
    BUILD_RESULT,
    CHECKLIST_RESULT,
    COUNTER_REVIEW_RESULT,
    PULL_REQUEST_RESULT,
    REANALYSIS_RESULT,
    REVIEW_RESULT,
    VERIFY_RESULT,
];

/// Every contract, as an array.
const ALL: [Contract;
    ARTIFACTS.len() + COMMANDS.len() + CONFIGURATION.len() + 1 + EVENT_COUNT + AFTER_EVENTS.len()] =
    joined(
        &[
            &ARTIFACTS,
            &COMMAND_CONTRACTS,
            &CONFIGURATION,
            &[RESULT],
            &EVENTS,
            &AFTER_EVENTS,
        ],
        RESULT,
    );

crate::closed_enum! {
    /// What a command changes, one value of the list `changes` of its entry (SPEC-0004 R19,
    /// section Commands); the empty list means that the command changes nothing. The list
    /// decides read-only mode (R25), the dry run (R26) and the hint `readOnlyHint` of its tool
    /// definition (ADR 0024).
    pub enum Changed {
        /// Files of the project.
        Files = "files",
        /// Issues, pull requests or labels of the tracker.
        Tracker = "tracker",
        /// The ledger: the command appends events to it.
        Ledger = "ledger",
    }
}

crate::closed_enum! {
    /// Whether a command is offered as stable (SPEC-0004 R19): every command enters the
    /// registry as `preview`, and the maintainer marks it `available`, one line of its entry.
    pub enum CommandStatus {
        /// Implemented, and its contract may still change before it is marked available.
        Preview = "preview",
        /// Marked available by the maintainer.
        Available = "available",
    }
}

/// A command of the registry with the attributes of SPEC-0004 R19, the row of the table of
/// section Commands of that specification. Its identifier and its current version are those of
/// its contract, one source for both; the annotations and the `_meta` of its tool definition are
/// derived from it (ADR 0024), never written by hand.
#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is an independent column of the table of SPEC-0004 R19, not a state"
)]
pub struct CommandEntry {
    /// The contract of its input and its output, whose name is the identifier of the command.
    pub contract: &'static Contract,
    /// Whether the runtime loads the ledger and passes it to the entry point (R20).
    pub reads_ledger: bool,
    /// What it changes, each once; empty when it changes nothing.
    pub changes: &'static [Changed],
    /// Whether it runs the loop (R24).
    pub runs_loop: bool,
    /// The JSON pointer of its pageable list in the envelope, such as `/data/events`; none
    /// when it has none (R27).
    pub pageable: Option<&'static str>,
    /// The identifier of the specification that owns its data, such as `SPEC-0004`.
    pub owner: &'static str,
    /// Whether only a person at an interactive terminal may run it (SPEC-0003, section
    /// Person-only commands).
    pub person_only: bool,
    /// Whether running it again with the same input changes nothing more.
    pub idempotent: bool,
    /// Whether it deletes or overwrites what it changes; false for a command that only appends
    /// to the ledger or creates files.
    pub destructive: bool,
    /// Whether it is offered as stable.
    pub status: CommandStatus,
}

impl CommandEntry {
    /// The identifier of the command, written in `command` of the envelope: the name of its
    /// contract.
    #[must_use]
    pub const fn id(&self) -> &'static str {
        self.contract.name
    }

    /// The current version of the input and output schemas of the command.
    #[must_use]
    pub const fn version(&self) -> NonZeroU32 {
        self.contract.version
    }

    /// Whether the command changes nothing: files, the tracker and the ledger stay as they are.
    #[must_use]
    pub const fn changes_nothing(&self) -> bool {
        self.changes.is_empty()
    }

    /// The words of the command on the command line: its identifier split at underscores, so
    /// that `config_show` is `config show` (plan of SPEC-0004, D2).
    pub fn words(&self) -> impl Iterator<Item = &'static str> {
        self.id().split('_')
    }

    /// Every version of the command, from 1 to the current one: a contract never drops a
    /// version (ADR 0030 G5).
    pub fn versions(&self) -> impl Iterator<Item = NonZeroU32> {
        (1..=self.version().get()).filter_map(NonZeroU32::new)
    }

    /// Whether the engine runs `version` of the command: one of its [`versions`](Self::versions),
    /// from 1 to the current one.
    #[must_use]
    pub const fn runs(&self, version: NonZeroU32) -> bool {
        version.get() <= self.version().get()
    }
}

/// The contract cases every command version keeps, whose inputs are its minimal and maximal
/// inputs and the examples of its tool definition, in that order (SPEC-0004 R38).
pub const EXAMPLE_CASES: [&str; 2] = ["minimal", "maximal"];

/// The path of the contract case `case` of `version` of the command `id`, under
/// `tests/contract/`, for example `version/v1/minimal.json`.
#[must_use]
pub fn case_path(id: &str, version: NonZeroU32, case: &str) -> String {
    format!("{id}/v{version}/{case}.json")
}

/// The command `config show` (SPEC-0004, section Commands).
pub const CONFIG_SHOW_ENTRY: CommandEntry = CommandEntry {
    contract: &CONFIG_SHOW,
    reads_ledger: false,
    changes: &[],
    runs_loop: false,
    pageable: None,
    owner: "SPEC-0004",
    person_only: false,
    idempotent: true,
    destructive: false,
    status: CommandStatus::Preview,
};

/// The command `init` (SPEC-0004, section Commands; its data: SPEC-0001): it creates files and
/// the ledger, only for a person at an interactive terminal, and neither deletes nor overwrites
/// anything.
pub const INIT_ENTRY: CommandEntry = CommandEntry {
    contract: &INIT,
    reads_ledger: false,
    changes: &[Changed::Files, Changed::Ledger],
    runs_loop: false,
    pageable: None,
    owner: "SPEC-0001",
    person_only: true,
    idempotent: false,
    destructive: false,
    status: CommandStatus::Preview,
};

/// The command `steps` (SPEC-0004, section Commands).
pub const STEPS_ENTRY: CommandEntry = CommandEntry {
    contract: &STEPS,
    reads_ledger: false,
    changes: &[],
    runs_loop: false,
    pageable: None,
    owner: "SPEC-0004",
    person_only: false,
    idempotent: true,
    destructive: false,
    status: CommandStatus::Preview,
};

/// The command `validate` (SPEC-0004, section Commands; its data: SPEC-0001).
pub const VALIDATE_ENTRY: CommandEntry = CommandEntry {
    contract: &VALIDATE,
    reads_ledger: false,
    changes: &[],
    runs_loop: false,
    pageable: None,
    owner: "SPEC-0001",
    person_only: false,
    idempotent: true,
    destructive: false,
    status: CommandStatus::Preview,
};

/// The command `version` (SPEC-0004, section Commands).
pub const VERSION_ENTRY: CommandEntry = CommandEntry {
    contract: &VERSION,
    reads_ledger: false,
    changes: &[],
    runs_loop: false,
    pageable: None,
    owner: "SPEC-0004",
    person_only: false,
    idempotent: true,
    destructive: false,
    status: CommandStatus::Preview,
};

/// The one list of the commands of the registry, in the byte order of their identifiers, each
/// with the variant of the enum `Command` of the core and its entry; it calls `$callback` of
/// this crate with `$args`, then the list. Used by [`COMMANDS`] and by
/// [`command_enum!`](crate::command_enum!), so that the two cannot differ (ADR 0030 G5).
#[doc(hidden)]
#[macro_export]
macro_rules! __commands {
    ($callback:ident; $($args:tt)*) => {
        $crate::$callback! {
            $($args)*;
            /// `config show`: the effective configuration with the source of every value
            /// (SPEC-0004).
            ConfigShow = $crate::contract::CONFIG_SHOW_ENTRY,
            /// `init`: creates the structure of a project and its ledger (SPEC-0001).
            Init = $crate::contract::INIT_ENTRY,
            /// `steps`: the steps of the issue cycle, in order (SPEC-0004).
            Steps = $crate::contract::STEPS_ENTRY,
            /// `validate`: checks a set of artifacts and inputs (SPEC-0001).
            Validate = $crate::contract::VALIDATE_ENTRY,
            /// `version`: the name of the engine, with its version in the meta (SPEC-0004).
            Version = $crate::contract::VERSION_ENTRY,
        }
    };
}

/// [`COMMANDS`], from the list of `__commands!`.
#[doc(hidden)]
#[macro_export]
macro_rules! __command_entries {
    ($(#[doc = $doc:literal])*; $($(#[doc = $vdoc:literal])* $variant:ident = $entry:expr),+ $(,)?) => {
        $(#[doc = $doc])*
        pub const COMMANDS: &[$crate::contract::CommandEntry] = &[$($entry),+];
    };
}

crate::__commands!(__command_entries;
    /// Every command of the registry, once, in the byte order of their identifiers.
);

/// The enum of the commands of the registry, with one value per entry of [`COMMANDS`] in its
/// order, its doc comments and its attributes as written; `ALL`, every value in that order; and
/// `entry()`, the entry of a value. The core declares its enum `Command` with it (SPEC-0004
/// R19, ADR 0030 G5).
///
/// ```
/// wayloop_schemas::command_enum! {
///     /// A command.
///     pub enum Named
/// }
/// assert_eq!(Named::ALL.len(), wayloop_schemas::contract::COMMANDS.len());
/// assert_eq!(Named::Version.entry().id(), "version");
/// ```
#[macro_export]
macro_rules! command_enum {
    ($(#[$attr:meta])* $vis:vis enum $name:ident) => {
        $crate::__commands! { __command_enum; $(#[$attr])* $vis enum $name }
    };
}

/// The enum of [`command_enum!`](crate::command_enum!), from the list of `__commands!`.
#[doc(hidden)]
#[macro_export]
macro_rules! __command_enum {
    (
        $(#[$attr:meta])* $vis:vis enum $name:ident;
        $($(#[doc = $doc:literal])* $variant:ident = $entry:expr),+ $(,)?
    ) => {
        $(#[$attr])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis enum $name {
            $($(#[doc = $doc])* $variant,)+
        }

        impl $name {
            /// Every command, in the order of the registry.
            pub const ALL: [Self; $crate::contract::COMMANDS.len()] = [$(Self::$variant),+];

            /// The entry of the command in the registry of `wayloop-schemas`.
            #[must_use]
            pub const fn entry(self) -> &'static $crate::contract::CommandEntry {
                match self {
                    $(Self::$variant => &$entry,)+
                }
            }
        }
    };
}

/// A snapshot embedded in this crate: its path under `schemas/` and its text, byte for byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Embedded {
    /// The path under `schemas/`, for example `envelope/result/v1.json`.
    pub path: &'static str,
    /// The text of the snapshot, as committed.
    pub text: &'static str,
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;
    use std::collections::BTreeSet;

    use super::{Area, CONTRACTS, Changed, CommandEntry, CommandStatus, Contract, Part};
    use crate::contract::COMMANDS;
    use crate::contract::{EMBEDDED, TYPES, snapshot};

    fn version(n: u32) -> NonZeroU32 {
        NonZeroU32::new(n).unwrap()
    }

    #[test]
    fn a_command_runs_exactly_its_versions() {
        // Review of #55: one rule for the versions a command runs, read by the core.
        for entry in COMMANDS {
            let current = entry.version().get();
            for n in 1..=current + 2 {
                let runs = entry.versions().any(|v| v == version(n));
                assert_eq!(entry.runs(version(n)), runs, "{} v{n}", entry.id());
            }
            assert!(entry.runs(version(current)));
            assert!(!entry.runs(version(current + 1)));
        }
    }

    /// The contract of `path` under `schemas/`, the version and the part of its file.
    fn parse(path: &str) -> (&'static Contract, NonZeroU32, Part) {
        let (folder, file) = path.rsplit_once('/').unwrap();
        let contract = CONTRACTS
            .iter()
            .find(|c| c.folder() == folder)
            .unwrap_or_else(|| panic!("{path}: no contract has the folder {folder}"));
        let stem = file
            .strip_prefix('v')
            .unwrap()
            .strip_suffix(".json")
            .unwrap();
        let (number, part) = match stem.split_once('.') {
            Some((number, part)) => (number, Part::from_id(part).unwrap()),
            None => (stem, Part::Schema),
        };
        assert!(!number.starts_with('0'), "{path}");
        let v = NonZeroU32::new(number.parse().unwrap()).unwrap();
        assert_eq!(
            contract.path(part, v),
            path,
            "{path} is not written as the registry writes it"
        );
        (contract, v, part)
    }

    #[test]
    fn a_path_is_the_area_the_name_the_version_and_the_part() {
        let contract = Contract {
            area: Area::Commands,
            name: "validate",
            version: version(3),
            files: &[],
        };
        assert_eq!(contract.folder(), "commands/validate");
        assert_eq!(
            contract.path(Part::Schema, version(3)),
            "commands/validate/v3.json"
        );
        assert_eq!(
            contract.path(Part::Output, version(12)),
            "commands/validate/v12.output.json"
        );
        assert_eq!(Part::Input.file_name(version(1)), "v1.input.json");
        let areas: Vec<&str> = Area::ALL.iter().map(|a| a.id()).collect();
        assert_eq!(
            areas,
            [
                "artifacts",
                "inputs",
                "commands",
                "config",
                "envelope",
                "events",
                "ledger",
                "results"
            ]
        );
    }

    #[test]
    fn only_the_events_and_the_ledger_make_every_change_a_version() {
        // SPEC-0003 R61: stricter than rule (B) of ADR 0030 for these two areas only.
        let strict: Vec<Area> = Area::ALL
            .into_iter()
            .filter(|a| a.every_change_is_a_version())
            .collect();
        assert_eq!(strict, [Area::Events, Area::Ledger]);
    }

    #[test]
    fn the_envelope_is_registered_at_the_version_of_the_envelope() {
        let envelope = &super::RESULT;
        assert_eq!(envelope.folder(), "envelope/result");
        assert_eq!(envelope.version, crate::ENVELOPE_VERSION);
        assert_eq!(
            envelope.path(Part::Schema, envelope.version),
            "envelope/result/v1.json"
        );
    }

    #[test]
    fn every_contract_has_one_folder_valid_names_and_registered_types() {
        let folders: Vec<String> = CONTRACTS.iter().map(Contract::folder).collect();
        let mut sorted = folders.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(folders, sorted, "folders in byte order, each once");
        for contract in CONTRACTS {
            let name = contract.name.as_bytes();
            assert!(
                name.first().is_some_and(u8::is_ascii_lowercase),
                "{}",
                contract.name
            );
            assert!(
                name.iter()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_'),
                "{}",
                contract.name
            );
            assert_ne!(contract.files.len(), 0, "{}", contract.name);
            let parts: BTreeSet<Part> = contract.files.iter().map(|f| f.part).collect();
            assert_eq!(parts.len(), contract.files.len(), "{}", contract.name);
            for file in contract.files {
                assert!(
                    TYPES.iter().any(|t| t.name == file.registered.name),
                    "{} is not in contract::TYPES",
                    file.registered.name
                );
            }
        }
    }

    #[test]
    fn the_embedded_current_versions_are_the_snapshots_of_the_types() {
        // The committed snapshot of every current version, embedded in this crate, is the text
        // the types generate: a type changed without `just generate` fails here.
        for contract in CONTRACTS {
            for file in contract.files {
                let path = contract.path(file.part, contract.version);
                let embedded = contract
                    .embedded(file.part, contract.version)
                    .unwrap_or_else(|| panic!("{path} is not embedded: run `just generate`"));
                let schema = (file.registered.schema)(file.direction).unwrap();
                assert_eq!(
                    embedded.text,
                    snapshot(schema, &path).unwrap(),
                    "{path} differs from its type: run `just generate`"
                );
            }
        }
    }

    /// The attributes of a command of the registry, in the order of the columns of the table
    /// of section Commands of SPEC-0004: identifier, version, reads the ledger, changes, runs
    /// the loop, pageable list, owner, person-only, idempotent, destructive, status.
    type Row = (
        &'static str,
        u32,
        bool,
        &'static [Changed],
        bool,
        Option<&'static str>,
        &'static str,
        bool,
        bool,
        bool,
        CommandStatus,
    );

    fn row(entry: &CommandEntry) -> Row {
        (
            entry.id(),
            entry.version().get(),
            entry.reads_ledger,
            entry.changes,
            entry.runs_loop,
            entry.pageable,
            entry.owner,
            entry.person_only,
            entry.idempotent,
            entry.destructive,
            entry.status,
        )
    }

    #[test]
    fn the_registry_lists_every_command_once_with_the_row_of_its_table() {
        // SPEC-0004 R19, AC16: the rows of section Commands of the commands implemented, written
        // here from the table, never from the code; each is `preview`, and only `init` changes
        // something (#5).
        use CommandStatus::Preview;
        let rows: Vec<Row> = COMMANDS.iter().map(row).collect();
        assert_eq!(
            rows,
            [
                (
                    "config_show",
                    1,
                    false,
                    &[][..],
                    false,
                    None,
                    "SPEC-0004",
                    false,
                    true,
                    false,
                    Preview
                ),
                (
                    "init",
                    1,
                    false,
                    &[Changed::Files, Changed::Ledger][..],
                    false,
                    None,
                    "SPEC-0001",
                    true,
                    false,
                    false,
                    Preview
                ),
                (
                    "steps",
                    1,
                    false,
                    &[][..],
                    false,
                    None,
                    "SPEC-0004",
                    false,
                    true,
                    false,
                    Preview
                ),
                (
                    "validate",
                    1,
                    false,
                    &[],
                    false,
                    None,
                    "SPEC-0001",
                    false,
                    true,
                    false,
                    Preview
                ),
                (
                    "version",
                    1,
                    false,
                    &[],
                    false,
                    None,
                    "SPEC-0004",
                    false,
                    true,
                    false,
                    Preview
                ),
            ]
        );
        let changing: Vec<&str> = COMMANDS
            .iter()
            .filter(|c| !c.changes_nothing())
            .map(CommandEntry::id)
            .collect();
        assert_eq!(changing, ["init"]);
    }

    #[test]
    fn every_contract_of_a_command_has_one_entry_and_every_entry_its_contract() {
        // SPEC-0004 R19: the registry of commands and the registry of contracts name the same
        // commands, each once.
        let commands: Vec<&str> = CONTRACTS
            .iter()
            .filter(|c| c.area == Area::Commands)
            .map(|c| c.name)
            .collect();
        let entries: Vec<&str> = COMMANDS.iter().map(CommandEntry::id).collect();
        assert_eq!(entries, commands);
        for entry in COMMANDS {
            assert_eq!(entry.contract.area, Area::Commands, "{}", entry.id());
            let parts: Vec<Part> = entry.contract.files.iter().map(|f| f.part).collect();
            assert_eq!(parts, [Part::Schema, Part::Output], "{}", entry.id());
            assert!(entry.owner.starts_with("SPEC-"), "{}", entry.id());
        }
    }

    #[test]
    fn a_command_has_every_version_to_the_current_one_and_its_cases_their_paths() {
        const THREE: NonZeroU32 = NonZeroU32::new(3).unwrap();
        const AT_THREE: Contract = Contract {
            version: THREE,
            ..super::VERSION
        };
        let entry = CommandEntry {
            contract: &AT_THREE,
            ..super::VERSION_ENTRY
        };
        let three = THREE;
        let versions: Vec<u32> = entry.versions().map(NonZeroU32::get).collect();
        assert_eq!(versions, [1, 2, 3]);
        assert_eq!(
            super::case_path("config_show", three, super::EXAMPLE_CASES[1]),
            "config_show/v3/maximal.json"
        );
    }

    #[test]
    fn the_words_of_a_command_are_its_identifier_split_at_underscores() {
        let entry = CommandEntry {
            contract: &Contract {
                area: Area::Commands,
                name: "config_show",
                version: NonZeroU32::MIN,
                files: &[],
            },
            ..super::VERSION_ENTRY
        };
        assert_eq!(entry.words().collect::<Vec<_>>(), ["config", "show"]);
        assert_eq!(
            Changed::ALL.map(Changed::id),
            ["files", "tracker", "ledger"]
        );
        assert_eq!(
            CommandStatus::ALL.map(CommandStatus::id),
            ["preview", "available"]
        );
    }

    #[test]
    fn every_embedded_snapshot_belongs_to_a_version_of_a_registered_contract() {
        let paths: Vec<&str> = EMBEDDED.iter().map(|e| e.path).collect();
        let mut sorted = paths.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(paths, sorted, "paths in byte order, each once");
        for embedded in EMBEDDED {
            let (contract, v, part) = parse(embedded.path);
            assert!(
                v <= contract.version,
                "{}: after the current version",
                embedded.path
            );
            if v == contract.version {
                assert!(
                    contract.files.iter().any(|f| f.part == part),
                    "{}: a part the registry does not list",
                    embedded.path
                );
            }
        }
    }
}
