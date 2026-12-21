//! The stored artifacts of a project, read into the canonical input of `validate` (SPEC-0001,
//! Where artifacts live; plan of SPEC-0001, Boundary and D1).
//!
//! The core decides which files are artifacts, in which order, and the bounds of what is read
//! ([`wayloop_core::artifacts::locations`]); this module only lists the folders the core names,
//! reads the files and changes their syntax. Its guarantees:
//!
//! - [`discover`] lists the files below each location of the core, down to its depth, and
//!   passes their paths, relative to the root with `/` separators, to the core, which refuses
//!   more than [`MAX_FILES`](locations::MAX_FILES) of them; it keeps at most
//!   [`MAX_LISTED`] paths that the core reads and lists no further, so a folder of any size
//!   takes bounded memory. A location whose folder, or a parent of it below the root, is a
//!   symbolic link or not a folder is treated as absent, as is a missing one; below a
//!   location, a link, a special file and a name that is not UTF-8 are skipped. Discovery
//!   therefore lists no folder and no file outside the project.
//! - [`project_input`] loads the files: it resolves the root and every file through their
//!   links and refuses, with [`LoadError::Refused`], a file whose resolved path is not inside
//!   the resolved root or does not have the extension of its path, so that a link cannot turn
//!   another file into an artifact. It opens each file without following a final symbolic
//!   link on Unix, checks its type on the open handle and refuses one that is not a regular
//!   file (a folder, a pipe, a device) as an error of the environment before reading a byte,
//!   so that a read never blocks ([`crate::regular`]). It reads at most
//!   [`MAX_FILE_BYTES`] of a file and counts at most [`MAX_PROJECT_BYTES`] for the whole set:
//!   the bytes read and the counted bytes of every document built, an estimate of their
//!   memory (see [`locations::VALUE_COST_BYTES`]). It builds one entry of `documents` per
//!   file, in the order given: a YAML file as a `document` with the line of each value, a
//!   Markdown file as `markdown` text. A file that is larger than its bound, would exceed the
//!   bound of the set or of a document, is not UTF-8 or does not parse becomes an `unreadable`
//!   entry with the line of the fault, a message and the bound of size it passed, if any, which
//!   the core reports as a `syntax` error of the file, or as a `length` error for a bound of
//!   size, once for all the files beyond the bound of the set (R12; #416); it is never loaded
//!   and never aborts the run.
//! - [`base`] reads the statuses of the stored artifacts at a git reference, by default the
//!   default branch, for the checks of transitions and initial statuses (SPEC-0001 R13, R19).
//! - [`adrs`] lists the files of the folder of the ADRs that the core names, as a location is
//!   listed and within the same bound, and passes their paths to the core, which keeps the
//!   numbers of the ADRs; with no such folder, `adrs` stays absent and the core does not check
//!   the citations of ADRs.
//! - [`roadmap`] reads the roadmap file that the core names, alone and within the bounds of
//!   one file and one document, and passes its document to the core, which keeps the
//!   identifiers of its milestones (#229); with no such file, `milestones` stays absent. A
//!   roadmap file that exists but is not read is never an error of the command: it is given in
//!   `roadmap_unreadable`, with the line of its fault and what the parser or the platform
//!   said, and the core warns of it (#229, decided by the maintainer on 2026-11-29).
//!
//! The entries carry the path of their file as their origin, so every error of the core gives
//! the file and the line of the faulty value in `source` (R12).
//!
//! A file is resolved, checked and then opened. A link put in place of the file itself between
//! those steps is refused when it is opened on Unix; a folder above it changed by another
//! process in between is not detected, and neither is a final link on other platforms: the
//! project is assumed not to change while it is read.

use std::fmt;
use std::fs;
use std::io::{self, Read as _};
use std::path::{Component, Path, PathBuf};

use crate::regular::FinalLink;

use wayloop_core::artifacts::locations::{
    self, ADR_DEPTH, ADR_FOLDER, LOCATIONS, MAX_DOCUMENT_BYTES, MAX_FILE_BYTES, MAX_LISTED,
    MAX_PROJECT_BYTES, ROADMAP_FILE, Refused, Stored, StoredFile,
};
use wayloop_schemas::validate::{
    ArtifactFolder, DocumentEntry, EntryFormat, FreeDocument, Origin, ParseError, ReadBound,
    RoadmapFault, RoadmapUnreadable, ValidateInput,
};
use wayloop_schemas::value::{AdrNumber, MilestoneId, ProjectPath};

use crate::refusal::{beyond_bound, fault};
use crate::yaml;

mod base;
// Only the test support runs git from outside this module, so the re-export follows its gate.
/// Git in a folder, for the location of the ledger (`crate::ledger::root`).
pub(crate) use base::git;
#[cfg(any(test, feature = "test-support"))]
pub(crate) use base::without_local_git;
pub use base::{BaseError, base};

/// A file or a folder of the project that the environment did not let the runtime read, with
/// the error of the platform: an error of the environment (exit code 3).
#[derive(Debug)]
pub struct ReadError {
    path: PathBuf,
    error: io::Error,
}

impl ReadError {
    fn new(path: &Path, error: io::Error) -> Self {
        Self {
            path: path.to_path_buf(),
            error,
        }
    }

    /// The path that could not be read, as the platform spells it.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The error of the platform.
    #[must_use]
    pub fn error(&self) -> &io::Error {
        &self.error
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.error)
    }
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

/// Why the files of a set were not loaded.
#[derive(Debug)]
pub enum LoadError {
    /// A file, a folder or the root could not be read: an error of the environment.
    Read(ReadError),
    /// The core refused the set, or the file at `path` once its links are resolved: outside
    /// the root, or not an artifact file by its extension.
    Refused {
        /// The file refused; `None` when the whole set is (too many files).
        path: Option<ProjectPath>,
        /// Why.
        refused: Refused,
    },
    /// The statuses of the base, a git reference, could not be read: an error of the
    /// environment.
    Base(BaseError),
}

impl From<BaseError> for LoadError {
    fn from(error: BaseError) -> Self {
        LoadError::Base(error)
    }
}

impl From<ReadError> for LoadError {
    fn from(error: ReadError) -> Self {
        LoadError::Read(error)
    }
}

/// What discovery found in a project: its stored artifacts and the folders that hold them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovery {
    /// The stored artifacts, sorted by the core.
    pub files: Vec<StoredFile>,
    /// The folders of the locations that exist, in the order of the locations; the core warns
    /// when there is none (SPEC-0001 R26).
    pub locations: Vec<ArtifactFolder>,
}

/// The stored artifacts of the project at `root`, sorted by the core, and the folders of the
/// locations that exist.
///
/// # Errors
///
/// [`LoadError::Read`] when a folder of a location exists but cannot be listed;
/// [`LoadError::Refused`] when the project holds more than
/// [`MAX_FILES`](locations::MAX_FILES) artifacts, of which at most [`MAX_LISTED`] are listed.
pub fn discover(root: &Path) -> Result<Discovery, LoadError> {
    let mut found = Vec::new();
    let mut folders = Vec::new();
    for location in &LOCATIONS {
        let folder = location.folder();
        // A folder reached through a link is not a location of the project.
        if is_real(root, folder.path(), fs::Metadata::is_dir)? {
            folders.push(folder);
            list(
                root,
                folder.path(),
                location.depth(),
                locations::is_stored,
                &mut found,
            )?;
        }
    }
    let files = locations::discovered(found).map_err(refused_set)?;
    Ok(Discovery {
        files,
        locations: folders,
    })
}

/// The canonical input of `validate` for the project at `root`: its stored artifacts, loaded,
/// and the folders of the locations that exist, which the core checks (SPEC-0001 R26).
///
/// # Errors
///
/// As [`discover`] and [`project_input`].
pub fn discovered_input(root: &Path) -> Result<ValidateInput, LoadError> {
    let found = discover(root)?;
    Ok(ValidateInput {
        locations: Some(found.locations),
        ..project_input(root, found.files)?
    })
}

/// The canonical input of `validate` for `files` of the project at `root`, the files given,
/// discovered or named: the files, loaded as by `load`, and the numbers of the ADRs of the
/// project, as by [`adrs`], so that the citations of ADRs are checked however the files were
/// chosen (#344, decided by the maintainer on 2026-11-25).
///
/// # Errors
///
/// [`LoadError::Refused`] for the first file that, once its links are resolved, is outside
/// the root or has another extension than its path; [`LoadError::Read`] for the root or the
/// first file that cannot be read or is not a regular file; and as [`adrs`].
pub fn project_input(root: &Path, files: Vec<StoredFile>) -> Result<ValidateInput, LoadError> {
    let adrs = adrs(root)?;
    let (milestones, roadmap_unreadable) = roadmap(root).members();
    Ok(ValidateInput {
        adrs,
        milestones,
        roadmap_unreadable,
        ..load(root, files)?
    })
}

/// What the roadmap file of a project gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Roadmap {
    /// [`ROADMAP_FILE`] does not exist, nor does a folder above it.
    Absent,
    /// The identifiers of its milestones, in the order of the file.
    Milestones(Vec<MilestoneId>),
    /// It exists but was not read, and why.
    Unreadable(RoadmapUnreadable),
}

impl Roadmap {
    /// The members `milestones` and `roadmap_unreadable` of the input of `validate`; at most
    /// one is given.
    #[must_use]
    pub fn members(self) -> (Option<Vec<MilestoneId>>, Option<RoadmapUnreadable>) {
        match self {
            Roadmap::Absent => (None, None),
            Roadmap::Milestones(milestones) => (Some(milestones), None),
            Roadmap::Unreadable(unreadable) => (None, Some(unreadable)),
        }
    }
}

/// The roadmap file of the project at `root`, whose milestones the core reads from its document
/// ([`locations::roadmap_milestones`]; #229, decided by the maintainer on 2026-11-29). It is read
/// alone, not counted in the bound of the set: at most [`MAX_FILE_BYTES`], parsed into at most
/// [`MAX_DOCUMENT_BYTES`] counted bytes, as one YAML document whose root is a mapping.
///
/// A file that exists but is not read is never an error: it is [`Roadmap::Unreadable`], with
/// the fault [`RoadmapFault::Link`] when it, or a folder above it, is a symbolic link,
/// [`RoadmapFault::NotAFile`] when something else is in their place,
/// [`RoadmapFault::Read`] with the error of the platform when it cannot be read,
/// [`RoadmapFault::Length`] with the message of the bound, and no line, when it is larger than
/// its bound or its document would take more than its counted bytes (#416, decided by the
/// maintainer on 2026-11-30), and [`RoadmapFault::Syntax`] with the line and the message of the
/// fault when it is not UTF-8, is not valid YAML, is empty, holds several documents or has a
/// root that is not a mapping.
#[must_use]
pub fn roadmap(root: &Path) -> Roadmap {
    let unreadable = |fault, line, message| {
        Roadmap::Unreadable(RoadmapUnreadable {
            fault,
            line,
            message,
        })
    };
    let failed = |error: &io::Error| unreadable(RoadmapFault::Read, None, Some(error.to_string()));
    match reach(root, ROADMAP_FILE, fs::Metadata::is_file) {
        Ok(Reach::Real) => {}
        Ok(Reach::Missing) => return Roadmap::Absent,
        Ok(Reach::Link) => return unreadable(RoadmapFault::Link, None, None),
        Ok(Reach::Other) => return unreadable(RoadmapFault::NotAFile, None, None),
        Err(error) => return failed(error.error()),
    }
    let content = match read(
        &root.join(ROADMAP_FILE),
        &Budget::new(MAX_FILE_BYTES),
        FinalLink::Refuse,
    ) {
        Ok(content) => content,
        Err(error) => return failed(&error),
    };
    match text(content).and_then(|text| yaml::parse(&text, MAX_DOCUMENT_BYTES)) {
        Ok(parsed) => Roadmap::Milestones(locations::roadmap_milestones(&parsed.document)),
        // A bound of size is a length, which has no line (SPEC-0001 R28).
        Err(fault) if fault.bound.is_some() => {
            unreadable(RoadmapFault::Length, None, Some(fault.message))
        }
        Err(fault) => unreadable(RoadmapFault::Syntax, Some(fault.line), Some(fault.message)),
    }
}

/// The numbers of the ADRs of the project at `root`, which the core reads from the names of
/// the files in [`ADR_FOLDER`] ([`locations::adr_numbers`]; SPEC-0001 Q5, #344); `None` when
/// that folder does not exist, is not a folder or is reached through a link, as a location.
/// Below it, a link, a special file and a name that is not UTF-8 are skipped; a folder with no
/// file of an ADR gives no number.
///
/// # Errors
///
/// [`LoadError::Read`] when the folder, or a parent of it, exists but cannot be read;
/// [`LoadError::Refused`] when it holds more than [`MAX_FILES`](locations::MAX_FILES) ADRs,
/// of which at most [`MAX_LISTED`] are listed.
pub fn adrs(root: &Path) -> Result<Option<Vec<AdrNumber>>, LoadError> {
    if !is_real(root, ADR_FOLDER, fs::Metadata::is_dir)? {
        return Ok(None);
    }
    let mut found = Vec::new();
    list(root, ADR_FOLDER, ADR_DEPTH, locations::is_adr, &mut found)?;
    let numbers = locations::adr_numbers(found).map_err(refused_set)?;
    Ok(Some(numbers))
}

/// The refusal of a whole set, at no path.
fn refused_set(refused: Refused) -> LoadError {
    LoadError::Refused {
        path: None,
        refused,
    }
}

/// What is at a path below the root, reached segment by segment without following a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// Every segment is what it must be.
    Real,
    /// A segment does not exist.
    Missing,
    /// A segment is a symbolic link.
    Link,
    /// A segment is something else: not a folder above the last, or not what the last must be.
    Other,
}

/// What `path`, below `root` with `/` separators, is: [`Reach::Real`] when every segment exists
/// and is not a symbolic link, every segment but the last is a folder, and `is` accepts the
/// last, for example [`fs::Metadata::is_dir`] for a folder or [`fs::Metadata::is_file`] for a
/// regular file; otherwise the first segment that is not.
pub(crate) fn reach(
    root: &Path,
    path: &str,
    is: fn(&fs::Metadata) -> bool,
) -> Result<Reach, ReadError> {
    let mut at = root.to_path_buf();
    let mut segments = path.split('/').peekable();
    while let Some(segment) = segments.next() {
        at.push(segment);
        let expected = if segments.peek().is_some() {
            fs::Metadata::is_dir
        } else {
            is
        };
        match fs::symlink_metadata(&at) {
            // The metadata of a link is that of the link, not of its target.
            Ok(meta) if meta.file_type().is_symlink() => return Ok(Reach::Link),
            Ok(meta) if !expected(&meta) => return Ok(Reach::Other),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Reach::Missing),
            Err(error) => return Err(ReadError::new(&at, error)),
        }
    }
    Ok(Reach::Real)
}

/// Whether `path`, below `root`, is reached without a link and is what `is` accepts
/// ([`reach`]); anything else in its place makes it absent.
fn is_real(root: &Path, path: &str, is: fn(&fs::Metadata) -> bool) -> Result<bool, ReadError> {
    Ok(reach(root, path, is)? == Reach::Real)
}

/// Adds to `found` the paths of the regular files below `folder`, a folder reached without a
/// link, `depth` levels down at most, that `keep` accepts, until `found` holds [`MAX_LISTED`]
/// paths: the listing stops there, and the core refuses the set. A folder inside it is entered
/// when the listing says it is a folder, which a symbolic link is not.
pub(crate) fn list(
    root: &Path,
    folder: &str,
    depth: usize,
    keep: fn(&str) -> bool,
    found: &mut Vec<String>,
) -> Result<(), ReadError> {
    let path = root.join(folder);
    let entries = fs::read_dir(&path).map_err(|e| ReadError::new(&path, e))?;
    for entry in entries {
        if found.len() >= MAX_LISTED {
            break;
        }
        let entry = entry.map_err(|e| ReadError::new(&path, e))?;
        let kind = entry
            .file_type()
            .map_err(|e| ReadError::new(&entry.path(), e))?;
        // A name that is not UTF-8 cannot be a path of the project: skipped, as a link is.
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let below = format!("{folder}/{name}");
        if kind.is_dir() && depth > 1 {
            list(root, &below, depth - 1, keep, found)?;
        } else if kind.is_file() && keep(&below) {
            found.push(below);
        }
    }
    Ok(())
}

/// The segments of `path`, a path a person named, as the platform splits it: `.` for the
/// current folder, `..` for the parent, an empty segment for the root and the prefix of a
/// drive as written, for [`locations::given`], which refuses what leaves the project.
#[must_use]
pub fn segments(path: &Path) -> Vec<String> {
    path.components()
        .map(|component| match component {
            Component::Prefix(prefix) => prefix.as_os_str().to_string_lossy().into_owned(),
            Component::RootDir => String::new(),
            Component::CurDir => ".".to_owned(),
            Component::ParentDir => "..".to_owned(),
            Component::Normal(name) => name.to_string_lossy().into_owned(),
        })
        .collect()
}

/// The canonical input of `validate` for `files` of the project at `root`, one entry per file
/// in the order given, within [`MAX_PROJECT_BYTES`].
///
/// # Errors
///
/// [`LoadError::Refused`] for the first file that, once its links are resolved, is outside
/// the root or has another extension than its path; [`LoadError::Read`] for the root or the
/// first file that cannot be read or is not a regular file.
pub(crate) fn load(root: &Path, files: Vec<StoredFile>) -> Result<ValidateInput, LoadError> {
    load_within(root, files, MAX_PROJECT_BYTES)
}

/// [`load`] with `budget` counted bytes for the whole set.
pub(crate) fn load_within(
    root: &Path,
    files: Vec<StoredFile>,
    budget: usize,
) -> Result<ValidateInput, LoadError> {
    let real_root = fs::canonicalize(root).map_err(|e| ReadError::new(root, e))?;
    let mut budget = Budget::new(budget);
    let mut documents = Vec::with_capacity(files.len());
    for file in files {
        let path = root.join(file.path.as_str());
        let resolved = fs::canonicalize(&path).map_err(|e| ReadError::new(&path, e))?;
        let refused = if !resolved.starts_with(&real_root) {
            Some(Refused::OutsideTheProject)
        } else if locations::stored_by_extension(&resolved.to_string_lossy()) != Some(file.stored) {
            Some(Refused::NotAnArtifactFile)
        } else {
            None
        };
        if let Some(refused) = refused {
            return Err(LoadError::Refused {
                path: Some(file.path),
                refused,
            });
        }
        let content =
            read(&resolved, &budget, FinalLink::Refuse).map_err(|e| ReadError::new(&path, e))?;
        documents.push(budget.entry(file, content));
    }
    Ok(ValidateInput {
        documents,
        base: None,
        policy: None,
        adrs: None,
        milestones: None,
        roadmap_unreadable: None,
        language: None,
        locations: None,
    })
}

/// What was read of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Content {
    /// All of it.
    Bytes(Vec<u8>),
    /// More than [`MAX_FILE_BYTES`]: not kept.
    TooLarge,
    /// More than the bytes left of a set of this many counted bytes: not kept.
    BeyondTheSet(usize),
}

impl Content {
    /// The bytes kept.
    fn bytes(&self) -> usize {
        match self {
            Content::Bytes(bytes) => bytes.len(),
            Content::TooLarge | Content::BeyondTheSet(_) => 0,
        }
    }
}

/// The counted bytes of one set, read from the working tree or from git: the bytes kept of each
/// file and of each document built, within a total (see [`locations::VALUE_COST_BYTES`]). Once
/// a file is refused for the total, every later file is refused for it too, so that the files
/// not loaded for the set are the last ones, counted together by the core (#416).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Budget {
    total: usize,
    used: usize,
    /// Whether a file was refused for the total.
    spent: bool,
}

impl Budget {
    /// A budget of `total` counted bytes, none used.
    pub(crate) const fn new(total: usize) -> Self {
        Self {
            total,
            used: 0,
            spent: false,
        }
    }

    /// The content every file is refused as once a file was refused for the total; `None`
    /// before.
    const fn spent(&self) -> Option<Content> {
        if self.spent {
            Some(Content::BeyondTheSet(self.total))
        } else {
            None
        }
    }

    /// The counted bytes left.
    pub(crate) const fn room(&self) -> usize {
        self.total.saturating_sub(self.used)
    }

    /// The content that a file of `size` bytes is refused as, before it is read: beyond the set
    /// once a file was refused for it, larger than [`MAX_FILE_BYTES`], or than the bytes left;
    /// `None` when it may be kept.
    pub(crate) const fn refusal(&self, size: usize) -> Option<Content> {
        if self.spent {
            self.spent()
        } else if size > MAX_FILE_BYTES {
            Some(Content::TooLarge)
        } else if size > self.room() {
            Some(Content::BeyondTheSet(self.total))
        } else {
            None
        }
    }

    /// The entry of `file` with its `content`, whose document may take the bytes left (and at
    /// most [`MAX_DOCUMENT_BYTES`]); the bytes kept and the bytes of the document are counted,
    /// and an entry refused for the set spends the budget.
    pub(crate) fn entry(&mut self, file: StoredFile, content: Content) -> DocumentEntry {
        self.used = self.used.saturating_add(content.bytes());
        let (entry, built) = entry(file, content, self.room());
        self.used = self.used.saturating_add(built);
        let bound = entry.error.as_ref().and_then(|error| error.bound);
        self.spent |= bound == Some(ReadBound::Set);
        entry
    }
}

/// The content of the regular file at `path`, reading at most one byte beyond the smaller of
/// [`MAX_FILE_BYTES`] and the bytes left of `budget`, and nothing once `budget` is spent; a path
/// that is not a regular file is refused before any byte is read, and with
/// [`FinalLink::Refuse`] a path whose last component is a symbolic link is not followed on Unix
/// ([`open_regular`](crate::regular::open_regular)): a path of the project is one already
/// checked to be no link, and a file of a person (the user file of the configuration) is read
/// with [`FinalLink::Follow`].
pub(crate) fn read(path: &Path, budget: &Budget, link: FinalLink) -> io::Result<Content> {
    let mut file = crate::regular::open_regular(path, link)?;
    if let Some(refused) = budget.spent() {
        return Ok(refused);
    }
    let limit = MAX_FILE_BYTES.min(budget.room());
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 8192];
    while bytes.len() <= limit {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(chunk.get(..n).unwrap_or_default());
    }
    Ok(budget.refusal(bytes.len()).unwrap_or(Content::Bytes(bytes)))
}

/// The entry of `file` with its `content`, whose document may take `room` counted bytes (and
/// at most [`MAX_DOCUMENT_BYTES`]); and the counted bytes the document took.
pub(crate) fn entry(file: StoredFile, content: Content, room: usize) -> (DocumentEntry, usize) {
    let origin = Some(Origin {
        file: Some(file.path),
        issue: None,
        milestone: None,
    });
    // Unreadable until it is read; every other format replaces it.
    let empty = DocumentEntry {
        origin,
        format: EntryFormat::Unreadable,
        document: None,
        lines: None,
        text: None,
        error: None,
        input_kind: None,
    };
    let text = match text(content) {
        Ok(text) => text,
        Err(error) => return (unreadable(empty, error), 0),
    };
    match file.stored {
        Stored::Markdown => {
            let entry = DocumentEntry {
                format: EntryFormat::Markdown,
                text: Some(text),
                ..empty
            };
            (entry, 0)
        }
        Stored::Yaml => match yaml::parse(&text, room.min(MAX_DOCUMENT_BYTES)) {
            Ok(parsed) => {
                let entry = DocumentEntry {
                    format: EntryFormat::Document,
                    document: Some(FreeDocument(parsed.document)),
                    lines: Some(parsed.lines),
                    ..empty
                };
                (entry, parsed.bytes)
            }
            // A document beyond the bytes left of the set, when they are fewer than those of
            // a document, passed the bound of the set (#416).
            Err(mut error) => {
                if error.bound == Some(ReadBound::Document) && room < MAX_DOCUMENT_BYTES {
                    error.bound = Some(ReadBound::Set);
                }
                (unreadable(empty, error), 0)
            }
        },
    }
}

/// `entry`, an unreadable file, with what was wrong.
fn unreadable(entry: DocumentEntry, error: ParseError) -> DocumentEntry {
    DocumentEntry {
        error: Some(error),
        ..entry
    }
}

/// The text of `content`; a refusal at line 1 when it is beyond the bound of a file or of its
/// set, or when it is not UTF-8, at the line of the first byte that is not.
pub(crate) fn text(content: Content) -> Result<String, ParseError> {
    let bytes = match content {
        Content::Bytes(bytes) => bytes,
        Content::TooLarge => {
            let message =
                format!("the file is larger than {MAX_FILE_BYTES} bytes and was not loaded");
            return Err(beyond_bound(1, message, ReadBound::File));
        }
        Content::BeyondTheSet(budget) => {
            let message = format!(
                "the files of the set take more than {budget} counted bytes, an estimate of \
                 their memory; this one was not loaded"
            );
            return Err(beyond_bound(1, message, ReadBound::Set));
        }
    };
    String::from_utf8(bytes).map_err(|e| {
        let valid = e.utf8_error().valid_up_to();
        let before = e.as_bytes().get(..valid).unwrap_or_default();
        // The line of the first byte that is not UTF-8: one more than the line breaks before it.
        let at = before.split(|b| *b == b'\n').count();
        fault(at, "the file is not UTF-8 text")
    })
}

#[cfg(test)]
mod tests;
