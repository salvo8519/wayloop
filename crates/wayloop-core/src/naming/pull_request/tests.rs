//! Tests of the issue links of a pull request (SPEC-0001 R10; AC11, AC23). The checks across
//! the set are tested in `crate::artifacts::naming`.

use core::num::NonZeroU64;

use wayloop_schemas::value::IssueNumber;

use super::{
    At, CLOSING, Known, Linked, NO_ISSUE, REFERRING, closing, closing_issues, errors, linked,
    waived,
};
use crate::artifacts::codes;
use crate::naming::branch;
use crate::{Pointer, Reason};

fn issue(n: u64) -> IssueNumber {
    IssueNumber::new(NonZeroU64::new(n).unwrap())
}

fn one(n: u64) -> Linked {
    Linked::One(issue(n))
}

/// The pointer, the reason and the further pointers of each error of the pull request with
/// `body` and `branch`, in a set that gives no issue unless `known` says otherwise.
fn faults<'s>(
    body: &str,
    branch: Option<&str>,
    known: impl Fn(IssueNumber) -> Known<'s>,
) -> Vec<(String, Reason, Vec<String>)> {
    let (body_at, branch_at) = (Pointer::root().join("body"), Pointer::root().join("branch"));
    let at = At {
        body: &body_at,
        branch: &branch_at,
    };
    errors(body, branch, known, at)
        .iter()
        .map(|e| {
            assert_eq!(e.code(), &codes::PULL_REQUEST_LINK);
            assert_eq!(e.fix(), None);
            assert_eq!(e.expected(), None);
            let pointers = e
                .pointers()
                .unwrap_or_default()
                .iter()
                .map(ToString::to_string)
                .collect();
            (e.pointer().to_string(), e.reason(), pointers)
        })
        .collect()
}

fn unknown(_: IssueNumber) -> Known<'static> {
    Known::Unknown
}

#[test]
fn every_keyword_links_in_any_case_with_an_optional_colon() {
    for keyword in CLOSING.iter().chain(&REFERRING) {
        let upper = keyword.to_ascii_uppercase();
        for body in [
            format!("{keyword} #12"),
            format!("{upper} #12"),
            format!("{keyword}: #12"),
            format!("Text.\n\n{keyword}\t #12\n"),
            format!("({keyword} #12)"),
        ] {
            assert_eq!(linked(&body), one(12), "{body}");
        }
    }
}

/// The shared cases of the reading of links, read here and by `tests/process/test_conventions.py`
/// through `scripts/conventions.py`, so that the engine and the script agree. The table lives in
/// the folder of the crate, which `cargo package` packs, and is embedded at build time, so the
/// test performs no I/O.
const LINK_CASES: &str = include_str!("link_cases.json");

/// The issues of the column `column` of a shared case, in the order of the body.
fn column(case: &serde_json::Value, column: &str) -> Vec<IssueNumber> {
    case[column]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| issue(n.as_u64().unwrap()))
        .collect()
}

/// The reading that a list of at most two issues of the table stands for.
fn reading(issues: &[IssueNumber]) -> Linked {
    match issues[..] {
        [] => Linked::None,
        [one] => Linked::One(one),
        [one, other] => Linked::Several(one, other),
        _ => panic!("at most two issues: {issues:?}"),
    }
}

#[test]
fn each_shared_link_case_gives_the_issues_of_the_table() {
    let cases: serde_json::Value = serde_json::from_str(LINK_CASES).unwrap();
    let cases = cases["links"].as_array().unwrap();
    assert!(cases.len() > 30, "{}", cases.len());
    for case in cases {
        let body = case["body"].as_str().unwrap();
        assert_eq!(linked(body), reading(&column(case, "issues")), "{body:?}");
        // The closing keywords only (SPEC-0002 I15; Q2 of #515, decided by the orchestrator on
        // 2026-12-24), and the member `closing_issues` of `pull_request_opened`, sorted by
        // number (Q1 of #515, decided by the maintainer on 2026-12-24).
        let mut closes = column(case, "closes");
        assert_eq!(closing(body), reading(&closes), "{body:?}");
        closes.sort_unstable();
        assert_eq!(closing_issues(body).items(), closes, "{body:?}");
    }
}

#[test]
fn a_referring_keyword_closes_nothing() {
    for keyword in REFERRING {
        assert_eq!(closing(&format!("{keyword} #12")), Linked::None);
    }
    for keyword in CLOSING {
        assert_eq!(closing(&format!("{keyword} #12")), one(12), "{keyword}");
    }
    assert_eq!(closing("Refs #12\nCloses #13"), one(13));
    // One issue closed twice is one issue (review of #515, 2026-12-25).
    assert_eq!(closing_issues("Closes #12\nFixes #12").items(), [issue(12)]);
    // Two issues are kept sorted by number, whatever the order of the body.
    let two = closing_issues("Closes #10\nCloses #9\nCloses #8");
    assert_eq!(two.items(), [issue(9), issue(10)]);
}

#[test]
fn a_link_in_a_code_block_counts_as_anywhere_else() {
    // The conventions page and the script read the body as the tracker does, anywhere
    // (#160, decided by the maintainer on 2026-11-28).
    assert_eq!(linked("```\nCloses #12\n```\n"), one(12));
    assert_eq!(linked("`Refs #7`"), one(7));
}

#[test]
fn the_label_no_issue_waives_the_rule_in_its_own_spelling_only() {
    assert!(waived(["bug", NO_ISSUE].into_iter()));
    assert!(!waived(["No-Issue", "no_issue", "no-issue "].into_iter()));
    assert!(!waived(core::iter::empty()));
}

#[test]
fn ac11_two_issues_are_refused_at_the_body_and_another_branch_issue_at_the_branch() {
    assert_eq!(
        faults("Closes #12\nCloses #13", Some("feat/12-x"), unknown),
        [("/body".to_owned(), Reason::Conflict, vec![])]
    );
    // `pull_request.invalid.yaml`.
    assert_eq!(
        faults("Closes #12", Some("feat/11-record-time-entry"), unknown),
        [(
            "/branch".to_owned(),
            Reason::Conflict,
            vec!["/branch".to_owned(), "/body".to_owned()]
        )]
    );
    // A sprint lane names its issue too.
    assert_eq!(
        faults("Closes #12", Some("sprint/S01/11-x"), unknown).len(),
        1
    );
}

#[test]
fn ac23_one_issue_named_by_the_branch_passes_and_no_issue_is_missing() {
    assert_eq!(
        faults("Refs #12", Some("feat/12-record-entry"), unknown),
        []
    );
    // `Refs` links a gate issue, which the pull request does not complete; the pull request of
    // a task closes it (SPEC-0001 R10 as amended, Q3 of #515, decided by the maintainer on
    // 2026-12-24): a task linked only with `Refs` lacks its closing link, `missing` at the body.
    assert_eq!(
        faults("Refs #12", Some("feat/12-record-entry"), |_| Known::Gate),
        []
    );
    assert_eq!(
        faults("Refs #12", Some("feat/12-record-entry"), |_| Known::Task),
        [("/body".to_owned(), Reason::Missing, vec![])]
    );
    assert_eq!(
        faults("Refs #12\nCloses #12", Some("feat/12-x"), |_| Known::Task),
        []
    );
    assert_eq!(
        faults(
            "Text without a link.",
            Some("feat/12-record-entry"),
            unknown
        ),
        [("/body".to_owned(), Reason::Missing, vec![])]
    );
}

#[test]
fn a_branch_that_names_no_issue_or_is_not_read_is_not_compared() {
    for branch in [
        None,
        Some("dependabot/cargo/serde-1.0.200"),
        Some("release/v0.2.0"),
        Some("revert-57-feat/11-x"),
        Some("feat/ledger"),
        Some("feat/9007199254740992-x"),
        Some("sprint/1/11-x"),
    ] {
        assert_eq!(faults("Closes #12", branch, unknown), [], "{branch:?}");
    }
    // A branch with a slug out of its form still names its issue.
    assert_eq!(branch::issue("feat/11-Record"), Some(issue(11)));
    assert_eq!(
        faults("Closes #12", Some("feat/11-Record"), unknown).len(),
        1
    );
}

#[test]
fn an_issue_the_set_gives_must_be_a_planned_task_or_a_gate_issue() {
    // `enum`, not `conflict`: one reason, one condition (#160, decided by the maintainer on
    // 2026-11-28); no `expected`, as `faults` checks.
    let epic = |_: IssueNumber| Known::Other("EPIC-0001");
    assert_eq!(
        faults("Closes #10", Some("feat/10-x"), epic),
        [("/body".to_owned(), Reason::Enum, vec![])]
    );
    for planned in [Known::Task, Known::Gate] {
        assert_eq!(faults("Closes #12", Some("feat/12-x"), |_| planned), []);
    }
    // Both faults are reported, the body first.
    assert_eq!(faults("Closes #10", Some("feat/11-x"), epic).len(), 2);
}

#[test]
fn a_large_body_is_read_once_and_no_error_copies_it() {
    const MIB: usize = 1 << 20;
    // No link at all.
    let plain = "a".repeat(MIB);
    let found = faults(&plain, None, unknown);
    assert_eq!(found, [("/body".to_owned(), Reason::Missing, vec![])]);
    // One issue linked many times.
    let repeated = "Closes #12\n".repeat(MIB / 11);
    assert_eq!(linked(&repeated), one(12));
    // Many issues: the reading stops at the second and the message names two only.
    let many = (1..100_000).fold(String::new(), |mut body, n| {
        body.push_str("Refs #");
        body.push_str(&n.to_string());
        body.push(' ');
        body
    });
    let (body, branch) = (Pointer::root().join("body"), Pointer::root().join("branch"));
    let at = At {
        body: &body,
        branch: &branch,
    };
    let [error] = &errors(&many, None, unknown, at)[..] else {
        panic!("one error expected");
    };
    assert!(error.message().len() < 200, "{}", error.message());
    // Long runs of blanks, of `#`, of digits and of keywords.
    for body in [
        format!("Closes{}#12", " ".repeat(MIB)),
        "#".repeat(MIB),
        format!("Closes #{}", "9".repeat(MIB)),
        "closes".repeat(MIB / 6),
        format!("{}#12", "closes ".repeat(MIB / 7)),
    ] {
        let _ = linked(&body);
    }
    assert_eq!(linked(&format!("Closes{}#12", " ".repeat(MIB))), one(12));
    assert_eq!(
        linked(&format!("Closes #{}", "9".repeat(MIB))),
        Linked::None
    );
}
