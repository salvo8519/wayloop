//! The command `init`, version 1 (SPEC-0001, Where artifacts live; #5): it creates the folders
//! and files of the structure of a project and the ledger with its genesis events (SPEC-0002
//! R53). Its input is what the channel found and chose: the person who runs it, the identifier
//! of the new ledger, the time of its first events, the files of the structure that exist and
//! whether a ledger exists; its data, the changes of the run.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::hash::Sha256;
use crate::planned::PlannedChange;
use crate::time::Timestamp;
use crate::value::{LedgerId, ProjectPath, TrackerHandle};

crate::contract_enum! {
    /// Whether the channel found a ledger under the folder `wayloop` of the git common
    /// directory, one that it loaded and verified (#5, decided by the maintainer on 2026-12-22).
    pub enum LedgerFound {
        /// No segment of a ledger exists: `init` creates the ledger.
        Absent = "absent",
        /// A ledger exists and was loaded: `init` records nothing in it.
        Present = "present",
    }
}

/// A file of the structure that exists, as the channel found it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FoundFile {
    /// The path of the file, relative to the root of the project: one of the files of the
    /// structure.
    pub path: ProjectPath,
    /// The SHA-256 of its bytes; absent when the channel did not hash it: the path is not a
    /// regular file, is reached through a symbolic link, cannot be read, or is larger than the
    /// bound of a stored file. Such a file is kept, never written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<Sha256>,
}

/// The input of `init`, version 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InitInput {
    /// The tracker handle of the person who runs the command, the approver of the first
    /// revision of the configuration (SPEC-0002 R53).
    pub run_by: TrackerHandle,
    /// The identifier of the ledger to create, a UUID chosen by the channel.
    pub ledger_id: LedgerId,
    /// The time of the genesis events, read by the channel from its clock, in whole seconds of
    /// UTC.
    pub at: Timestamp,
    /// Whether a ledger exists.
    pub ledger: LedgerFound,
    /// The files of the structure that exist, each once; absent or empty: none exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found: Option<Vec<FoundFile>>,
    /// The name of the folder at the root of the project, from which `init` deduces the name of
    /// the project when it writes the guide project file; absent: the name is left to fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_name: Option<String>,
}

/// The data of a result of `init`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InitData {
    /// The changes of the run, in the order they are applied (SPEC-0004 R26): each file of the
    /// structure to create, then each event to append to a new ledger. On a dry run none is
    /// applied; empty when the structure and the ledger exist.
    pub changes: Vec<PlannedChange>,
    /// Whether a ledger existed before the run: `init` then records nothing in it (#5, decided
    /// by the maintainer on 2026-12-22).
    pub ledger_exists: bool,
    /// The keys of `wayloop.toml` that the person fills before `init` creates the project,
    /// spelt as `config show` spells them and sorted in byte order; present only when the project
    /// has no `wayloop.toml`: the run writes the guide project file (on a dry run, would write
    /// it) as its only change (#5, decided by the maintainer on 2026-12-22).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_fill: Option<Vec<String>>,
}
