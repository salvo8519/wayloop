//! Issue links of a pull request (SPEC-0001 R10; Inputs, Issue links in the body).
//!
//! [`linked`] reads the issues a body links: a keyword of [`CLOSING`] or [`REFERRING`], without
//! regard to ASCII case, not preceded by an ASCII letter, digit or underscore, an optional
//! colon, at least one space or tab, then `#` and an issue number not followed by an ASCII
//! letter, digit or underscore. A link counts anywhere in the body, code blocks included, as
//! the conventions page and `scripts/conventions.py` read it (#160, decided by the maintainer
//! on 2026-11-28). The number is `[1-9][0-9]*` within the range of an issue number, as in a
//! branch; any other number links nothing.
//!
//! [`closing`] reads, by the same rule, the issues a body closes: the keywords of [`CLOSING`]
//! only. [`closing_issues`] gives them as the member `closing_issues` of `pull_request_opened`,
//! which the tracker adapter writes from the body and the row I15 of SPEC-0002 reads ((o) of
//! T7a, decided by the maintainer on 2026-12-23; one reader shared with R10, Q1 of #515, decided
//! by the maintainer on 2026-12-24).
//!
//! [`errors`] checks that the body links exactly one issue, that the set, when it holds that
//! issue, holds it as a planned task or a gate issue, that a task is linked with a closing
//! keyword, and that the branch, when it names an issue, names the same one. The label
//! [`NO_ISSUE`] waives the rule ([`waived`]).
//!
//! The body is read once, and once more for its closing links when the set gives its issue as a
//! task: each `#` is looked at with the blanks and the keyword before it and the digits after
//! it, and no two `#` share them, so the cost grows with the length of the body and never with
//! its square. The reading stops at the second issue, and no error copies
//! the issues of the body.

use wayloop_schemas::event::values::SortedSet;
use wayloop_schemas::value::IssueNumber;

use super::branch::{self, issue_number};
use crate::artifacts::codes;
use crate::{Error, Pointer, Reason};

/// The label that waives the rule, for a trivial change without an issue (SPEC-0021 R2). A
/// deliberate copy of `NO_ISSUE` of `scripts/_labels.py`, which the process scripts read;
/// `tests/process/test_conventions.py` keeps the two equal.
pub(crate) const NO_ISSUE: &str = "no-issue";

/// The keywords that link an issue the pull request completes, as the tracker reads them. A
/// deliberate copy of the closing keywords of `scripts/conventions.py`, kept equal by
/// `tests/process/test_conventions.py`.
pub(crate) const CLOSING: [&str; 9] = [
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];

/// The keywords that link an issue the pull request does not complete; a deliberate copy of
/// `scripts/conventions.py`, kept equal by the same test.
pub(crate) const REFERRING: [&str; 2] = ["ref", "refs"];

/// The issues a body links, up to the second distinct one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Linked {
    /// No issue.
    None,
    /// One issue, linked once or more.
    One(IssueNumber),
    /// The first two distinct issues, in the order of the body.
    Several(IssueNumber, IssueNumber),
}

/// What the set says of an issue linked by a pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Known<'s> {
    /// No artifact of the set carries the issue: the set does not say what it is.
    Unknown,
    /// A task of the set carries it: its pull request closes it with a closing keyword
    /// (SPEC-0001 R10 as amended, Q3 of #515, decided by the maintainer on 2026-12-24).
    Task,
    /// A gate issue of the set carries it, and no task does: its pull request closes it or
    /// refers to it with `Refs`.
    Gate,
    /// Only artifacts of other kinds carry it; the identifier of the first.
    Other(&'s str),
}

/// Whether `labels` hold the label [`NO_ISSUE`], spelt as the tracker spells it.
pub(crate) fn waived<'l>(mut labels: impl Iterator<Item = &'l str>) -> bool {
    labels.any(|label| label == NO_ISSUE)
}

/// Whether the text `head` before a `#` ends with a keyword of [`CLOSING`]: the one test of a
/// closing link, which [`linked`] and [`closing`] share.
fn closes(head: &[u8]) -> bool {
    CLOSING.iter().any(|keyword| ends_with_word(head, keyword))
}

/// The issues that `body` links, with a keyword of [`CLOSING`] or [`REFERRING`].
pub(crate) fn linked(body: &str) -> Linked {
    read_links(body, &|head| {
        closes(head)
            || REFERRING
                .iter()
                .any(|keyword| ends_with_word(head, keyword))
    })
}

/// The issues that `body` closes, with a keyword of [`CLOSING`]: the reading of [`linked`] with
/// the closing keywords only.
pub(crate) fn closing(body: &str) -> Linked {
    read_links(body, &closes)
}

/// The member `closing_issues` of `pull_request_opened`: the issues that `body` closes, sorted
/// by number, empty when it closes none, and, when it closes more than one, the first two
/// distinct in the order of the body, where the reading stops; the body itself stays on the
/// tracker, at the number of the pull request (SPEC-0002 I15; Q1 of #515, decided by the
/// maintainer on 2026-12-24).
#[must_use]
pub fn closing_issues(body: &str) -> SortedSet<IssueNumber> {
    let issues = match closing(body) {
        Linked::None => Vec::new(),
        Linked::One(one) => vec![one],
        Linked::Several(one, other) => vec![one.min(other), one.max(other)],
    };
    // Sorted and distinct by construction: `Several` holds two distinct issues. A broken
    // invariant fails every test build here rather than giving `[]` in silence (review of #515,
    // 2026-12-25); the engine never panics on input, so a release build keeps the value.
    let set = SortedSet::new(issues);
    debug_assert!(
        set.is_ok(),
        "the issues a body closes are distinct and sorted by number"
    );
    set.unwrap_or_default()
}

/// The issues that `body` links with a keyword that `keyword` accepts at the end of the text
/// before a `#`, up to the second distinct one.
fn read_links(body: &str, keyword: &dyn Fn(&[u8]) -> bool) -> Linked {
    let bytes = body.as_bytes();
    let mut first = None;
    for (hash, _) in body.match_indices('#') {
        let Some(issue) = link_at(bytes, hash, keyword) else {
            continue;
        };
        match first {
            None => first = Some(issue),
            Some(one) if one == issue => {}
            Some(one) => return Linked::Several(one, issue),
        }
    }
    first.map_or(Linked::None, Linked::One)
}

/// The issue linked by the `#` at the byte `hash` of `bytes`, when a keyword that `keyword`
/// accepts comes before it.
fn link_at(bytes: &[u8], hash: usize, keyword: &dyn Fn(&[u8]) -> bool) -> Option<IssueNumber> {
    let after = bytes.get(hash + 1..)?;
    let digits = after.iter().take_while(|b| b.is_ascii_digit()).count();
    if after.get(digits).is_some_and(|b| is_word(*b)) {
        return None;
    }
    let issue = issue_number(core::str::from_utf8(after.get(..digits)?).ok()?)?;
    let before = bytes.get(..hash)?;
    let blanks = before
        .iter()
        .rev()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    if blanks == 0 {
        return None;
    }
    let head = before.get(..before.len() - blanks)?;
    let head = head.strip_suffix(b":").unwrap_or(head);
    keyword(head).then_some(issue)
}

/// Whether `head` ends with the word `keyword`, without regard to ASCII case.
fn ends_with_word(head: &[u8], keyword: &str) -> bool {
    let Some(start) = head.len().checked_sub(keyword.len()) else {
        return false;
    };
    let ends = head
        .get(start..)
        .is_some_and(|end| end.eq_ignore_ascii_case(keyword.as_bytes()));
    ends && !start
        .checked_sub(1)
        .and_then(|i| head.get(i))
        .is_some_and(|b| is_word(*b))
}

/// Whether `byte` is a character of a word: an ASCII letter, digit or underscore. The rule
/// reads no table of Unicode, so its verdict is the same under every version of Unicode.
fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Where the members a link error names are.
#[derive(Debug, Clone, Copy)]
pub(crate) struct At<'p> {
    pub(crate) body: &'p Pointer,
    pub(crate) branch: &'p Pointer,
}

/// Every error of the link of a pull request whose body is `body` and whose branch is `branch`,
/// when the branch is read, with what the set says of an issue from `known`: none when the
/// body links one issue that the set does not give as another kind, closes it when the set gives
/// it as a task, and the branch names that issue or none; else `missing` at the body for no
/// issue, `conflict` at the body for two issues, `enum` at the body for an issue of another
/// kind, `missing` at the body for a task linked only with `Refs`, whose closing link is absent
/// (SPEC-0001 R10 as amended, Q3 of #515, decided by the maintainer on 2026-12-24; the reason
/// confirmed by the orchestrator on 2026-12-25), then `conflict` at the branch for another
/// issue (#160, decided by the maintainer on 2026-11-28: one reason, one condition).
/// The caller has already left out a pull request [`waived`] by its labels.
pub(crate) fn errors<'s>(
    body: &str,
    branch: Option<&str>,
    known: impl Fn(IssueNumber) -> Known<'s>,
    at: At<'_>,
) -> Vec<Error> {
    let error = |message: String, pointer: &Pointer, reason| {
        Error::new(codes::PULL_REQUEST_LINK, message, pointer.clone(), reason)
    };
    let issue = match linked(body) {
        Linked::None => {
            let message = format!(
                "The body links no issue: write `Closes #<n>` or `Refs #<n>`, or label the pull \
                 request `{NO_ISSUE}` for a trivial change."
            );
            return vec![error(message, at.body, Reason::Missing)];
        }
        Linked::Several(one, other) => {
            let message = format!(
                "The body links more than one issue, #{one} and #{other} first; a pull request \
                 links exactly one."
            );
            return vec![error(message, at.body, Reason::Conflict)];
        }
        Linked::One(issue) => issue,
    };
    let mut errors = Vec::new();
    match known(issue) {
        Known::Other(id) => {
            let message = format!(
                "The body links #{issue}, the issue of {id}, which is neither a task nor a gate \
                 issue."
            );
            errors.push(error(message, at.body, Reason::Enum));
        }
        Known::Task if closing(body) == Linked::None => {
            let message = format!(
                "The body links the task #{issue} with `Refs` only: the pull request of a task \
                 closes it, so write `Closes #{issue}`; `Refs` links a gate issue."
            );
            errors.push(error(message, at.body, Reason::Missing));
        }
        Known::Unknown | Known::Task | Known::Gate => {}
    }
    let named = branch.and_then(branch::issue);
    if let Some(named) = named.filter(|named| *named != issue) {
        let message = format!("The branch names the issue #{named}, and the body links #{issue}.");
        errors.push(
            error(message, at.branch, Reason::Conflict)
                .with_pointers([at.branch.clone(), at.body.clone()]),
        );
    }
    errors
}

#[cfg(test)]
mod tests;
