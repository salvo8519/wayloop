//! The statuses of the stored artifacts on the default branch, read through git, for the
//! member `base` of the input of `validate` (SPEC-0001 R13, R19; #6).
//!
//! The runtime reads, the core decides. [`base`] resolves a reference to a commit, lists the
//! files of the commit below the locations of the core with their sizes, keeps those the core
//! names stored artifacts ([`locations::discovered`], with its bound on the number of files),
//! reads each within the bounds of a file and of the set, as [`load`](super::load) reads the
//! working tree, and passes the entries to the core, which reads their identifiers and statuses
//! ([`base_statuses`]). Paths are those of the commit relative to the root of the project, so a
//! project in a folder of its repository is read at its own paths.
//!
//! - Git runs as two processes for the whole set, `ls-tree` and `cat-file --batch`, so the cost
//!   is linear in the files. `ls-tree` gives the size of each file, so an object larger than the
//!   bound of a file or than the bytes left of the set is never read: it becomes an unreadable
//!   entry, which gives no status. A symbolic link and a submodule of the commit are not files
//!   and are skipped, as discovery skips them in the working tree.
//! - Git runs without the variables of [`LOCAL_GIT_VARIABLES`], which a git hook or a caller
//!   may have set for another repository or another folder: the repository is the one that
//!   holds the root of the project, found from the root itself.
//! - There is no base when the root of the project is outside the work tree of a repository
//!   (no repository, or the folder `.git` itself) or is ignored by git there: its files are not
//!   versioned, so the default branch says nothing of them (#6, decided by the orchestrator on
//!   2026-11-28 by the maintainer's criterion). A project newly added on a branch is inside the
//!   work tree: the default branch holds none of its artifacts, so each is new and R19 applies.
//! - Without a reference, the default branch is `origin/HEAD`, the branch the remote names as
//!   its own; when git or that reference is missing, there is no base either.
//!
//! Without a base, the core lists the check `statuses` in `diagnostics.not_done` with the reason
//! `input_absent`, so a project without a default branch is never refused for it, nor checked
//! silently. A named reference that names no commit is an error whose kind is `NotFound`; any
//! other failure of git, to start or to answer, has the kind `Other`.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use wayloop_core::artifacts::base_statuses;
use wayloop_core::artifacts::locations::{
    self, LOCATIONS, MAX_FILES, MAX_LISTED, MAX_PROJECT_BYTES, Refused, StoredFile,
};
use wayloop_schemas::validate::{BaseStatus, DocumentEntry};

use super::{Budget, Content, LoadError};

/// The reference git names for the default branch of the remote `origin`.
const DEFAULT_BRANCH: &str = "refs/remotes/origin/HEAD";

/// The variables of the environment that point git at another repository, another work tree,
/// another index, objects or configuration than those of the folder it runs in, as git lists
/// its local variables (`git rev-parse --local-env-vars`). Git runs without them, so that the
/// repository read is always the one that holds the root of the project; the tests run git
/// without them too, through [`without_local_git`].
pub(crate) const LOCAL_GIT_VARIABLES: [&str; 15] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_PREFIX",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_GRAFT_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_SHALLOW_FILE",
    "GIT_IMPLICIT_WORK_TREE",
];

/// `command` without the variables of [`LOCAL_GIT_VARIABLES`].
pub(crate) fn without_local_git(command: &mut Command) -> &mut Command {
    for variable in LOCAL_GIT_VARIABLES {
        command.env_remove(variable);
    }
    command
}

/// Why the base of a reference could not be read: an error of the environment.
#[derive(Debug)]
pub struct BaseError {
    reference: String,
    kind: io::ErrorKind,
    detail: String,
}

impl BaseError {
    fn new(reference: &str, kind: io::ErrorKind, detail: impl Into<String>) -> Self {
        Self {
            reference: reference.to_owned(),
            kind,
            detail: detail.into(),
        }
    }

    /// A failure of git to start, to answer or to read `reference`, or a commit that holds
    /// more stored artifacts than a set may.
    fn git(reference: &str, detail: impl Into<String>) -> Self {
        Self::new(reference, io::ErrorKind::Other, detail)
    }

    /// The reference, as given, or the default branch.
    #[must_use]
    pub fn reference(&self) -> &str {
        &self.reference
    }

    /// `NotFound` when the reference names no commit; `InvalidData` when git names the commit
    /// with an empty name; `Other` for any other failure.
    #[must_use]
    pub fn kind(&self) -> io::ErrorKind {
        self.kind
    }
}

impl fmt::Display for BaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the base {}: {}", self.reference, self.detail)
    }
}

impl std::error::Error for BaseError {}

/// The statuses of the stored artifacts at `reference` in the git repository of the project at
/// `root`, or at its default branch when `reference` is `None`; `None` when the root is outside
/// the work tree of a repository or ignored there, and when no reference is given and the
/// default branch cannot be resolved.
///
/// # Errors
///
/// [`LoadError::Base`] when `reference` names no commit, git cannot start or read it, or the
/// commit holds more than [`MAX_FILES`] stored artifacts.
pub fn base(root: &Path, reference: Option<&str>) -> Result<Option<Vec<BaseStatus>>, LoadError> {
    let shown = reference.unwrap_or(DEFAULT_BRANCH);
    if !versioned(root, shown, reference.is_some())? {
        return Ok(None);
    }
    let commit = match (reference, commit(root, shown)) {
        (_, Ok(commit)) => commit,
        // Without a reference, a default branch that does not exist is no base.
        (None, Err(missing)) if missing.kind() == io::ErrorKind::NotFound => return Ok(None),
        (_, Err(error)) => return Err(error.into()),
    };
    let files = listed(root, &commit, shown)?;
    let entries = read_all(root, files, shown)?;
    Ok(Some(base_statuses(entries)))
}

/// Whether the root is inside the work tree of a repository and not ignored there; `false`
/// when git finds no repository, and when git cannot start and the reference `shown` was not
/// `named` but is the default branch.
fn versioned(root: &Path, shown: &str, named: bool) -> Result<bool, BaseError> {
    let inside = match git(root)
        .args(["rev-parse", "--is-inside-work-tree"])
        .stderr(Stdio::null())
        .output()
    {
        Ok(inside) => inside,
        Err(_) if !named => return Ok(false),
        Err(error) => return Err(failed(shown, &error)),
    };
    if !inside.status.success() || inside.stdout.trim_ascii() != b"true" {
        return Ok(false);
    }
    let ignored = git(root)
        .args(["check-ignore", "--quiet", "--", "."])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| failed(shown, &e))?;
    // 0: ignored; 1: not ignored; any other code is a failure of git.
    match ignored.code() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(BaseError::git(
            shown,
            "git could not tell whether the project is ignored",
        )),
    }
}

/// The commit `reference` names, as its full object name.
fn commit(root: &Path, reference: &str) -> Result<String, BaseError> {
    // A reference never starts with a hyphen: such an argument would be read as an option.
    if reference.is_empty() || reference.starts_with('-') {
        return Err(BaseError::new(
            reference,
            io::ErrorKind::NotFound,
            "not a reference",
        ));
    }
    let output = git(root)
        .args(["rev-parse", "--verify", "--quiet"])
        .arg(format!("{reference}^{{commit}}"))
        .stderr(Stdio::null())
        .output()
        .map_err(|e| failed(reference, &e))?;
    if !output.status.success() {
        return Err(BaseError::new(
            reference,
            io::ErrorKind::NotFound,
            "it names no commit of the repository",
        ));
    }
    named(reference, &output.stdout)
}

/// The name of a commit, as git wrote it for `reference` in `stdout`, without its white space.
fn named(reference: &str, stdout: &[u8]) -> Result<String, BaseError> {
    let name = String::from_utf8_lossy(stdout.trim_ascii()).into_owned();
    if name.is_empty() {
        return Err(BaseError::new(
            reference,
            io::ErrorKind::InvalidData,
            "git named its commit with an empty name",
        ));
    }
    Ok(name)
}

/// Git, run in the folder `root`, without the variables of [`LOCAL_GIT_VARIABLES`] and with no
/// prompt.
pub(crate) fn git(root: &Path) -> Command {
    let mut command = Command::new("git");
    without_local_git(&mut command)
        .arg("-C")
        .arg(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    command
}

/// A stored artifact of a commit: its file, its object name and its size in bytes.
type Listed = (StoredFile, String, usize);

/// The stored artifacts of `commit`, sorted and bounded by the core, with their object names
/// and sizes, found through one map built once.
fn listed(root: &Path, commit: &str, shown: &str) -> Result<Vec<Listed>, BaseError> {
    let folders = LOCATIONS.iter().map(|l| l.folder().path());
    let mut child = git(root)
        .args(["ls-tree", "-r", "-z", "-l", commit, "--"])
        .args(folders)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| failed(shown, &e))?;
    let stdout = child.stdout.take().ok_or_else(|| no_pipe(shown))?;
    let mut objects: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for record in BufReader::new(stdout).split(0) {
        if objects.len() >= MAX_LISTED {
            break;
        }
        let record = record.map_err(|e| failed(shown, &e))?;
        if let Some((path, object, size)) = file_of(&record) {
            if locations::is_stored(&path) {
                objects.insert(path, (object, size));
            }
        }
    }
    finish(child, shown, objects.len() < MAX_LISTED)?;
    let files = locations::discovered(objects.keys().cloned()).map_err(|refused| {
        let detail = match refused {
            Refused::TooManyFiles => {
                format!("it holds more than {MAX_FILES} stored artifacts, the bound of a set")
            }
            other => other.message(),
        };
        BaseError::git(shown, detail)
    })?;
    // The core keeps the paths it was given, each once.
    Ok(files
        .into_iter()
        .filter_map(|file| {
            let (object, size) = objects.get(file.path.as_str())?.clone();
            Some((file, object, size))
        })
        .collect())
}

/// The path, the object name and the size of one record of `ls-tree -z -l`,
/// `<mode> <type> <object> <size>\t<path>` with the size padded by spaces, when it is a regular
/// file whose path is UTF-8; a link (mode `120000`) and a submodule are not.
fn file_of(record: &[u8]) -> Option<(String, String, usize)> {
    let text = core::str::from_utf8(record).ok()?;
    let (meta, path) = text.split_once('\t')?;
    let mut fields = meta.split_ascii_whitespace();
    let mode = fields.next()?;
    let kind = fields.next()?;
    let object = fields.next()?;
    let size = fields.next()?.parse().ok()?;
    let regular = matches!(mode, "100644" | "100755") && kind == "blob";
    regular.then(|| (path.to_owned(), object.to_owned(), size))
}

/// The entries of `files`, read from git within the bounds of a file and of the set, as the
/// working tree is read: an object over the bounds is refused by its listed size and never
/// asked of git.
fn read_all(root: &Path, files: Vec<Listed>, shown: &str) -> Result<Vec<DocumentEntry>, BaseError> {
    let mut budget = Budget::new(MAX_PROJECT_BYTES);
    let mut entries = Vec::with_capacity(files.len());
    let mut batch: Option<Batch> = None;
    for (file, object, size) in files {
        let content = if let Some(refused) = budget.refusal(size) {
            refused
        } else {
            let started = if let Some(started) = &mut batch {
                started
            } else {
                batch.insert(Batch::start(root, shown)?)
            };
            Content::Bytes(started.blob(&object, size).map_err(|e| failed(shown, &e))?)
        };
        entries.push(budget.entry(file, content));
    }
    if let Some(started) = batch {
        started.finish(shown)?;
    }
    Ok(entries)
}

/// A running `git cat-file --batch`.
struct Batch {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Batch {
    /// Starts `cat-file --batch` in `root`.
    fn start(root: &Path, shown: &str) -> Result<Self, BaseError> {
        let mut child = git(root)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| failed(shown, &e))?;
        let stdin = child.stdin.take().ok_or_else(|| no_pipe(shown))?;
        let stdout = child.stdout.take().ok_or_else(|| no_pipe(shown))?;
        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }

    /// The bytes of the blob `object`, of `size` bytes as listed. One object at a time: git
    /// answers each line before the next is written, so neither pipe fills.
    fn blob(&mut self, object: &str, size: usize) -> io::Result<Vec<u8>> {
        writeln!(self.stdin, "{object}")?;
        self.stdin.flush()?;
        let mut header = String::new();
        // A header is an object name, a type and a size: far below this bound.
        self.stdout.by_ref().take(256).read_line(&mut header)?;
        if header.trim_end() != format!("{object} blob {size}") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "an unexpected answer of git",
            ));
        }
        let mut bytes = Vec::with_capacity(size);
        let wanted = u64::try_from(size).unwrap_or(u64::MAX);
        self.stdout.by_ref().take(wanted).read_to_end(&mut bytes)?;
        // The line break after the object.
        io::copy(&mut self.stdout.by_ref().take(1), &mut io::sink())?;
        if bytes.len() != size {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "git ended the object early",
            ));
        }
        Ok(bytes)
    }

    /// Closes the input of git and waits for it.
    fn finish(self, shown: &str) -> Result<(), BaseError> {
        let Self {
            child,
            stdin,
            stdout,
        } = self;
        drop(stdin);
        drop(stdout);
        finish(child, shown, true)
    }
}

/// Waits for `child`; an error when it failed and `complete` says its whole output was read.
/// A listing stopped at its bound ends the process early, which is no error of git.
fn finish(mut child: Child, shown: &str, complete: bool) -> Result<(), BaseError> {
    if !complete {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| failed(shown, &e))?;
    if complete && !status.success() {
        return Err(BaseError::git(shown, "git could not read it"));
    }
    Ok(())
}

/// The failure of git to start, to answer or to read `shown`.
fn failed(shown: &str, error: &io::Error) -> BaseError {
    BaseError::git(shown, format!("git could not read it: {error}"))
}

/// The failure to open a pipe to git.
fn no_pipe(shown: &str) -> BaseError {
    BaseError::git(shown, "no pipe to git")
}

#[cfg(test)]
mod tests;
