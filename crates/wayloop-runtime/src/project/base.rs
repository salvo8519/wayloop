//! The statuses of the stored artifacts on the default branch, read through git, for the
//! member `base` of the input of `validate` (SPEC-0001 R13, R19; #6).
//!
//! The runtime reads, the core decides. [`base`] resolves a reference to a commit, lists the
//! files of the commit below the locations of the core, keeps those the core names stored
//! artifacts ([`locations::discovered`], with its bound on the number of files), reads each
//! within the bounds of a file and of the set, as [`load`](super::load) reads the working
//! tree, and passes the entries to the core, which reads their identifiers and statuses
//! ([`base_statuses`]). Paths are those of the commit relative to the root of the project, so
//! a project in a folder of its repository is read at its own paths.
//!
//! Git runs as two processes for the whole set, `ls-tree` and `cat-file --batch`, so the cost
//! is linear in the files. A symbolic link and a submodule of the commit are not files and are
//! skipped, as discovery skips them in the working tree. A file that is larger than its bound,
//! or beyond the bound of the set, becomes an unreadable entry, which gives no status.
//!
//! Without a reference, the default branch is `origin/HEAD`, the branch the remote names as its
//! own. When git, the repository or that reference is missing, there is no base: the core then
//! lists the check `statuses` in `diagnostics.not_done` with the reason `input_absent`, so a
//! project without a default branch is never refused for it, nor checked silently.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

use wayloop_core::artifacts::base_statuses;
use wayloop_core::artifacts::locations::{
    self, LOCATIONS, MAX_FILE_BYTES, MAX_LISTED, MAX_PROJECT_BYTES, StoredFile,
};
use wayloop_schemas::validate::BaseStatus;

use super::{Content, LoadError, entry, refused_set};

/// The reference git names for the default branch of the remote `origin`.
const DEFAULT_BRANCH: &str = "refs/remotes/origin/HEAD";

/// Why the base of a named reference could not be read: an error of the environment.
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

    /// The reference, as given.
    #[must_use]
    pub fn reference(&self) -> &str {
        &self.reference
    }

    /// `NotFound` when the reference names no commit; another kind when git could not run or
    /// read it.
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
/// `root`, or at its default branch when `reference` is `None`; `None` when no reference is
/// given and the default branch cannot be resolved.
///
/// # Errors
///
/// [`LoadError::Base`] when `reference` names no commit, or git cannot run or read it;
/// [`LoadError::Refused`] when the commit holds more than
/// [`MAX_FILES`](locations::MAX_FILES) stored artifacts.
pub fn base(root: &Path, reference: Option<&str>) -> Result<Option<Vec<BaseStatus>>, LoadError> {
    let commit = match reference {
        Some(named) => commit(root, named)?,
        None => match default_branch(root) {
            Some(commit) => commit,
            None => return Ok(None),
        },
    };
    let shown = reference.unwrap_or(DEFAULT_BRANCH);
    let files = listed(root, &commit, shown)?;
    let entries = read_all(root, files, shown)?;
    Ok(Some(base_statuses(entries)))
}

/// The commit of the default branch, when git, the repository and `origin/HEAD` exist.
fn default_branch(root: &Path) -> Option<String> {
    commit(root, DEFAULT_BRANCH).ok()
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
        .map_err(|e| BaseError::new(reference, e.kind(), format!("git did not run: {e}")))?;
    if !output.status.success() {
        return Err(BaseError::new(
            reference,
            io::ErrorKind::NotFound,
            "it names no commit of the repository",
        ));
    }
    let name = String::from_utf8(output.stdout).unwrap_or_default();
    Ok(name.trim().to_owned())
}

/// Git, run in the folder `root`, with no pager and no prompt.
fn git(root: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    command
}

/// The stored artifacts of `commit`, sorted and bounded by the core, with their object names,
/// found through one map built once.
fn listed(root: &Path, commit: &str, shown: &str) -> Result<Vec<(StoredFile, String)>, LoadError> {
    let folders = LOCATIONS.iter().map(|l| l.folder().path());
    let mut child = git(root)
        .args(["ls-tree", "-r", "-z", commit, "--"])
        .args(folders)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| failed(shown, &e))?;
    let stdout = child.stdout.take().ok_or_else(|| no_pipe(shown))?;
    let mut objects: BTreeMap<String, String> = BTreeMap::new();
    for record in BufReader::new(stdout).split(0) {
        if objects.len() >= MAX_LISTED {
            break;
        }
        let record = record.map_err(|e| failed(shown, &e))?;
        if let Some((path, object)) = file_of(&record) {
            if locations::is_stored(&path) {
                objects.insert(path, object);
            }
        }
    }
    finish(child, shown, objects.len() < MAX_LISTED)?;
    let files = locations::discovered(objects.keys().cloned()).map_err(refused_set)?;
    // The core keeps the paths it was given, each once.
    Ok(files
        .into_iter()
        .filter_map(|file| {
            let object = objects.get(file.path.as_str())?.clone();
            Some((file, object))
        })
        .collect())
}

/// The path and the object name of one record of `ls-tree -z`, `<mode> <type> <object>\t<path>`,
/// when it is a regular file whose path is UTF-8; a link (mode `120000`) and a submodule are not.
fn file_of(record: &[u8]) -> Option<(String, String)> {
    let text = core::str::from_utf8(record).ok()?;
    let (meta, path) = text.split_once('\t')?;
    let mut fields = meta.split(' ');
    let mode = fields.next()?;
    let kind = fields.next()?;
    let object = fields.next()?;
    let regular = matches!(mode, "100644" | "100755") && kind == "blob";
    regular.then(|| (path.to_owned(), object.to_owned()))
}

/// The entries of `files`, read from git, each within [`MAX_FILE_BYTES`] and the set within
/// [`MAX_PROJECT_BYTES`], as the working tree is read.
fn read_all(
    root: &Path,
    files: Vec<(StoredFile, String)>,
    shown: &str,
) -> Result<Vec<wayloop_schemas::validate::DocumentEntry>, LoadError> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let mut child = git(root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| failed(shown, &e))?;
    let mut stdin = child.stdin.take().ok_or_else(|| no_pipe(shown))?;
    let stdout = child.stdout.take().ok_or_else(|| no_pipe(shown))?;
    let mut out = BufReader::new(stdout);
    let budget = MAX_PROJECT_BYTES;
    let mut used: usize = 0;
    let mut entries = Vec::with_capacity(files.len());
    for (file, object) in files {
        // One object at a time: git answers each line before the next is written, so neither
        // pipe fills.
        writeln!(stdin, "{object}").map_err(|e| failed(shown, &e))?;
        stdin.flush().map_err(|e| failed(shown, &e))?;
        let content =
            blob(&mut out, budget.saturating_sub(used), budget).map_err(|e| failed(shown, &e))?;
        used = used.saturating_add(content.bytes());
        let (entry, built) = entry(file, content, budget.saturating_sub(used));
        used = used.saturating_add(built);
        entries.push(entry);
    }
    drop(stdin);
    drop(out);
    finish(child, shown, true)?;
    Ok(entries)
}

/// The next object of `cat-file --batch`, `<object> blob <size>\n<bytes>\n`, kept when it fits
/// [`MAX_FILE_BYTES`] and `room`, the bytes left of a set of `budget`; skipped otherwise.
fn blob(out: &mut BufReader<ChildStdout>, room: usize, budget: usize) -> io::Result<Content> {
    let mut header = String::new();
    // A header is an object name, a type and a size: far below this bound.
    out.by_ref().take(256).read_line(&mut header)?;
    let size = header
        .trim_end()
        .rsplit(' ')
        .next()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|_| header.split(' ').nth(1) == Some("blob"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "an unexpected answer of git"))?;
    let keep = size <= MAX_FILE_BYTES && size <= room;
    let mut bytes = Vec::new();
    if keep {
        bytes.reserve(size);
        out.by_ref().take(size as u64).read_to_end(&mut bytes)?;
    } else {
        io::copy(&mut out.by_ref().take(size as u64), &mut io::sink())?;
    }
    // The line break after the object.
    io::copy(&mut out.by_ref().take(1), &mut io::sink())?;
    Ok(if size > MAX_FILE_BYTES {
        Content::TooLarge
    } else if !keep {
        Content::BeyondTheSet(budget)
    } else {
        Content::Bytes(bytes)
    })
}

/// Waits for `child`; an error when it failed and `complete` says its whole output was read.
/// A listing stopped at its bound ends the process early, which is no error of git.
fn finish(mut child: Child, shown: &str, complete: bool) -> Result<(), LoadError> {
    if !complete {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| failed(shown, &e))?;
    if complete && !status.success() {
        return Err(LoadError::Base(BaseError::new(
            shown,
            io::ErrorKind::Other,
            "git could not read it",
        )));
    }
    Ok(())
}

/// The error of git that could not run or read `shown`.
fn failed(shown: &str, error: &io::Error) -> LoadError {
    LoadError::Base(BaseError::new(
        shown,
        error.kind(),
        format!("git could not read it: {error}"),
    ))
}

/// The error of a pipe to git that was not opened.
fn no_pipe(shown: &str) -> LoadError {
    LoadError::Base(BaseError::new(
        shown,
        io::ErrorKind::BrokenPipe,
        "no pipe to git",
    ))
}

#[cfg(test)]
mod tests;
