//! The naming stage across the set (SPEC-0001 R10, R11; plan, Naming rules).
//!
//! This stage reads the pull requests and the commits of the set, each member that is a string
//! and raised no error, whatever the other errors of its document, so that the names are checked
//! in the same pass as every other error (ADR 0009 C3):
//!
//! - `branch_name`: the `branch` of a pull request, by the grammar of
//!   [`crate::naming::branch`];
//! - `commit_header`: the `header` of a commit and the `title` of a pull request, by the grammar
//!   of [`crate::naming::commit`]; and the body of a commit whose header marks a breaking change,
//!   which needs a `BREAKING CHANGE:` paragraph or footer (reason `requires` at `/body`). A
//!   commit whose header git wrote itself, such as `Merge ` or `Revert "`, is exempt. The
//!   evidence of a breaking pull request title is its label `breaking-change`, checked by
//!   SPEC-0021, not here.
//! - `pull_request_link`: the `body` of a pull request links exactly one issue, which the set,
//!   when it holds that issue, holds as a planned task or a gate issue, and its `branch`, when
//!   read and naming an issue, names the same one, by [`crate::naming::pull_request`]; the label
//!   `no-issue` waives the rule, and [`waivers`] reports each pull request it waives.
//!
//! The errors of a document come in the byte order of their pointers, as in the schema pass:
//! `/body`, then `/branch` and `/header`, then `/title`; at one pointer, the error of a name
//! before the error of a link.

use serde_json::{Map, Value};
use wayloop_schemas::contract::rules::TITLE;
use wayloop_schemas::validate::{DocumentSummary, InputKind, Policy, Waiver, WaiverSource};
use wayloop_schemas::value::ToolName;

use super::checks;
use super::identifiers::Issues;
use super::input::{Body, Entry};
use super::members::{self, BODY, BRANCH, HEADER, LABELS};
use crate::naming::commit::{self, HeaderNames};
use crate::naming::pull_request::{self, At, Known, NO_ISSUE};
use crate::naming::{Names, branch, titles};
use crate::{Error, Pointer};

/// The inputs whose names are checked.
const NAMED: [InputKind; 2] = [InputKind::PullRequest, InputKind::Commit];

/// A pull request or a commit of the set, by its index in the input, with the members this
/// stage reads and its entry.
#[derive(Debug, Clone)]
pub(super) struct Named<'a> {
    document: u64,
    entry: &'a Entry,
    texts: Texts<'a>,
}

/// The members of an input that this stage reads, each `None` when it is not a string or raised
/// an error.
#[derive(Debug, Clone, Copy)]
enum Texts<'a> {
    PullRequest {
        title: Option<&'a str>,
        branch: Option<&'a str>,
        body: Option<&'a str>,
        /// The labels waive the rule of the links (R10).
        waived: bool,
    },
    Commit {
        header: Option<&'a str>,
        body: CommitBody<'a>,
    },
}

/// The body of a commit, as the rule of the breaking mark reads it.
#[derive(Debug, Clone, Copy)]
enum CommitBody<'a> {
    /// The commit has one line.
    Absent,
    Text(&'a str),
    /// The body is not a string, or raised an error: it is not read again.
    Refused,
}

impl CommitBody<'_> {
    /// Whether the body states no breaking change; `false` when it is refused.
    fn lacks_breaking_change(self) -> bool {
        match self {
            CommitBody::Absent => true,
            CommitBody::Text(text) => !commit::has_breaking_change(text),
            CommitBody::Refused => false,
        }
    }
}

/// The pull request or the commit of `entry`, the document `document` summarised by `summary`,
/// whose own errors are `refused` and whose watched pointers its schema refused are
/// `schema_refused`; `None` for any other document. `pointers` are those of
/// [`Pointers::new`], built once for the set.
pub(super) fn named<'a>(
    document: u64,
    entry: &'a Entry,
    summary: &DocumentSummary,
    refused: &[Error],
    schema_refused: &[&Pointer],
    pointers: &Pointers,
) -> Option<Named<'a>> {
    let Body::Document { document: body, .. } = &entry.body else {
        return None;
    };
    let read = |pointer: &Pointer, key: &str| clean(body, refused, schema_refused, pointer, key);
    let texts = match summary.input_kind? {
        InputKind::PullRequest => Texts::PullRequest {
            title: read(&pointers.title, TITLE),
            branch: read(&pointers.branch, BRANCH),
            body: read(&pointers.body, BODY),
            waived: pull_request::waived(members::texts(body, LABELS).map(|(_, label)| label)),
        },
        InputKind::Commit => Texts::Commit {
            header: read(&pointers.header, HEADER),
            body: if body.contains_key(BODY) {
                read(&pointers.body, BODY).map_or(CommitBody::Refused, CommitBody::Text)
            } else {
                CommitBody::Absent
            },
        },
        InputKind::HandoverInput => return None,
    };
    Some(Named {
        document,
        entry,
        texts,
    })
}

/// Whether the member at `pointer` of a document is refused: by one of its errors `found`, or
/// by an error of its schema, listed or only counted beyond the cap of a report, whose pointer
/// is in `schema_refused`, the watched pointers its schema refused (#423).
pub(super) fn refused(pointer: &Pointer, found: &[Error], schema_refused: &[&Pointer]) -> bool {
    schema_refused.contains(&pointer) || found.iter().any(|error| error.pointer() == pointer)
}

/// The text at `key` of `body`, at `pointer`, when the member is not refused by `found` or
/// `schema_refused`.
fn clean<'a>(
    body: &'a Map<String, Value>,
    found: &[Error],
    schema_refused: &[&Pointer],
    pointer: &Pointer,
    key: &str,
) -> Option<&'a str> {
    if refused(pointer, found, schema_refused) {
        return None;
    }
    members::text(body, key)
}

/// The pointer of the member `key` of an input.
fn pointer(key: &str) -> Pointer {
    Pointer::root().join(key)
}

/// The pointers of the members of the inputs that this stage reads, built once for the set.
pub(super) struct Pointers {
    title: Pointer,
    branch: Pointer,
    header: Pointer,
    body: Pointer,
}

impl Pointers {
    /// The pointer of the title, of an input and of an artifact alike.
    pub(super) fn title(&self) -> &Pointer {
        &self.title
    }

    /// The pointers of the members this stage reads.
    pub(super) fn read(&self) -> [&Pointer; 4] {
        [&self.title, &self.branch, &self.header, &self.body]
    }

    pub(super) fn new() -> Self {
        Self {
            title: titles::pointer(),
            branch: pointer(BRANCH),
            header: pointer(HEADER),
            body: pointer(BODY),
        }
    }
}

/// Whether the set summarised by `documents` holds a pull request or a commit, whose checks
/// read the policy (R21).
pub(super) fn reads_policy(documents: &[DocumentSummary]) -> bool {
    documents
        .iter()
        .any(|summary| summary.input_kind.is_some_and(|kind| NAMED.contains(&kind)))
}

/// The waiver of the check `pull_request_link` for each pull request of `named` labelled
/// `no-issue`, in the order of `named`, whatever its body: the label waives the whole rule
/// (R10; SPEC-0021 R2). The ledger writer records each one (SPEC-0021 R7; #160, decided by the
/// maintainer on 2026-11-28).
pub(super) fn waivers(named: &[Named<'_>]) -> Vec<Waiver> {
    named
        .iter()
        .filter(|input| matches!(input.texts, Texts::PullRequest { waived: true, .. }))
        .map(|input| Waiver {
            document: input.document,
            check: checks::PULL_REQUEST_LINK,
            by: WaiverSource::Label,
            name: ToolName::new(NO_ISSUE),
        })
        .collect()
}

/// Every error of the names of `named`, against the types and scopes of `policy`, indexed
/// once, and of the links of its pull requests, whose issues are looked up in `issues`, in the
/// order of `named`.
pub(super) fn errors(
    named: &[Named<'_>],
    policy: &Policy,
    pointers: &Pointers,
    issues: &Issues<'_>,
) -> Vec<Error> {
    let lists = HeaderNames {
        types: Names::new(&policy.types),
        scopes: Names::new(&policy.scopes),
    };
    let mut errors = Vec::new();
    for input in named {
        let own = match input.texts {
            Texts::PullRequest {
                title,
                branch,
                body,
                waived,
            } => {
                let mut own = Vec::new();
                if let Some(name) = branch {
                    own.extend(branch::errors(name, &lists.types, &pointers.branch));
                }
                if let Some(body) = body.filter(|_| !waived) {
                    let at = At {
                        body: &pointers.body,
                        branch: &pointers.branch,
                    };
                    let known = |issue| issues.get(&issue).copied().unwrap_or(Known::Unknown);
                    own.extend(pull_request::errors(body, branch, known, at));
                }
                if let Some(title) = title {
                    own.extend(commit::check(title, &lists, &pointers.title).errors);
                }
                // The byte order of the pointers; the stable sort keeps a name before a link.
                own.sort_by(|a, b| a.pointer().cmp(b.pointer()));
                own
            }
            Texts::Commit { header, body } => header
                .filter(|header| !commit::is_generated(header))
                .map_or_else(Vec::new, |header| {
                    let checked = commit::check(header, &lists, &pointers.header);
                    let unevidenced = checked.breaking && body.lacks_breaking_change();
                    let mut own = Vec::new();
                    if unevidenced {
                        own.push(commit::requires(
                            pointers.body.clone(),
                            pointers.header.clone(),
                        ));
                    }
                    own.extend(checked.errors);
                    own
                }),
        };
        errors.extend(
            own.into_iter()
                .map(|error| input.entry.locate(error.with_document(input.document))),
        );
    }
    errors
}

#[cfg(test)]
mod tests;
