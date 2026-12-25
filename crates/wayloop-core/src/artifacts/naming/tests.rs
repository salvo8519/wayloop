//! Tests of the naming stage across the set (SPEC-0001 T17: R11; AC1 for `commit.invalid.yaml`,
//! AC18, AC30; T18: R10; AC1 for `pull_request.invalid.yaml`, AC11, AC23). The rules themselves
//! are tested in `crate::naming::branch`, `crate::naming::commit` and
//! `crate::naming::pull_request`; the contract cases are in `tests/contract/validate/v1/`.

// The helpers take JSON values by value so that a test reads as the document it builds.
#![allow(clippy::needless_pass_by_value)]

use serde_json::{Value, json};
use wayloop_schemas::Source;
use wayloop_schemas::examples::{commit, pull_request};
use wayloop_schemas::validate::{InputKind, Waiver, WaiverSource};
use wayloop_schemas::value::{IssueNumber, ToolName};

use crate::artifacts::tests::{
    found, input_entry, linked, passed_with, read, read_input, the_only_error, validate, with,
};
use crate::artifacts::{Validation, checks, codes};
use crate::{Code, Pointer, Reason};

/// The subset of the policy of `examples/policy.yaml`.
fn example_policy() -> Value {
    json!({
        "types": crate::policy::TYPES,
        "scopes": ["core", "cli", "docs", "specs", "ci"],
        "areas": ["core", "cli", "docs"]
    })
}

fn commit_entry(document: Value) -> Value {
    input_entry(document, InputKind::Commit)
}

fn pull_request_entry(document: Value) -> Value {
    input_entry(document, InputKind::PullRequest)
}

/// Validates the inputs `documents` with `policy`.
fn with_policy(documents: Vec<Value>, policy: Value) -> Validation {
    validate(&read_input(
        json!({"documents": documents, "policy": policy}),
    ))
}

fn coded(code: Code, pointer: &str, reason: Reason) -> (Code, String, Reason) {
    (code, pointer.to_owned(), reason)
}

#[test]
fn ac1_the_invalid_commit_is_refused_for_its_scope_with_the_scopes_of_the_policy() {
    // `commit.invalid.yaml`.
    let invalid = json!({
        "schema_version": 1,
        "header": "feat(kernel): store durations in seconds",
        "body": "Signed-off-by: Example Owner <owner@example.org>\n"
    });
    let validation = with_policy(vec![commit_entry(invalid)], example_policy());
    let error = the_only_error(&validation);
    assert_eq!(
        found(&validation.errors),
        [coded(codes::COMMIT_HEADER, "/header", Reason::Enum)]
    );
    assert_eq!(error.document(), Some(0));
    assert_eq!(
        error.expected(),
        Some(
            &json!(["core", "cli", "docs", "specs", "ci"])
                .as_array()
                .unwrap()[..]
        )
    );
    assert_eq!(error.fix(), None);
    // The valid commit and pull request of the examples pass against the same policy.
    let validation = with_policy(
        vec![commit_entry(commit()), pull_request_entry(pull_request())],
        example_policy(),
    );
    passed_with(&validation, &["branch_name", "commit_header"]);
    // A policy is given: no default is reported.
    assert_eq!(validation.defaults_applied, []);
}

#[test]
fn ac18_a_breaking_commit_without_its_paragraph_is_refused_at_its_body() {
    let header = "feat(core)!: drop the v1 envelope";
    let breaking = with(commit(), "header", json!(header));
    passed_with(
        &validate(&read(vec![commit_entry(breaking.clone())])),
        &["commit_header"],
    );
    let without_paragraph = with(
        breaking.clone(),
        "body",
        json!("Drops the v1 envelope.\n\nRefs: #12\n"),
    );
    let mut one_line = breaking.clone();
    one_line.as_object_mut().unwrap().remove("body");
    for document in [without_paragraph, one_line] {
        let validation = validate(&read(vec![commit_entry(document.clone())]));
        let error = the_only_error(&validation);
        assert_eq!(
            found(&validation.errors),
            [coded(codes::COMMIT_HEADER, "/body", Reason::Requires)],
            "{document}"
        );
        assert_eq!(
            error.pointers(),
            Some(&[Pointer::root().join("header")][..])
        );
    }
    // A body refused by its schema is not read again for the paragraph.
    let validation = validate(&read(vec![commit_entry(with(breaking, "body", json!("")))]));
    assert_eq!(
        found(&validation.errors),
        [coded(codes::ARTIFACT_SCHEMA, "/body", Reason::Length)]
    );
}

#[test]
fn ac30_without_a_policy_the_scope_ledger_passes_and_the_default_is_listed() {
    let document = with(
        commit(),
        "header",
        json!("fix(ledger): chain events by hash"),
    );
    let validation = validate(&read(vec![commit_entry(document)]));
    passed_with(&validation, &["commit_header"]);
    let [default] = &validation.defaults_applied[..] else {
        panic!("{:?}", validation.defaults_applied);
    };
    assert_eq!(default.pointer().as_str(), "/policy");
    assert_eq!(default.reason().id(), "default_policy");
    assert_eq!(default.document(), None);
    // A pull request reads the policy too.
    let validation = validate(&read(vec![pull_request_entry(pull_request())]));
    assert_eq!(validation.defaults_applied.len(), 1);
}

#[test]
fn a_pull_request_is_checked_at_its_branch_and_its_title_with_its_source() {
    let document = with(
        with(pull_request(), "branch", json!("feat/12-Record-entry")),
        "title",
        json!("feat(core)!: Append one entry"),
    );
    let entry = json!({
        "format": "document", "input_kind": "pull_request", "document": document,
        "origin": {"issue": 40}
    });
    let validation = validate(&read(vec![entry]));
    assert_eq!(validation.failures, []);
    assert_eq!(
        found(&validation.errors),
        [
            coded(codes::BRANCH_NAME, "/branch", Reason::Syntax),
            coded(codes::COMMIT_HEADER, "/title", Reason::Syntax),
        ]
    );
    let fixes: Vec<Option<&Value>> = validation.errors.iter().map(|e| e.fix()).collect();
    assert_eq!(
        fixes,
        [
            Some(&json!("feat/12-record-entry")),
            Some(&json!("feat(core)!: append one entry"))
        ]
    );
    let issue = IssueNumber::new(core::num::NonZeroU64::new(40).unwrap());
    for error in &validation.errors {
        assert_eq!(error.document(), Some(0));
        assert_eq!(error.location(), Some(&Source::Issue { issue }));
    }
}

#[test]
fn a_breaking_pull_request_title_needs_no_paragraph_in_its_body() {
    // Its evidence is the label `breaking-change`, checked by SPEC-0021.
    let document = with(
        pull_request(),
        "title",
        json!("feat(core)!: append one entry per record command"),
    );
    passed_with(
        &validate(&read(vec![pull_request_entry(document)])),
        &["commit_header"],
    );
}

#[test]
fn a_member_refused_by_the_schema_is_not_checked_again_and_the_others_are() {
    // The title is not a string: only the schema refuses it; the branch is still checked.
    let document = with(
        with(pull_request(), "title", json!(7)),
        "branch",
        json!("feature/12-record"),
    );
    let validation = validate(&read(vec![pull_request_entry(document)]));
    // The errors of the schema come first, then those of the names (stages of the plan).
    assert_eq!(
        found(&validation.errors),
        [
            coded(codes::ARTIFACT_SCHEMA, "/title", Reason::Type),
            coded(codes::BRANCH_NAME, "/branch", Reason::Enum),
        ]
    );
}

#[test]
fn a_commit_whose_header_git_wrote_is_exempt_whatever_its_body() {
    // D3 of #267: by the form of the header, never by its author.
    for header in [
        "Merge branch 'main' into feat/12-x",
        "Revert \"feat(core)!: drop the v1 envelope\"",
        "fixup! feat(core)!: drop the v1 envelope",
        "squash! Anything at all.",
    ] {
        let document = with(commit(), "header", json!(header));
        let validation = validate(&read(vec![commit_entry(document.clone())]));
        passed_with(&validation, &["commit_header"]);
        let mut one_line = document;
        one_line.as_object_mut().unwrap().remove("body");
        passed_with(
            &validate(&read(vec![commit_entry(one_line)])),
            &["commit_header"],
        );
    }
    // A pull request title is not a message of git: it is checked.
    let document = with(pull_request(), "title", json!("Merge the branch"));
    let validation = validate(&read(vec![pull_request_entry(document)]));
    assert_eq!(
        found(&validation.errors),
        [coded(codes::COMMIT_HEADER, "/title", Reason::Syntax)]
    );
}

#[test]
fn ac18_a_breaking_change_may_be_stated_in_a_footer() {
    let breaking = with(
        commit(),
        "header",
        json!("feat(core)!: drop the v1 envelope"),
    );
    let footer = with(
        breaking.clone(),
        "body",
        json!(
            "Drops it.\n\nRefs: #12\nBREAKING CHANGE: clients read v2.\nSigned-off-by: A <a@b.c>\n"
        ),
    );
    passed_with(
        &validate(&read(vec![commit_entry(footer)])),
        &["commit_header"],
    );
    let empty = with(breaking, "body", json!("Drops it.\n\nBREAKING CHANGE:\n"));
    let validation = validate(&read(vec![commit_entry(empty)]));
    assert_eq!(
        found(&validation.errors),
        [coded(codes::COMMIT_HEADER, "/body", Reason::Requires)]
    );
}

#[test]
fn a_policy_over_its_bounds_or_out_of_the_form_of_names_is_refused_by_the_schema() {
    use wayloop_schemas::validate::Policy;

    use crate::{COMMAND_INPUT, Command, Context};
    // D1 of #267: the lists are bounded and each name is a lower-case word.
    // And each name has at most 32 characters (#267, decided by the maintainer on 2026-11-25).
    let names = |n: usize| -> Vec<String> { (0..n).map(|i| format!("t{i}")).collect() };
    let longest = "a".repeat(wayloop_schemas::POLICY_NAME_MAX_CHARS);
    let mut areas = names(Policy::AREAS_MAX - 1);
    areas.push(longest.clone());
    let at_most = json!({
        "types": names(Policy::TYPES_MAX),
        "scopes": names(Policy::SCOPES_MAX),
        "areas": areas
    });
    let header = |policy: &Value| {
        json!({
            "documents": [commit_entry(with(commit(), "header", json!("t0(t1): add x")))],
            "policy": policy
        })
    };
    let envelope =
        crate::test_support::run_value(Command::Validate, &header(&at_most), Context::default());
    assert_eq!(envelope.exit_code().code(), 0, "{envelope:?}");
    let over = json!({
        "types": names(Policy::TYPES_MAX + 1),
        "scopes": names(Policy::SCOPES_MAX + 1),
        "areas": ["core", "Core", "2fa", "area:core", "", format!("{longest}a")]
    });
    let envelope =
        crate::test_support::run_value(Command::Validate, &header(&over), Context::default());
    let Some(report) = envelope.outcome().report() else {
        panic!("refused expected: {envelope:?}");
    };
    assert_eq!(
        found(&report.errors().cloned().collect::<Vec<_>>()),
        [
            (COMMAND_INPUT, "/policy/areas/1".into(), Reason::Syntax),
            (COMMAND_INPUT, "/policy/areas/2".into(), Reason::Syntax),
            (COMMAND_INPUT, "/policy/areas/3".into(), Reason::Syntax),
            (COMMAND_INPUT, "/policy/areas/4".into(), Reason::Syntax),
            (COMMAND_INPUT, "/policy/areas/5".into(), Reason::Length),
            (COMMAND_INPUT, "/policy/scopes".into(), Reason::Length),
            (COMMAND_INPUT, "/policy/types".into(), Reason::Length),
        ]
    );
    // No check of the documents runs against a refused policy.
    assert_eq!(envelope.diagnostics().checks(), []);
}

#[test]
fn a_set_without_a_pull_request_or_a_commit_reads_no_policy() {
    // A hand-over input checks no name: the default policy is not reported (R21).
    let entry = input_entry(
        wayloop_schemas::examples::handover_input(),
        InputKind::HandoverInput,
    );
    let validation = validate(&read(vec![entry]));
    assert_eq!(validation.errors, []);
    assert!(
        validation
            .defaults_applied
            .iter()
            .all(|d| d.pointer().as_str() != "/policy"),
        "{:?}",
        validation.defaults_applied
    );
}

// Links of pull requests (T18: R10; AC1 for `pull_request.invalid.yaml`, AC11, AC23) ----------

/// The pull request of the examples with `body` and `branch`, and a title of the type `docs` for
/// a branch of that type.
fn linking(body: &str, branch: &str) -> Value {
    let pull_request = with(
        with(pull_request(), "body", json!(body)),
        "branch",
        json!(branch),
    );
    if branch.starts_with("docs/") {
        return with(
            pull_request,
            "title",
            json!("docs(specs): add the brief on terminal time tracking"),
        );
    }
    pull_request
}

/// The errors of `document`, a pull request validated after the valid set of the examples.
fn after_the_examples(document: Value) -> Validation {
    let mut entries = linked(Vec::new());
    entries.push(pull_request_entry(document));
    validate(&read(entries))
}

#[test]
fn ac1_the_invalid_pull_request_is_refused_at_its_branch_with_its_body() {
    // `pull_request.invalid.yaml`: the branch names issue 11, the body links issue 12.
    let invalid = linking("Closes #12", "feat/11-record-time-entry");
    let validation = after_the_examples(invalid);
    let error = the_only_error(&validation);
    assert_eq!(
        found(&validation.errors),
        [coded(codes::PULL_REQUEST_LINK, "/branch", Reason::Conflict)]
    );
    assert_eq!(
        error.pointers(),
        Some(&[Pointer::root().join("branch"), Pointer::root().join("body")][..])
    );
    assert_eq!(error.fix(), None);
    assert_eq!(error.expected(), None);
    // The valid pull request of the examples links TASK-0001, the issue of its branch.
    passed_with(&after_the_examples(pull_request()), &["pull_request_link"]);
}

#[test]
fn ac11_a_pull_request_that_links_two_planned_tasks_is_refused_at_its_body() {
    let second = with(
        with(
            with(wayloop_schemas::examples::task(), "id", json!("TASK-0002")),
            "title",
            json!("Second task"),
        ),
        "issue",
        json!(13),
    );
    let mut entries = linked(Vec::new());
    entries.push(crate::artifacts::tests::entry(second));
    entries.push(pull_request_entry(linking(
        "Closes #12\nCloses #13\n",
        "feat/12-record-time-entry",
    )));
    let validation = validate(&read(entries));
    assert_eq!(
        found(&validation.errors),
        [coded(codes::PULL_REQUEST_LINK, "/body", Reason::Conflict)]
    );
}

#[test]
fn ac23_a_brief_closing_its_gate_issue_and_a_pull_request_closing_its_task_pass() {
    // GATE-0001 of the examples is issue 2, TASK-0001 issue 12. The pull request of a task
    // closes it, and `Refs` links only a gate issue (SPEC-0001 R10 as amended, Q3 of #515,
    // decided by the maintainer on 2026-12-24).
    for (body, branch) in [
        (
            "Adds the brief.\n\nCloses #2\n",
            "docs/2-terminal-time-brief",
        ),
        ("Refs #2\n", "docs/2-terminal-time-brief"),
        ("Closes #12\n", "feat/12-record-entry"),
    ] {
        passed_with(
            &after_the_examples(linking(body, branch)),
            &["pull_request_link"],
        );
    }
}

#[test]
fn ac23_a_task_referred_to_with_refs_only_lacks_its_closing_link() {
    let validation = after_the_examples(linking("Refs #12\n", "feat/12-record-entry"));
    assert_eq!(
        found(&validation.errors),
        [coded(codes::PULL_REQUEST_LINK, "/body", Reason::Missing)]
    );
}

#[test]
fn ac23_the_label_no_issue_waives_the_rule() {
    let waived = with(
        linking("Fixes a typo.", "docs/typo-fix"),
        "labels",
        json!(["no-issue"]),
    );
    let validation = after_the_examples(waived.clone());
    // The branch still follows its grammar; the body is not read for a link.
    assert_eq!(
        found(&validation.errors),
        [coded(codes::BRANCH_NAME, "/branch", Reason::Syntax)]
    );
    let waived = with(waived, "branch", json!("docs/1-typo-fix"));
    let validation = after_the_examples(waived);
    passed_with(&validation, &["pull_request_link"]);
    // The waiver is reported in `data.waivers` for the ledger writer (#160, decided by the
    // maintainer on 2026-11-28): the pull request comes after the documents of the examples.
    assert_eq!(
        validation.waivers,
        [Waiver {
            document: u64::try_from(linked(Vec::new()).len()).unwrap(),
            check: checks::PULL_REQUEST_LINK,
            by: WaiverSource::Label,
            name: ToolName::new("no-issue"),
        }]
    );
}

#[test]
fn a_pull_request_without_the_label_no_issue_reports_no_waiver() {
    let other = with(
        linking("Closes #12\n", "feat/12-record-entry"),
        "labels",
        json!(["bug", "No-Issue"]),
    );
    let validation = after_the_examples(other);
    passed_with(&validation, &["pull_request_link"]);
    assert_eq!(validation.waivers, []);
}

#[test]
fn every_waived_pull_request_is_reported_once_in_the_order_of_the_documents() {
    let waived = |branch: &str| {
        with(
            linking("A trivial change.", branch),
            "labels",
            json!(["no-issue", "no-issue"]),
        )
    };
    let mut entries = linked(Vec::new());
    let first = entries.len();
    entries.push(pull_request_entry(waived("docs/1-typo-fix")));
    entries.push(pull_request_entry(linking(
        "Closes #12\n",
        "feat/12-record-entry",
    )));
    entries.push(pull_request_entry(waived("docs/2-other-typo")));
    let validation = validate(&read(entries));
    passed_with(&validation, &["pull_request_link"]);
    let documents: Vec<u64> = validation.waivers.iter().map(|w| w.document).collect();
    let first = u64::try_from(first).unwrap();
    assert_eq!(documents, [first, first + 2]);
}

#[test]
fn an_issue_of_the_set_that_is_not_a_task_or_a_gate_is_refused_and_an_unknown_one_is_not() {
    // EPIC-0001 is issue 10, STORY-0001 issue 11; issue 99 is not in the set.
    for issue in [10, 11] {
        let validation = after_the_examples(linking(
            &format!("Closes #{issue}"),
            &format!("feat/{issue}-x"),
        ));
        assert_eq!(
            found(&validation.errors),
            [coded(codes::PULL_REQUEST_LINK, "/body", Reason::Enum)],
            "{issue}"
        );
        assert_eq!(validation.errors[0].expected(), None, "{issue}");
    }
    passed_with(
        &after_the_examples(linking("Closes #99", "feat/99-x")),
        &["pull_request_link"],
    );
}

/// A second task that carries issue 10, the issue of EPIC-0001.
fn task_of_the_epic_issue() -> Value {
    with(
        with(
            with(wayloop_schemas::examples::task(), "id", json!("TASK-0002")),
            "title",
            json!("Second task"),
        ),
        "issue",
        json!(10),
    )
}

/// The set of the examples with `task` at `index`, and a pull request that closes issue 10.
fn closing_the_epic_issue_with_the_task_at(index: usize) -> Vec<Value> {
    let mut entries = linked(Vec::new());
    entries.insert(
        index,
        crate::artifacts::tests::entry(task_of_the_epic_issue()),
    );
    entries.push(pull_request_entry(linking("Closes #10", "feat/10-x")));
    entries
}

#[test]
fn a_task_of_an_issue_that_an_epic_carries_makes_it_a_task_in_either_order() {
    // EPIC-0001 is issue 10; a task that carries issue 10 makes the issue one a pull request
    // may link, whether it comes after the epic or before it: the task wins, not the last entry.
    let epic = linked(Vec::new())
        .iter()
        .position(|e| e["document"]["id"] == "EPIC-0001")
        .unwrap();
    let after = closing_the_epic_issue_with_the_task_at(epic + 1);
    let before = closing_the_epic_issue_with_the_task_at(epic);
    assert_eq!(before[epic + 1]["document"]["id"], "EPIC-0001");
    assert_eq!(after[epic]["document"]["id"], "EPIC-0001");
    passed_with(&validate(&read(after)), &["pull_request_link"]);
    passed_with(&validate(&read(before)), &["pull_request_link"]);
}

#[test]
fn a_task_of_an_issue_that_a_gate_issue_carries_makes_it_a_task_in_either_order() {
    // GATE-0001 is issue 2; a task that carries issue 2 too makes it the issue of a task, whose
    // pull request closes it, whether the task comes after the gate issue or before it: `Refs`
    // alone lacks the closing link (SPEC-0001 R10 as amended, Q3 of #515, decided by the
    // maintainer on 2026-12-24; the precedence of a task, review of #515, 2026-12-25).
    let gate = linked(Vec::new())
        .iter()
        .position(|e| e["document"]["id"] == "GATE-0001")
        .unwrap();
    let task = with(task_of_the_epic_issue(), "issue", json!(2));
    for (index, at) in [(gate, gate + 1), (gate + 1, gate)] {
        let mut entries = linked(Vec::new());
        entries.insert(index, crate::artifacts::tests::entry(task.clone()));
        assert_eq!(entries[at]["document"]["id"], "GATE-0001");
        entries.push(pull_request_entry(linking("Refs #2\n", "docs/2-x")));
        assert_eq!(
            found(&validate(&read(entries)).errors),
            [coded(codes::PULL_REQUEST_LINK, "/body", Reason::Missing)]
        );
    }
}

#[test]
fn a_hand_over_gives_its_issue_no_kind() {
    // A hand-over names the issue of its work, not one of its own: an issue that only a
    // hand-over carries is not in the set, so a pull request may link it.
    let handover = wayloop_schemas::examples::handover();
    assert_eq!(handover["kind"], "handover");
    let mut rewritten = 0;
    let mut entries: Vec<Value> = linked(Vec::new())
        .into_iter()
        .map(|e| {
            if e["document"]["kind"] == "handover" {
                rewritten += 1;
                crate::artifacts::tests::entry(with(e["document"].clone(), "issue", json!(77)))
            } else {
                e
            }
        })
        .collect();
    assert_eq!(rewritten, 1);
    entries.push(pull_request_entry(linking("Closes #77", "feat/77-x")));
    passed_with(&validate(&read(entries)), &["pull_request_link"]);
}

#[test]
fn the_errors_of_a_pull_request_come_in_the_order_of_their_pointers() {
    let document = with(
        linking("No link.", "feat/11-Record"),
        "title",
        json!("feat(core): Add x"),
    );
    let validation = validate(&read(vec![pull_request_entry(document)]));
    assert_eq!(
        found(&validation.errors),
        [
            coded(codes::PULL_REQUEST_LINK, "/body", Reason::Missing),
            coded(codes::BRANCH_NAME, "/branch", Reason::Syntax),
            coded(codes::COMMIT_HEADER, "/title", Reason::Syntax),
        ]
    );
    // A branch with an error of its own still names its issue, compared after its error.
    let document = linking("Closes #12", "feat/11-Record");
    let validation = validate(&read(vec![pull_request_entry(document)]));
    assert_eq!(
        found(&validation.errors),
        [
            coded(codes::BRANCH_NAME, "/branch", Reason::Syntax),
            coded(codes::PULL_REQUEST_LINK, "/branch", Reason::Conflict),
        ]
    );
}

#[test]
fn a_body_or_a_branch_refused_by_the_schema_is_not_read_for_the_link() {
    let validation = validate(&read(vec![pull_request_entry(with(
        pull_request(),
        "body",
        json!(7),
    ))]));
    assert_eq!(
        found(&validation.errors),
        [coded(codes::ARTIFACT_SCHEMA, "/body", Reason::Type)]
    );
    let validation = validate(&read(vec![pull_request_entry(with(
        pull_request(),
        "branch",
        json!(""),
    ))]));
    assert_eq!(
        found(&validation.errors),
        [coded(codes::ARTIFACT_SCHEMA, "/branch", Reason::Length)]
    );
}
