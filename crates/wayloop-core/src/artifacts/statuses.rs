//! The statuses stage across the set (SPEC-0001 R5, R13, R19; Statuses and transitions): each
//! artifact against its status on the default branch, given in `base`.
//!
//! The core performs no I/O: the runtime reads the stored artifacts of the default branch
//! through git and gives their statuses, read by [`base_statuses`], so that one function of
//! the core decides what an artifact of the base is. The stage reads only a document that
//! passed its schema, as the parts and areas stages do, so its status is one of its type.
//!
//! - An artifact whose identifier the base gives changed its status by a change of a document:
//!   the form of the change is checked against the rows of every actor
//!   ([`transitions::change`]), since `validate` sees the change, not who made it; the actor
//!   is not checked here, and the engine will check it against the ledger, as planned in #376
//!   (SPEC-0002, #376; #6, decided by the maintainer on 2026-11-28). An unchanged status
//!   passes.
//! - An artifact the base does not give is new: its status is one of the initial statuses of
//!   its type ([`transitions::created`]).
//!
//! An artifact is matched by its identifier, never by its path, so a file moved or renamed
//! keeps its base. Every carrier of one identifier is compared with the same base status; the
//! duplicate is an error of the identifiers. The hand-over record has no status and is not
//! read. A base status the type does not have reaches no status, so any change from it is
//! refused with an empty `expected`. The base is indexed once, so the cost of a lookup does
//! not grow with the documents, and no error copies a list that grows with the input: the
//! statuses in `expected` are those of one type.

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use wayloop_schemas::contract::rules::ID;
use wayloop_schemas::validate::{BaseStatus, DocumentEntry, EntryFormat, Status};

use super::identifiers::Indexed;
use super::{markdown, members, transitions};
use crate::Error;

/// Every error of the statuses of the artifacts of `index` against `base`, in the order of the
/// index.
pub(super) fn errors(index: &[Indexed<'_>], base: &[BaseStatus]) -> Vec<Error> {
    let on_base: BTreeMap<&str, Status> = base.iter().map(|b| (b.id.as_str(), b.status)).collect();
    index
        .iter()
        .filter(|artifact| artifact.read.is_some())
        .filter_map(|artifact| {
            let status = artifact.status()?;
            let checked = match on_base.get(artifact.id.as_str()) {
                Some(from) => transitions::change(artifact.kind, *from, status),
                None => transitions::created(artifact.kind, status),
            };
            checked.err().map(|error| artifact.of(*error))
        })
        .collect()
}

/// The statuses of the stored artifacts of the default branch, `entries`, read as `validate`
/// reads a document: a YAML document as given, a living specification in Markdown after its
/// normalisation (R12). An entry gives a status when it gives an identifier, a string of at
/// least one character, and a status of the artifact model; an unreadable entry, and one
/// without them, gives none. An identifier is kept, at its first entry, only when every entry
/// that gives it gives the same status; when two disagree, it is dropped, since the default
/// branch then says nothing certain of it, so the base holds at most one status per artifact,
/// as the input of `validate` requires. The map of the identifiers is built once.
///
/// The status is read as written, without the migration of its schema: a status is a value of
/// the one enum of SPEC-0001 R5 in every version.
#[must_use]
pub fn base_statuses(entries: Vec<DocumentEntry>) -> Vec<BaseStatus> {
    // Each identifier with its status, or `None` once two entries disagree, in the order of
    // its first entry.
    let mut order: Vec<String> = Vec::new();
    let mut agreed: BTreeMap<String, Option<Status>> = BTreeMap::new();
    for (id, status) in entries.into_iter().filter_map(identified) {
        if let Some(kept) = agreed.get_mut(&id) {
            if *kept != Some(status) {
                *kept = None;
            }
        } else {
            order.push(id.clone());
            agreed.insert(id, Some(status));
        }
    }
    order
        .into_iter()
        .filter_map(|id| {
            let status = agreed.get(&id).copied().flatten()?;
            Some(BaseStatus { id, status })
        })
        .collect()
}

/// The identifier and the status of `entry`, when it gives both.
fn identified(entry: DocumentEntry) -> Option<(String, Status)> {
    let document: Map<String, Value> = match entry.format {
        EntryFormat::Document => entry.document?.0,
        EntryFormat::Markdown => {
            let file = entry.origin.as_ref().and_then(|o| o.file.as_ref());
            markdown::normalise(&entry.text?, file).document
        }
        EntryFormat::Unreadable => return None,
    };
    let id = members::text(&document, ID).filter(|id| !id.is_empty())?;
    let status = members::status(&document)?;
    Some((id.to_owned(), status))
}

#[cfg(test)]
mod tests;
