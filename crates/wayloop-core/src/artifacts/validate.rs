//! Validation of a set of artifacts and inputs (SPEC-0001; plan, Entry point and validation
//! function).
//!
//! [`validate`] is a pure, total function: it never panics, never stops at the first error, and
//! gives the same [`Validation`] for the same input. It is reached only through the entry point of
//! the crate (ADR 0028). Errors come in the order of the documents, then of the stages (kind,
//! version and schema; identifier; links; parts; titles; areas; branch types; commit scopes;
//! names and links of inputs), then within a stage in the order of the schema pass: the members
//! of an object in the byte order of their keys, absent members after present ones. Each error
//! of a document carries the index of the document. A check this version does not run is listed
//! in [`Validation::not_done`], never skipped silently.
//!
//! A document the interpreter has accepted, migrated to the current version of its type, is
//! read into its contract type (ADR 0030 G1); a failure there is a defect of the engine.

use core::cell::OnceCell;
use core::num::NonZeroU32;
use std::borrow::Cow;
use std::collections::BTreeSet;

use serde_json::{Map, Value};
use wayloop_schemas::artifact::ArtifactKind;
use wayloop_schemas::config::PolicySection;
use wayloop_schemas::contract::VALIDATE;
use wayloop_schemas::contract::rules::{ID, KIND, STATUS};
use wayloop_schemas::validate::{
    ArtifactFolder, DocumentSummary, InputKind, Origin, Policy, ReadBound, RoadmapFault,
    RoadmapUnreadable, ValidateData, Waiver,
};
use wayloop_schemas::value::{Line, ProjectPath};
use wayloop_schemas::{
    DefaultApplied, Diagnostics, ErrorReport, KeptErrors, NotDone, NotDoneReason, Outcome,
};

use super::identifiers::{self, Indexed};
use super::input::{self, Body, Entry, Input, Place};
use super::kinds::{self, Checked, Kind, Loaded};
use super::locations::MAX_PROJECT_BYTES;
use super::naming::{self, Named, Pointers};
use super::policy_names::PolicySource;
use super::titles::{self, Titled};
use super::{checks, codes, markdown};
use super::{links, parts, policy_names, statuses};
use crate::command;
use crate::config::{Effective, Places};
use crate::naming::Names;
use crate::naming::commit::HeaderNames;
use crate::schema::Scope;
use crate::schema::closest::closest;
use crate::{Check, Error, Pointer, Reason};

/// What validating a set gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Validation {
    /// One summary per document, in the order of the input.
    pub(crate) documents: Vec<DocumentSummary>,
    /// Every error found, in one pass, except the errors of a schema found beyond the cap of a
    /// report, which are only counted in `omitted`.
    pub(crate) errors: Vec<Error>,
    /// The errors of the schemas found beyond the cap of a report and never built (#423): a
    /// document refused with that many errors fills the report by itself, so they are counted
    /// after every error listed.
    pub(crate) omitted: u64,
    /// Warnings: the set is not refused for them.
    pub(crate) warnings: Vec<Error>,
    /// The checks not run, each once, in the order of their identifiers.
    pub(crate) not_done: Vec<NotDone>,
    /// The checks run.
    pub(crate) checks: Vec<Check>,
    /// The checks waived by a label on one document, in the order of the documents (#160,
    /// decided by the maintainer on 2026-11-28).
    pub(crate) waivers: Vec<Waiver>,
    /// The defaults applied to the documents, each with the index of its document, in the order
    /// of the documents, then in the byte order of their pointers.
    pub(crate) defaults_applied: Vec<DefaultApplied>,
    /// Failures of the engine itself, with the reason `internal`; when there is one, the
    /// result is a failure, whatever the errors.
    pub(crate) failures: Vec<Error>,
}

/// Validates `input` with the types `kinds`, loading their schemas first.
pub(crate) fn validate(input: &Input, kinds: &[Kind]) -> Validation {
    match kinds::load_all(kinds) {
        Ok(loaded) => validate_with(input, &loaded),
        Err(failure) => Validation {
            failures: vec![*failure],
            ..Validation::default()
        },
    }
}

/// Validates `input` with the types `kinds`.
pub(crate) fn validate_with(input: &Input, kinds: &[Loaded]) -> Validation {
    let mut run = vec![
        checks::MARKDOWN,
        checks::DOCUMENT_KIND,
        checks::SCHEMA_VERSION,
    ];
    run.extend(kinds.iter().map(|k| kinds::schema_check(k.id)));
    run.extend([
        checks::IDENTIFIER_FORMAT,
        checks::IDENTIFIER_DUPLICATE,
        checks::IDENTIFIER_LOCATION,
        checks::LINKS,
        checks::PARTS,
    ]);
    // The statuses run only against a base (R13, R19), in the order of the stages of the plan.
    if input.base.is_some() {
        run.push(checks::STATUSES);
    }
    run.extend([
        checks::TITLE_FORMAT,
        checks::TITLE_DUPLICATE,
        checks::AREAS,
        checks::BRANCH_TYPES,
        checks::COMMIT_SCOPES,
        checks::BRANCH_NAME,
        checks::COMMIT_HEADER,
        checks::PULL_REQUEST_LINK,
    ]);
    let mut validation = Validation {
        checks: run,
        ..Validation::default()
    };
    // Every check of SPEC-0001 is built; a check is not done only when its input is absent.
    let mut not_done: BTreeSet<NotDone> = BTreeSet::new();
    // Stage 1: each living specification sent as Markdown is normalised into its document
    // model, so that every later stage, the identifiers included, reads it with its lines.
    let (entries, normalisations): (Vec<Cow<'_, Entry>>, Vec<markdown::Normalised>) =
        input.documents.iter().map(normalised).unzip();
    // The index of the identifier stage: every artifact of a known kind whose `id` raised no
    // error, whatever its other errors, so that duplicates are found in the same pass (ADR 0009
    // C3).
    let mut index = Vec::new();
    // The index of the title stage, built in the same way (R7, R8).
    let mut titled: Vec<Titled<'_>> = Vec::new();
    // The index of the naming stage: the pull requests and the commits (R11).
    let mut named: Vec<Named<'_>> = Vec::new();
    let pointers = Pointers::new();
    let mut beyond_set = BeyondSet::of(&input.documents);
    let id = identifiers::id_pointer();
    let watched = watched(&id, &pointers);
    // The position counts in u64, the type of `document`, so it needs no conversion.
    for ((document, entry), mut normalisation) in (0_u64..).zip(&entries).zip(normalisations) {
        let first = validation.errors.len();
        let first_default = validation.defaults_applied.len();
        validation.errors.append(&mut normalisation.errors);
        validation
            .defaults_applied
            .append(&mut normalisation.defaults_applied);
        let ((summary, read), schema_refused) = check_document(
            entry,
            kinds,
            &mut validation,
            &mut beyond_set,
            &normalisation,
            &watched,
        );
        let found = validation.errors.get_mut(first..).unwrap_or_default();
        let id_refused = naming::refused(&id, found, &schema_refused);
        let title_refused = naming::refused(pointers.title(), found, &schema_refused);
        // One rule for the links (decided by the maintainer on 2026-11-25): a document with an
        // error of its own, of the schema or of the normalisation of its Markdown, is not
        // checked for links, and stays a target.
        let clean = found.is_empty();
        for error in found {
            *error = error.clone().with_document(document);
        }
        locate_defaults(&mut validation.defaults_applied, first_default, document);
        if let (Some(kind), Some(carried), false) = (summary.kind, &summary.id, id_refused) {
            index.push(Indexed {
                document,
                kind,
                id: carried.clone(),
                entry,
                read,
                clean,
                offered: OnceCell::new(),
            });
        }
        if !title_refused {
            titled.extend(titles::titled(document, entry, &summary));
        }
        let own = validation.errors.get(first..).unwrap_or_default();
        named.extend(naming::named(
            document,
            entry,
            &summary,
            own,
            &schema_refused,
            &pointers,
        ));
        validation.documents.push(summary);
    }
    across(
        &index,
        &titled,
        &named,
        &pointers,
        input,
        &mut validation,
        &mut not_done,
    );
    validation.not_done = not_done.into_iter().collect();
    validation
}

/// The pointers whose refusal the later stages read, `id` and the members of `pointers`: the
/// schema check watches them, so that an error only counted beyond the cap of a report decides
/// as a listed one (#423).
fn watched(id: &Pointer, pointers: &Pointers) -> Vec<Pointer> {
    core::iter::once(id)
        .chain(pointers.read())
        .cloned()
        .collect()
}

/// Checks `entry` as [`check_entry`], within the members its `normalisation` withheld and the
/// pointers `watched`, and adds the errors it found, normalised, to `validation`; gives its
/// summary and the watched pointers its schema refused, by an error listed or only counted
/// beyond the cap of a report (#423).
fn check_document<'w>(
    entry: &Entry,
    kinds: &[Loaded],
    validation: &mut Validation,
    beyond_set: &mut BeyondSet,
    normalisation: &markdown::Normalised,
    watched: &'w [Pointer],
) -> (Summarised, Vec<&'w Pointer>) {
    let checked_from = validation.errors.len();
    let scope = Scope {
        withheld: &normalisation.withheld,
        watched,
        ..Scope::default()
    };
    let (summarised, watched_refused) = check_entry(entry, kinds, validation, beyond_set, &scope);
    let checked = validation.errors.split_off(checked_from);
    validation
        .errors
        .extend(schema_errors(checked, entry, normalisation));
    let schema_refused = watched_refused.map_or_else(Vec::new, |watched_refused| {
        watched
            .iter()
            .zip(watched_refused)
            .filter_map(|(pointer, refused)| refused.then_some(pointer))
            .collect()
    });
    (summarised, schema_refused)
}

/// Marks the defaults applied from `first` with their `document`, sorted by pointer.
fn locate_defaults(defaults: &mut Vec<DefaultApplied>, first: usize, document: u64) {
    let mut own: Vec<DefaultApplied> = defaults
        .split_off(first)
        .into_iter()
        .map(|d| d.with_document(document))
        .collect();
    own.sort_by(|a, b| a.pointer().cmp(b.pointer()));
    defaults.extend(own);
}

/// The errors of the schema `checked` of `entry`, normalised as `normalisation` says: an error of
/// a specification read from Markdown names its place there (#416). An error at a member the
/// normalisation withheld is not reported twice: the schema check leaves it out (#423).
fn schema_errors(
    checked: Vec<Error>,
    entry: &Entry,
    normalisation: &markdown::Normalised,
) -> Vec<Error> {
    let from_markdown = normalisation
        .markdown
        .then(|| entry.body.document())
        .flatten();
    checked
        .into_iter()
        .map(|e| match from_markdown {
            Some(document) => markdown::told(e, document),
            None => e,
        })
        .collect()
}

/// The stages across the set, on the artifacts of `index`, the titles of `titled` and the
/// inputs of `named`, whose members are at `pointers`: the identifiers (stage 3), the links
/// (stage 4), the parts (stage 5), the statuses when `base` is given (stage 6), the titles
/// (stage 7), the areas, the branch types and the commit scopes, the names of pull requests
/// and commits with the links of pull requests, the citations of ADRs when `adrs` is given,
/// then the locations when `locations` is given, then the roadmap file when `roadmap_unreadable`
/// reports it; a check whose input is absent is added to `not_done`.
fn across(
    index: &[Indexed<'_>],
    titled: &[Titled<'_>],
    named: &[Named<'_>],
    pointers: &Pointers,
    input: &Input,
    validation: &mut Validation,
    not_done: &mut BTreeSet<NotDone>,
) {
    let carriers = identifiers::carriers(index);
    let issues = identifiers::issues(index);
    let duplicates = identifiers::duplicates(index, &carriers);
    let warnings = identifiers::locations(index);
    let linked = links::check(index, &carriers, &input.milestones);
    let parted = parts::check(index, &carriers);
    validation.errors.extend(duplicates);
    validation.errors.extend(linked.errors);
    validation.errors.extend(parted);
    match &input.base {
        Some(base) => validation.errors.extend(statuses::errors(index, base)),
        None => {
            not_done.insert(NotDone::new(checks::STATUSES, NotDoneReason::InputAbsent));
        }
    }
    let (policy, source) = policy(input, index, validation);
    validation
        .errors
        .extend(titles::errors(titled, &policy.types));
    // Each list of the policy is indexed once and shared by every stage that reads it.
    let lists = HeaderNames {
        types: Names::new(&policy.types),
        scopes: Names::new(&policy.scopes),
    };
    let areas = Names::new(&policy.areas);
    for (rule, names) in [
        (&policy_names::AREA_RULE, &areas),
        (&policy_names::BRANCH_TYPE_RULE, &lists.types),
        (&policy_names::COMMIT_SCOPE_RULE, &lists.scopes),
    ] {
        let found = policy_names::errors(index, rule, names, source);
        validation.errors.extend(found);
    }
    validation
        .errors
        .extend(naming::errors(named, &lists, pointers, &issues));
    validation.waivers = naming::waivers(named);
    // By document, then by stage: the stable sort keeps the order of the stages within each
    // document (plan of SPEC-0001, Entry point and validation function).
    validation.errors.sort_by_key(Error::document);
    validation.warnings.extend(warnings);
    validation.warnings.extend(linked.warnings);
    match &input.adrs {
        Some(adrs) => {
            validation.checks.push(checks::ADR_CITATIONS);
            validation.warnings.extend(links::citations(index, adrs));
        }
        None => {
            not_done.insert(NotDone::new(
                checks::ADR_CITATIONS,
                NotDoneReason::InputAbsent,
            ));
        }
    }
    match &input.locations {
        Some(folders) => {
            validation.checks.push(checks::ARTIFACT_LOCATIONS);
            if folders.is_empty() {
                validation.warnings.push(no_location());
            }
        }
        None => {
            not_done.insert(NotDone::new(
                checks::ARTIFACT_LOCATIONS,
                NotDoneReason::InputAbsent,
            ));
        }
    }
    if let Some(unreadable) = &input.roadmap_unreadable {
        // An empty list of milestones resolves nothing more than the set, as an absent one.
        let resolve = !input.milestones.is_empty();
        validation
            .warnings
            .push(roadmap_unreadable(unreadable, resolve));
    }
}

/// The one policy the checks read (R21; Project policy, Source of the policy): the policy of
/// `input`; or else the policy of the project, with the default of each list it does not give;
/// or else the default policy, whole. A default is reported in `validation` when a check reads
/// the policy, that is when the set holds an epic, a task, a pull request or a commit (R7, R11),
/// or a living specification of `index`, which passed its schema (#540, decided by the
/// maintainer on 2026-12-28). It is not a default of a document, so it comes before the
/// defaults of the documents: the default lists of a project policy in the place of the whole
/// default, `scopes` before `types`. The policy comes with its source, which the messages of
/// an empty list name.
fn policy<'i>(
    input: &'i Input,
    index: &[Indexed<'_>],
    validation: &mut Validation,
) -> (Cow<'i, Policy>, PolicySource) {
    if let Some(given) = &input.policy {
        return (Cow::Borrowed(given), PolicySource::Input);
    }
    let documents = &validation.documents;
    let read = titles::reads_policy(documents)
        || naming::reads_policy(documents)
        || policy_names::reads_policy(index);
    if let Some(project) = &input.project {
        if read {
            let defaults = project.defaults.iter().cloned();
            validation.defaults_applied.splice(0..0, defaults);
        }
        return (Cow::Borrowed(&project.policy), PolicySource::Project);
    }
    if read {
        match crate::policy::applied() {
            Ok(default) => validation.defaults_applied.insert(0, default),
            Err(failure) => validation.failures.push(*failure),
        }
    }
    (
        Cow::Owned(crate::policy::default_policy()),
        PolicySource::Default,
    )
}

/// The warning of a project where no folder of a location exists, at the empty `locations`.
fn no_location() -> Error {
    let folders: Vec<&str> = ArtifactFolder::ALL.iter().map(|f| f.path()).collect();
    let message = format!(
        "No folder of stored artifacts exists in the project ({}); the command may not have \
         run at the root of the project.",
        folders.join(", ")
    );
    let pointer = Pointer::root().join("locations");
    Error::new(
        codes::ARTIFACT_LOCATION_MISSING,
        message,
        pointer,
        Reason::Missing,
    )
}

/// The warning of a roadmap file the caller did not read, at the member that reports it, with
/// the file and the line of the fault (SPEC-0001 R28; #229, decided by the maintainer on
/// 2026-11-29). It has no `fix`: no value written at the member reads the file. The message of
/// the input is quoted within [`QUOTED_CHARS`](super::locations::QUOTED_CHARS). Unless
/// `resolve`, no milestones are given beside it, and the message says that links to milestones
/// resolve against the set only; milestones given beside it still resolve (SPEC-0001 R27).
fn roadmap_unreadable(unreadable: &RoadmapUnreadable, resolve: bool) -> Error {
    let file = super::locations::ROADMAP_FILE;
    let (what, reason) = match unreadable.fault {
        RoadmapFault::Syntax => (" is not a YAML document the engine reads", Reason::Syntax),
        RoadmapFault::Length => (
            " is beyond a bound of size and was not loaded",
            Reason::Length,
        ),
        RoadmapFault::Link => (
            ", or a folder above it, is a symbolic link, which is not followed",
            Reason::State,
        ),
        RoadmapFault::NotAFile => (
            ", or a folder above it, is not a regular file or a folder",
            Reason::State,
        ),
        RoadmapFault::Read => (" could not be read", Reason::State),
    };
    let said = unreadable
        .message
        .as_deref()
        .map(|message| format!(": {}", super::locations::quoted(message)))
        .unwrap_or_default();
    let links = if resolve {
        "Links to milestones resolve against the artifacts of the set and the milestones given."
    } else {
        "Links to its milestones resolve against the artifacts of the set only."
    };
    let message = format!("The roadmap file `{file}`{what}{said}. {links}");
    let pointer = Pointer::root().join(RoadmapUnreadable::MEMBER);
    Error::new(codes::ROADMAP_UNREADABLE, message, pointer, reason).with_location(
        crate::Source::File {
            file: ProjectPath::new(file),
            line: unreadable.line,
        },
    )
}

/// The failure of the engine when the type `id`, an artifact type or an input kind named by
/// `what`, has no schema loaded: every type of SPEC-0001 has its schema built (`kinds::built`),
/// so one without is a defect of the engine, never a check left out (decided by the maintainer
/// on 2026-11-25).
fn no_schema(what: &str, id: &str) -> Error {
    let check = kinds::schema_check(id);
    Error::internal(format!(
        "The {what} {id} has no schema loaded, so the check {} cannot run.",
        check.id()
    ))
}

/// The files of the set not loaded because the files read before them took the bound of the
/// set: how many, and whether their one error is reported already (#416). The runtime refuses
/// every file after the first one refused for the set, so they are the last ones of the set.
#[derive(Debug, Clone, Copy, Default)]
struct BeyondSet {
    count: usize,
    reported: bool,
}

impl BeyondSet {
    /// The files of `entries` not loaded for the bound of the set.
    fn of<'e>(entries: impl IntoIterator<Item = &'e Entry>) -> Self {
        let count = entries
            .into_iter()
            .filter(|e| {
                matches!(
                    e.body,
                    Body::Unreadable {
                        bound: Some(ReadBound::Set),
                        ..
                    }
                )
            })
            .count();
        Self {
            count,
            reported: false,
        }
    }

    /// The error of the unreadable `entry`, whose parser stopped at `line` with `message`, for
    /// the bound of size `bound` if any: `syntax` for a fault of its text, `length` for a bound
    /// of size, and for the bound of the set one error only, at the first entry, which counts
    /// them all (#416); `None` for every later entry beyond the bound of the set.
    fn unreadable(
        &mut self,
        entry: &Entry,
        line: Line,
        message: &str,
        bound: Option<ReadBound>,
    ) -> Option<Error> {
        if bound == Some(ReadBound::Set) && core::mem::replace(&mut self.reported, true) {
            return None;
        }
        let (text, reason) = match bound {
            None => (
                format!("The file could not be parsed: {message}"),
                Reason::Syntax,
            ),
            Some(ReadBound::Set) => {
                let after = self.count.saturating_sub(1);
                let files = if after == 1 { "file" } else { "files" };
                let message = format!(
                    "The files of the set take more than {MAX_PROJECT_BYTES} counted bytes, an \
                     estimate of their memory: this file and the {after} {files} after it, \
                     marked `set`, were not loaded; validate a smaller set."
                );
                (message, Reason::Length)
            }
            Some(ReadBound::File | ReadBound::Document) => (
                format!("The file was not loaded: {message}"),
                Reason::Length,
            ),
        };
        let mut error = Error::new(codes::ARTIFACT_SCHEMA, text, Pointer::root(), reason);
        // The parser gives the line itself; the input refuses an unreadable entry without a
        // file origin.
        if let Some(Place::File(file)) = &entry.origin {
            error = error.with_location(crate::Source::File {
                file: file.clone(),
                line: Some(line),
            });
        }
        Some(error)
    }
}

/// What checking one entry gave: its summary and, for an artifact that passed its schema, the
/// document read into its contract type, which the checks across the set read.
type Summarised = (DocumentSummary, Option<Map<String, Value>>);

/// Checks one entry, adding what it found to `validation`, and gives its summary with the
/// document read into its contract type when it is an artifact that passed its schema. Its
/// schema is checked within `scope`; when the schema refuses the document, the refusal of each
/// watched pointer of `scope` is given too.
fn check_entry(
    entry: &Entry,
    kinds: &[Loaded],
    validation: &mut Validation,
    beyond_set: &mut BeyondSet,
    scope: &Scope<'_>,
) -> (Summarised, Option<Vec<bool>>) {
    let origin = entry.given.clone();
    let located = |error: Error| entry.locate(error);
    match &entry.body {
        Body::Unreadable {
            line,
            message,
            bound,
        } => {
            let error = beyond_set.unreadable(entry, *line, message, *bound);
            validation.errors.extend(error);
            ((summary(None, None, origin), None), None)
        }
        Body::Markdown { .. } => {
            let message = "A living specification sent as Markdown reached the checks without \
                           its normalisation.";
            validation.failures.push(Error::internal(message));
            ((summary(None, None, origin), None), None)
        }
        Body::Document {
            document,
            input_kind: Some(input_kind),
        } => {
            let refusal = if let Some(loaded) = kinds.iter().find(|k| k.input == Some(*input_kind))
            {
                match checked(loaded, document, validation, located, scope) {
                    Ok(read) => {
                        let summarised = summary(Some(&read), Some(*input_kind), origin);
                        return ((summarised, None), None);
                    }
                    Err(refusal) => refusal,
                }
            } else {
                let failure = no_schema("input kind", input_kind.id());
                validation.failures.push(failure);
                None
            };
            (
                (summary(Some(document), Some(*input_kind), origin), None),
                refusal,
            )
        }
        Body::Document {
            document,
            input_kind: None,
        } => {
            let at = Pointer::root().join(KIND);
            let kind = match document.get(KIND).filter(|v| !v.is_null()) {
                None => {
                    let message = "The required field `kind` is missing.".to_owned();
                    validation.errors.push(located(Error::new(
                        codes::ARTIFACT_SCHEMA,
                        message,
                        at,
                        Reason::Missing,
                    )));
                    return ((summary(Some(document), None, origin), None), None);
                }
                Some(Value::String(kind)) => kind,
                Some(_) => {
                    let message = "Expected a string, the type of the artifact.".to_owned();
                    validation.errors.push(located(Error::new(
                        codes::ARTIFACT_SCHEMA,
                        message,
                        at,
                        Reason::Type,
                    )));
                    return ((summary(Some(document), None, origin), None), None);
                }
            };
            let artifact = kinds.iter().find(|k| k.input.is_none() && k.id == kind);
            let refusal = if let Some(loaded) = artifact {
                match checked(loaded, document, validation, located, scope) {
                    Ok(read) => {
                        let summarised = summary(Some(&read), None, origin);
                        return ((summarised, Some(read)), None);
                    }
                    Err(refusal) => refusal,
                }
            } else if ArtifactKind::from_id(kind).is_some() {
                validation.failures.push(no_schema("artifact type", kind));
                None
            } else {
                let message = format!("The type `{kind}` is not an artifact type.");
                let types = kinds::kinds();
                let mut error = Error::new(codes::ARTIFACT_SCHEMA, message, at, Reason::Enum)
                    .with_expected(types.iter().copied());
                // The closest type, as for a misspelt key (#416).
                if let Some(fix) = closest(kind, types.iter().copied()) {
                    error = error.with_fix(fix);
                }
                validation.errors.push(located(error));
                None
            };
            ((summary(Some(document), None, origin), None), refusal)
        }
    }
}

/// `entry` ready for the checks, with what its normalisation gave: a living specification sent
/// as Markdown becomes the entry of its document model, at the lines it was read from, with the
/// faults the model cannot hold, its defaults and the members withheld (R12); any other entry
/// is kept as given, with nothing.
fn normalised(entry: &Entry) -> (Cow<'_, Entry>, markdown::Normalised) {
    let Body::Markdown { text } = &entry.body else {
        return (Cow::Borrowed(entry), markdown::Normalised::default());
    };
    let file = match &entry.origin {
        Some(Place::File(file)) => Some(file),
        _ => None,
    };
    let mut normalisation = markdown::normalise(text, file);
    let document = Entry {
        given: entry.given.clone(),
        origin: entry.origin.clone(),
        body: Body::Document {
            document: core::mem::take(&mut normalisation.document),
            input_kind: None,
        },
        lines: core::mem::take(&mut normalisation.lines),
    };
    (Cow::Owned(document), normalisation)
}

/// Checks `document` against the schemas of its type `loaded` within `scope`, adding its
/// errors, located by `located`, or the failure of the engine to `validation`; gives the
/// document read into its contract type when it is valid, otherwise the refusal of each watched
/// pointer of `scope` when the schema refused the document.
fn checked(
    loaded: &Loaded,
    document: &Map<String, Value>,
    validation: &mut Validation,
    located: impl Fn(Error) -> Error,
    scope: &Scope<'_>,
) -> Result<Map<String, Value>, Option<Vec<bool>>> {
    match loaded.check(document, scope) {
        Checked::Valid(current) => match read_document(loaded, current) {
            Ok(read) => return Ok(read),
            Err(failure) => validation.failures.push(*failure),
        },
        Checked::Refused {
            errors,
            omitted,
            watched_refused,
        } => {
            validation.errors.extend(errors.into_iter().map(located));
            validation.omitted = validation.omitted.saturating_add(omitted);
            return Err(Some(watched_refused));
        }
        Checked::Failed(failure) => validation.failures.push(*failure),
    }
    Err(None)
}

/// The document `current`, an artifact or an input accepted by the current schema of `loaded`,
/// read into its contract type and written again: the form the later checks read. A failure is
/// a defect of the engine (ADR 0030 G1).
fn read_document(
    loaded: &Loaded,
    current: Map<String, Value>,
) -> Result<Map<String, Value>, Box<Error>> {
    let kind = loaded.id;
    match (loaded.reread)(&Value::Object(current)) {
        Ok(Value::Object(read)) => Ok(read),
        Ok(_) => Err(Box::new(Error::internal(format!(
            "The {kind} document is not written as an object."
        )))),
        Err(e) => Err(Box::new(Error::internal(format!(
            "The {kind} document the schema accepts does not read into its type: {e}."
        )))),
    }
}

fn text(document: Option<&Map<String, Value>>, key: &str) -> Option<String> {
    document?.get(key)?.as_str().map(str::to_owned)
}

fn summary(
    document: Option<&Map<String, Value>>,
    input_kind: Option<InputKind>,
    origin: Option<Origin>,
) -> DocumentSummary {
    // An input has no `kind`, `id` or `status`: members of those names in it are refused, never
    // summarised.
    let artifact = if input_kind.is_some() { None } else { document };
    DocumentSummary {
        kind: text(artifact, KIND).and_then(|k| ArtifactKind::from_id(&k)),
        input_kind,
        id: text(artifact, ID),
        status: text(artifact, STATUS),
        origin,
    }
}

/// What `validate` gave: its outcome, its diagnostics and the defaults it applied to the
/// documents, in the order of the documents, then in the byte order of their pointers.
pub(crate) type Ran = (Outcome<ValidateData>, Diagnostics, Vec<DefaultApplied>);

/// The outcome of `version` of `validate` on the canonical `input`, with its diagnostics and its
/// defaults: the input is checked against the input schema of that version and the rules of the
/// input, the policy of the project is read from `configuration`, the effective configuration
/// of the layers with the places of its values, none for a caller without layers (SPEC-0001
/// R21; SPEC-0004 R36; #540), then the set is validated. The defaults are those of the policy,
/// then those of the documents, `kind` and `schema_version` of a living specification sent as
/// Markdown; none when the input or the policy of the project is refused, or the engine fails
/// before the set is validated.
pub(crate) fn run(input: &Value, version: NonZeroU32, configuration: Option<&Effective>) -> Ran {
    // The project has a policy when a layer gives a key of the section `policy`: the
    // configuration given holds the section only then, since a default is not given (Q9).
    let given = configuration
        .map(|effective| crate::config::given(&effective.data))
        .transpose();
    match (kinds::built(), given) {
        (Ok(kinds), Ok(given)) => {
            let section = given.and_then(|configuration| configuration.policy);
            let project = section
                .as_ref()
                .zip(configuration.map(|effective| &effective.places));
            run_with(input, version, &kinds, project)
        }
        (Err(failure), _) | (_, Err(failure)) => alone(failed(*failure)),
    }
}

/// An outcome with no diagnostics and no defaults.
fn alone(outcome: Outcome<ValidateData>) -> Ran {
    (outcome, Diagnostics::default(), Vec::new())
}

/// The failure of `error`, an internal error.
fn failed(error: Error) -> Outcome<ValidateData> {
    Outcome::failed(ErrorReport::single(error)).unwrap_or_else(not_an_outcome)
}

/// The refusal of `report`, every error a refusal of the input.
fn refused(report: ErrorReport) -> Outcome<ValidateData> {
    Outcome::refused(report).unwrap_or_else(not_an_outcome)
}

/// The failure given when a report has no outcome of the contract, which the reasons and codes
/// of the core never write.
fn not_an_outcome() -> Outcome<ValidateData> {
    Outcome::internal("The engine wrote a report that mixes refusals and failures.")
}

/// [`run`] with the types `kinds` and `project`, the section `policy` of the configuration of
/// a project that has a policy, with the places of its values in the layers. The rules of the
/// input run first, the conflict of two policies among them (SPEC-0004 R40, class 6); then the
/// lists of the policy of the project are read, and their errors refuse the command before any
/// document is checked (class 10), each at the place of its list in the layers, as the errors
/// of the layers on the same list (#540, decided by the maintainer on 2026-12-28).
pub(crate) fn run_with(
    input: &Value,
    version: NonZeroU32,
    kinds: &[Kind],
    project: Option<(&PolicySection, &Places)>,
) -> Ran {
    match command::refused_input(&VALIDATE, version, input) {
        Err(failure) => return alone(failed(*failure)),
        Ok(Some(report)) => return alone(refused(report)),
        Ok(None) => {}
    }
    let mut rules = input::rules(input);
    match input::policy_rules(input, project.is_some()) {
        Ok(errors) => rules.extend(errors),
        Err(failure) => return alone(failed(*failure)),
    }
    if let Some(report) = ErrorReport::from_errors(rules) {
        return alone(refused(report));
    }
    let mut input = match input::read(input) {
        Ok(input) => input,
        Err(failure) => return alone(failed(*failure)),
    };
    let read = project.map(|(section, places)| {
        crate::state::config::of_project(section)
            .map_err(|errors| errors.into_iter().map(|e| places.placed(e)))
    });
    input.project = match read.transpose() {
        Ok(project) => project,
        Err(errors) => {
            return alone(ErrorReport::from_errors(errors).map_or_else(not_an_outcome, refused));
        }
    };
    let mut validation = validate(&input, kinds);
    if let Some(report) = ErrorReport::from_errors(core::mem::take(&mut validation.failures)) {
        return alone(Outcome::failed(report).unwrap_or_else(not_an_outcome));
    }
    let diagnostics = Diagnostics::new(validation.warnings, validation.not_done, validation.checks);
    let mut errors: KeptErrors = validation.errors.into_iter().collect();
    if !errors.omit(validation.omitted) {
        return alone(failed(Error::internal(
            "The engine counted errors of a schema beyond a report that is not full.",
        )));
    }
    let outcome = match errors.into_report() {
        Some(report) => refused(report),
        None => Outcome::success(ValidateData {
            documents: validation.documents,
            waivers: validation.waivers,
        })
        .unwrap_or_else(not_an_outcome),
    };
    (outcome, diagnostics, validation.defaults_applied)
}
