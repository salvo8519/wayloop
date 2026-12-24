"""Rules of the roadmap file (scripts/roadmap.py), offline."""

from __future__ import annotations

import copy
from collections.abc import Callable
from pathlib import Path
from typing import Any

import _github
import pytest
import yaml

import roadmap


def data() -> dict[str, Any]:
    return copy.deepcopy(roadmap.load())


def test_committed_roadmap_is_consistent() -> None:
    assert roadmap.problems_of(data()) == []


def test_every_task_needs_a_unique_issue() -> None:
    d = data()
    first = d["milestones"][0]["epics"][0]["tasks"]
    first[1]["issue"] = first[0]["issue"]
    assert any("appears twice" in p for p in roadmap.problems_of(d))
    del first[0]["issue"]
    assert any("needs an issue" in p for p in roadmap.problems_of(d))


def test_specs_must_exist_and_be_referenced() -> None:
    d = data()
    task = d["milestones"][0]["epics"][0]["tasks"][0]
    task["spec"] = "9999"
    assert any("spec 9999 does not exist" in p for p in roadmap.problems_of(d))
    for m in d["milestones"]:
        for e in m["epics"]:
            for t in e["tasks"]:
                if t.get("spec") == "0008":
                    del t["spec"]
    assert any("spec 0008 is not referenced" in p for p in roadmap.problems_of(d))


def test_task_tags_are_label_names_of_the_plan() -> None:
    d = data()
    d["milestones"][0]["epics"][0]["tasks"][0]["tags"] = ["parallel", "urgent"]
    assert any("tags must be among" in p for p in roadmap.problems_of(d))
    planned = {lbl["name"] for lbl in d["labels"]}
    assert set(roadmap.TAGS) <= planned


def test_unknown_status_and_keys_are_refused() -> None:
    d = data()
    task = d["milestones"][0]["epics"][0]["tasks"][0]
    task["status"] = "almost"
    task["owner"] = "someone"
    problems = roadmap.problems_of(d)
    assert any("status must be" in p for p in problems)
    assert any("unknown keys" in p for p in problems)


def test_a_pull_request_must_close_a_planned_issue() -> None:
    d = data()
    task = d["milestones"][0]["epics"][0]["tasks"][0]
    planned = task["issue"]
    task["status"] = "open"
    assert any("mark its task done" in p for p in roadmap.problems_of(d, f"Closes #{planned}."))
    task["status"] = "done"
    problems = roadmap.problems_of(d, f"Summary.\n\nCloses #{planned}.")
    assert not [p for p in problems if "closes" in p]
    assert any("#99999" in p for p in roadmap.problems_of(d, "Closes #99999"))


def test_dropped_work_stays_visible_and_is_not_counted() -> None:
    d = data()
    task = d["milestones"][0]["epics"][0]["tasks"][0]
    task["status"] = "dropped"
    block = roadmap.page_block(d)
    assert "| Dropped |" in block
    assert not [p for p in roadmap.problems_of(d) if "status" in p]


def test_the_page_includes_the_generated_tables() -> None:
    """The tables are generated at build time; a change to the plan needs no page change."""
    d = data()
    d["milestones"][0]["gate"] = "A different gate."
    assert not [p for p in roadmap.problems_of(d) if "roadmap.md" in p]
    assert roadmap.INCLUDE in roadmap.PAGE.read_text(encoding="utf-8")


def test_a_page_without_the_include_is_refused(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    page = tmp_path / "roadmap.md"
    page.write_text("# Roadmap\n\nTables pasted by hand.\n", encoding="utf-8")
    monkeypatch.setattr(roadmap, "PAGE", page)
    assert any("must include the generated tables" in p for p in roadmap.problems_of(data()))


def test_write_page_produces_the_tables(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    target = tmp_path / ".generated" / "ROADMAP.md"
    monkeypatch.setattr(roadmap, "GENERATED_PAGE", target)
    d = data()
    roadmap.write_page(d)
    assert target.read_text(encoding="utf-8") == roadmap.page_block(d) + "\n"


# ---- sync, offline: GitHub issues are given as data


def github_view(d: dict[str, Any]) -> dict[int, dict[str, Any]]:
    """Issues as GitHub would report them if it agreed with the roadmap `d`."""
    issues: dict[int, dict[str, Any]] = {}
    for m, _e, t in roadmap.tasks(d):
        status = t.get("status", "open")
        issues[t["issue"]] = {
            "number": t["issue"],
            "title": t["title"],
            "state": "open" if status == "open" else "closed",
            "state_reason": "not_planned" if status == "dropped" else "completed",
            "milestone": {"title": m["title"]},
        }
    return issues


def test_sync_agrees_with_a_matching_github() -> None:
    d = data()
    drift, untriaged = roadmap.differences(copy.deepcopy(d), github_view(d))
    assert drift == [] and untriaged == []


def test_new_issue_is_pending_while_its_pull_request_is_open() -> None:
    main = data()
    branch = copy.deepcopy(main)
    epic = branch["milestones"][0]["epics"][0]
    epic["tasks"].append({"issue": 99999, "title": "New task", "status": "open"})
    issues = github_view(branch)
    drift, _ = roadmap.differences(copy.deepcopy(main), issues)
    assert [n for n, _ in drift] == [99999]
    assert roadmap.pending_in(drift, {7: (branch, set())}, issues) == {99999: 7}
    # Without the pull request the difference stands.
    assert roadmap.pending_in(drift, {}, issues) == {}


def test_new_issue_is_pending_while_a_branch_named_for_it_plans_it() -> None:
    # `roadmap.py new` runs on the branch of the issue; its pull request may open hours later.
    main = data()
    branch = copy.deepcopy(main)
    branch["milestones"][0]["epics"][0]["tasks"].append(
        {"issue": 99997, "title": "Planned on a branch", "status": "open"}
    )
    issues = github_view(branch)
    drift, _ = roadmap.differences(copy.deepcopy(main), issues)
    branches = {"feat/99997-planned-on-a-branch": branch, "feat/12-other": branch}
    assert roadmap.branch_roadmaps(drift, branches) == {
        "feat/99997-planned-on-a-branch": (branch, set())
    }
    pulls = roadmap.branch_roadmaps(drift, branches)
    assert roadmap.pending_in(drift, pulls, issues) == {99997: "feat/99997-planned-on-a-branch"}
    # A branch named for another issue does not hide the difference.
    assert roadmap.branch_roadmaps(drift, {"feat/12-other": branch}) == {}


def test_a_pull_request_that_does_not_resolve_leaves_the_difference() -> None:
    main = data()
    issues = github_view(main)
    task = main["milestones"][0]["epics"][0]["tasks"][0]
    issues[task["issue"]]["state"] = "open" if task.get("status") != "open" else "closed"
    drift, _ = roadmap.differences(copy.deepcopy(main), issues)
    assert [n for n, _ in drift] == [task["issue"]]
    unrelated = copy.deepcopy(main)
    assert roadmap.pending_in(drift, {8: (unrelated, set())}, issues) == {}


def test_issue_closed_by_an_open_pull_request_is_pending() -> None:
    # The pull request adds the task as done (check --pr-body requires it); the issue is still
    # open on GitHub until the merge closes it.
    main = data()
    branch = copy.deepcopy(main)
    branch["milestones"][0]["epics"][0]["tasks"].append(
        {"issue": 99998, "title": "Closed by the pull request", "status": "done"}
    )
    issues = github_view(branch)
    issues[99998]["state"] = "open"
    drift, _ = roadmap.differences(copy.deepcopy(main), issues)
    assert [n for n, _ in drift] == [99998]
    assert roadmap.pending_in(drift, {9: (branch, {99998})}, issues) == {99998: 9}
    # A pull request that does not close the issue leaves the difference.
    assert roadmap.pending_in(drift, {9: (branch, set())}, issues) == {}


def test_check_asks_to_mark_done_every_issue_github_closes() -> None:
    # GitHub closes an issue with any of its nine keywords, anywhere in the body.
    d = data()
    issue = d["milestones"][0]["epics"][0]["tasks"][0]["issue"]
    d["milestones"][0]["epics"][0]["tasks"][0]["status"] = "open"
    for body in (f"Fix #{issue}", f"Summary first. It resolved #{issue}."):
        assert any(
            f"closes #{issue}: mark its task done" in p for p in roadmap.problems_of(d, body)
        ), body


def test_releases_must_be_semver_and_not_decrease() -> None:
    d = data()
    d["milestones"][0]["release"] = "next"
    assert any("release X.Y.Z" in p for p in roadmap.problems_of(d))
    d = data()
    d["milestones"][0]["release"], d["milestones"][1]["release"] = (
        d["milestones"][1]["release"],
        d["milestones"][0]["release"],
    )
    assert any("must not decrease" in p for p in roadmap.problems_of(d))


def test_the_file_must_be_in_canonical_form(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    copy_of = tmp_path / "roadmap.yaml"
    copy_of.write_text(roadmap.ROADMAP.read_text(encoding="utf-8") + "\n# note\n", encoding="utf-8")
    monkeypatch.setattr(roadmap, "ROADMAP", copy_of)
    assert any("canonical form" in p for p in roadmap.problems_of(data()))


def test_a_milestone_without_epics_is_written_as_an_empty_list() -> None:
    d = data()
    d["milestones"][-1]["epics"] = []
    text = roadmap.dump(d)
    assert "    epics: []" in text
    assert yaml.safe_load(text)["milestones"][-1]["epics"] == []


def test_unknown_keys_of_the_file_milestones_and_epics_are_refused() -> None:
    d = data()
    d["notes"] = "x"
    assert any("top-level keys must be labels and milestones" in p for p in roadmap.problems_of(d))
    d = data()
    d["milestones"][0]["owner"] = "x"
    d["milestones"][0]["epics"][0]["owner"] = "x"
    problems = roadmap.problems_of(d)
    assert sum("unknown keys ['owner']" in p for p in problems) == 2


def test_a_file_that_is_not_a_mapping_is_refused(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    bad = tmp_path / "roadmap.yaml"
    bad.write_text("- a list\n", encoding="utf-8")
    monkeypatch.setattr(roadmap, "ROADMAP", bad)
    with pytest.raises(SystemExit, match="not a mapping"):
        roadmap.load()


def test_new_issue_needs_a_known_milestone_on_both_sides(monkeypatch: pytest.MonkeyPatch) -> None:
    import argparse

    args = argparse.Namespace(milestone="M9", epic="E", title="T", labels="", spec=None, body=None)
    with pytest.raises(SystemExit, match="no milestone starts with 'M9'"):
        roadmap.new_issue(args)
    monkeypatch.setattr(roadmap, "github_milestones", dict)
    args.milestone = "M0"
    args.epic = next(e["title"] for e in roadmap.load()["milestones"][0]["epics"] if e.get("issue"))
    with pytest.raises(SystemExit, match="does not exist on GitHub"):
        roadmap.new_issue(args)


def test_new_issue_refuses_an_unknown_epic() -> None:
    # 2026-11-22: an unknown epic used to be created silently without an issue, and
    # `links` then failed on main (#318). A new epic is planned with roadmap-update.
    import argparse

    args = argparse.Namespace(
        milestone="M6", epic="Performance", title="T", labels="", spec=None, body=None
    )
    with pytest.raises(SystemExit, match="no epic 'Performance' with an issue in M6"):
        roadmap.new_issue(args)


def test_new_issue_refuses_a_spec_that_is_not_a_specification_number() -> None:
    # 2026-11-25: `--spec SPEC-0001` created #339 and then failed `check`.
    import argparse

    epic = next(e["title"] for e in roadmap.load()["milestones"][0]["epics"] if e.get("issue"))
    args = argparse.Namespace(
        milestone="M0", epic=epic, title="T", labels="", spec="SPEC-0001", body=None
    )
    with pytest.raises(SystemExit, match="four-digit number"):
        roadmap.new_issue(args)


def test_new_issue_refuses_a_body_file_it_cannot_read_before_creating(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    # 2026-11-28: `--body` given as text ended in a trace (#364); it is refused by name, and
    # before GitHub is asked anything.
    import argparse

    asked: list[str] = []

    def milestones() -> dict[str, int]:
        asked.append("milestones")
        return {}

    monkeypatch.setattr(roadmap, "github_milestones", milestones)

    epic = next(e["title"] for e in roadmap.load()["milestones"][0]["epics"] if e.get("issue"))
    args = argparse.Namespace(
        milestone="M0", epic=epic, title="T", labels="", spec=None, body=tmp_path / "Some text"
    )
    with pytest.raises(SystemExit, match="Cannot read the issue body from the file"):
        roadmap.new_issue(args)
    assert asked == []


def test_edit_issue_refuses_a_body_file_it_cannot_read(tmp_path: Path) -> None:
    asked: list[str] = []
    with pytest.raises(SystemExit, match="Cannot read the issue body from the file"):
        roadmap.edit_issue(1, None, tmp_path / "Some text", api=lambda p, **_k: asked.append(p))
    assert asked == []


def test_sync_refuses_a_milestone_missing_on_github(monkeypatch: pytest.MonkeyPatch) -> None:
    d = data()
    m, _e, t = roadmap.tasks(d)[0]
    monkeypatch.setattr(roadmap, "load", lambda: d)
    monkeypatch.setattr(
        roadmap, "github_issues", lambda: {t["issue"]: {"state": "open", "milestone": None}}
    )
    monkeypatch.setattr(roadmap, "differences", lambda *a: ([], []))
    monkeypatch.setattr(roadmap, "github_milestones", dict)
    with pytest.raises(SystemExit, match=f"milestone '{m['title']}' does not exist on GitHub"):
        roadmap.sync(write=False, apply_milestones=True)


@pytest.mark.parametrize(
    "title",
    ["feat: replay the ledger", "core(state): add guards", "[FEAT] guards", "Add guards."],
)
def test_titles_state_the_outcome_without_a_type_prefix(title: str) -> None:
    d = data()
    d["milestones"][0]["epics"][0]["tasks"][0]["title"] = title
    assert any("title" in p and title in p for p in roadmap.problems_of(d))


def test_titles_of_tasks_and_epics_are_unique() -> None:
    d = data()
    first = d["milestones"][0]["epics"][0]
    first["tasks"][1]["title"] = first["tasks"][0]["title"].upper()
    assert any("same title" in p for p in roadmap.problems_of(d))
    d = data()
    d["milestones"][1]["epics"][0]["title"] = d["milestones"][0]["epics"][0]["title"]
    assert any("same title" in p for p in roadmap.problems_of(d))


def test_a_title_may_start_with_a_command_name() -> None:
    d = data()
    d["milestones"][0]["epics"][0]["tasks"][0]["title"] = "wayloop init creates a structure"
    assert [p for p in roadmap.problems_of(d) if "canonical form" not in p] == []


# ------------------------------------------------------------------------------------------
# links: how GitHub names and links the issues of the plan


def github_mirror(
    d: dict[str, Any],
) -> tuple[dict[int, Any], dict[int, set[int]], dict[int, set[int]], set[str]]:
    """A GitHub that agrees with the roadmap: issues, sub-issues, blockers and labels."""
    issues: dict[int, Any] = {}
    children: dict[int, set[int]] = {}
    for m in d["milestones"]:
        for e in m["epics"]:
            issues[e["issue"]] = {
                "title": e["title"],
                "milestone": {"title": m["title"]},
                "labels": [{"name": "epic"}],
                "body": "Epic.",
            }
            children[e["issue"]] = set()
            for t in e["tasks"]:
                issues[t["issue"]] = {
                    "title": t["title"],
                    "milestone": {"title": m["title"]},
                    "labels": [],
                    "body": f"Part of #{e['issue']}.\n\n## Outcome\nX.",
                }
                children[e["issue"]].add(t["issue"])
    return issues, children, {}, {lbl["name"] for lbl in d["labels"]}


def linked_data() -> dict[str, Any]:
    d = data()
    for k, m in enumerate(d["milestones"]):
        for j, e in enumerate(m["epics"]):
            e.setdefault("issue", 9000 + 10 * k + j)
    return d


def test_links_agree_when_github_mirrors_the_roadmap() -> None:
    d = linked_data()
    assert roadmap.link_problems(d, *github_mirror(d)) == []


@pytest.mark.parametrize(
    ("break_it", "message"),
    [
        (lambda i, c, b, lab, t, e: i[t].update(title="Other"), "title on GitHub 'Other'"),
        (lambda i, c, b, lab, t, e: i[t].update(milestone=None), "not in milestone"),
        (lambda i, c, b, lab, t, e: i[e].update(labels=[]), "missing the label 'epic'"),
        (lambda i, c, b, lab, t, e: c[e].discard(t), "not a sub-issue of its epic"),
        (
            lambda i, c, b, lab, t, e: i[t].update(body="No parent line."),
            "must start with 'Part of #",
        ),
        (
            lambda i, c, b, lab, t, e: i[t].update(body=f"Part of #{e}.\n\n## Depends on\n- #3\n"),
            "not blocked by #3",
        ),
        (
            lambda i, c, b, lab, t, e: lab.discard("epic"),
            "label 'epic' is in the roadmap but not on GitHub",
        ),
        (lambda i, c, b, lab, t, e: i.pop(t), "does not exist on GitHub"),
    ],
)
def test_each_link_rule_is_reported(break_it: Callable[..., object], message: str) -> None:
    d = linked_data()
    if not any(lbl["name"] == "epic" for lbl in d["labels"]):
        d["labels"].append({"name": "epic", "color": "000000"})
    issues, children, blockers, labels = github_mirror(d)
    epic = d["milestones"][0]["epics"][0]
    break_it(issues, children, blockers, labels, epic["tasks"][0]["issue"], epic["issue"])
    assert any(message in p for p in roadmap.link_problems(d, issues, children, blockers, labels))


def test_a_native_dependency_satisfies_the_depends_on_section() -> None:
    d = linked_data()
    issues, children, blockers, labels = github_mirror(d)
    epic = d["milestones"][0]["epics"][0]
    task = epic["tasks"][0]["issue"]
    issues[task]["body"] = f"Part of #{epic['issue']}.\n\n## Depends on\n- #3 (the ledger)\n- #4\n"
    blockers[task] = {3, 4}
    assert roadmap.link_problems(d, issues, children, blockers, labels) == []
    assert roadmap.depends_on("## Depends on\n- #3 (x)\n- #4\n\n## Next\n- #5") == [3, 4]
    body = "See #4.\n\n## Depends on\n- #7\n- #9 (the ledger)\n\n## Definition of done\n- #5"
    assert roadmap.depends_on(body) == [7, 9]
    assert roadmap.depends_on("No heading, #3") == []


def _unplanned(created_at: str) -> tuple[list[tuple[int, str]], dict[int, dict[str, Any]]]:
    main = data()
    issues = github_view(main)
    issues[99997] = {
        "number": 99997,
        "title": "Just created",
        "state": "open",
        "milestone": {"title": main["milestones"][0]["title"]},
        "created_at": created_at,
    }
    drift, _ = roadmap.differences(copy.deepcopy(main), issues)
    return drift, issues


def test_issue_created_moments_ago_is_within_the_grace_period() -> None:
    now = roadmap.parse_time("2026-11-19T22:00:00Z")
    drift, issues = _unplanned("2026-11-19T21:55:00Z")
    assert [n for n, _ in drift] == [99997]
    assert roadmap.recently_created(drift, issues, now) == {99997}


def test_issue_created_hours_ago_is_a_difference() -> None:
    now = roadmap.parse_time("2026-11-19T22:00:00Z")
    drift, issues = _unplanned("2026-11-19T20:00:00Z")
    assert roadmap.recently_created(drift, issues, now) == set()


def test_an_issue_without_a_creation_time_is_never_in_the_grace_period() -> None:
    now = roadmap.parse_time("2026-11-19T22:00:00Z")
    drift, issues = _unplanned("2026-11-19T21:55:00Z")
    del issues[99997]["created_at"]
    assert roadmap.recently_created(drift, issues, now) == set()


def _open_issue(n: int, login: str, labels: list[str]) -> dict[str, Any]:
    return {
        "number": n,
        "title": f"Issue {n}",
        "state": "open",
        "milestone": None,
        "user": {"login": login},
        "labels": [{"name": label} for label in labels],
    }


def test_reports_of_the_automation_are_not_untriaged() -> None:
    d = data()
    issues = github_view(d)
    issues[99990] = _open_issue(99990, "github-actions[bot]", ["bug"])
    issues[99991] = _open_issue(99991, "github-actions[bot]", ["maintenance"])
    issues[99992] = _open_issue(99992, "someone", ["bug"])
    _, untriaged = roadmap.differences(copy.deepcopy(d), issues)
    assert [u.split()[0] for u in untriaged] == ["#99992"]


# ------------------------------------------------------------------------------------------
# edit: the only way the title or body of a planned issue changes (#312)


class FakeApi:
    """GitHub for `roadmap.edit_issue`: one issue to read, every write recorded.

    By default the issue is already linked as the plan says (its milestone, a sub-issue of its
    epic); `linked=False` gives an issue opened outside `new`, with neither.
    """

    def __init__(self, issue: dict[str, Any], *, linked: bool = True) -> None:
        found = roadmap.planned_item(roadmap.load(), issue["number"])
        self.milestone = found[2] if found else "M0"
        self.issue = {"id": 7000 + issue["number"], **issue}
        if linked:
            self.issue.setdefault("milestone", {"title": self.milestone})
        self.children = [{"number": issue["number"]}] if linked else []
        self.writes: list[tuple[str, str, dict[str, Any] | None]] = []

    def __call__(
        self, path: str, *, method: str = "GET", payload: dict[str, Any] | None = None
    ) -> Any:
        if method == "GET":
            if "/milestones?" in path:
                return [{"title": self.milestone, "number": 3}] if path.endswith("page=1") else []
            if "/sub_issues?" in path:
                return self.children if path.endswith("page=1") else []
            return self.issue
        self.writes.append((path, method, payload))
        return {**self.issue, **(payload or {})}


@pytest.fixture
def planned(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> dict[str, Any]:
    """A roadmap file of its own, with an epic issue, and the first task of that epic."""
    d = linked_data()
    target = tmp_path / "roadmap.yaml"
    target.write_text(roadmap.dump(d), encoding="utf-8")
    monkeypatch.setattr(roadmap, "ROADMAP", target)
    monkeypatch.setattr(roadmap, "GENERATED_PAGE", tmp_path / ".generated" / "ROADMAP.md")
    epic = d["milestones"][0]["epics"][0]
    return {"epic": epic["issue"], "task": epic["tasks"][0]}


def body_file(tmp_path: Path, text: str) -> Path:
    path = tmp_path / "body.md"
    path.write_text(text, encoding="utf-8")
    return path


def test_parent_line_has_one_source() -> None:
    assert roadmap.parent_line(18) == "Part of #18."
    assert roadmap.with_parent("## Outcome\nX.\n", 18) == "Part of #18.\n\n## Outcome\nX."
    assert (
        roadmap.with_parent("Part of #18.\n\n## Outcome\nX.", 18)
        == "Part of #18.\n\n## Outcome\nX."
    )
    # A parent line of another epic (the task moved) is replaced, never doubled.
    assert roadmap.with_parent("Part of #7.\n\nX.", 18) == "Part of #18.\n\nX."
    assert roadmap.with_parent("Epic body.", None) == "Epic body."


def test_edit_restores_the_parent_line_dropped_from_a_new_body(
    planned: dict[str, Any], tmp_path: Path
) -> None:
    number, epic = planned["task"]["issue"], planned["epic"]
    api = FakeApi({"number": number, "title": planned["task"]["title"], "body": "Old."})
    # The exact mistake of 2026-11-20: a new body written without its parent line.
    assert roadmap.edit_issue(number, None, body_file(tmp_path, "## Outcome\nNew.\n"), api) == 0
    assert api.writes == [
        (
            f"repos/{roadmap.REPO}/issues/{number}",
            "PATCH",
            {"body": f"Part of #{epic}.\n\n## Outcome\nNew."},
        )
    ]


def test_edit_of_the_title_alone_repairs_a_missing_parent_line(planned: dict[str, Any]) -> None:
    task = planned["task"]
    api = FakeApi({"number": task["issue"], "title": task["title"], "body": "No parent."})
    assert roadmap.edit_issue(task["issue"], "A clearer outcome", None, api) == 0
    payload = api.writes[0][2] or {}
    assert payload == {
        "title": "A clearer outcome",
        "body": f"Part of #{planned['epic']}.\n\nNo parent.",
    }
    # The roadmap entry follows the title in the same run.
    saved = roadmap.load()
    assert any(t["title"] == "A clearer outcome" for _m, _e, t in roadmap.tasks(saved))
    assert roadmap.ROADMAP.read_text(encoding="utf-8") == roadmap.dump(saved)


def test_edit_writes_nothing_when_nothing_changes(planned: dict[str, Any]) -> None:
    task = planned["task"]
    body = f"Part of #{planned['epic']}.\n\nSame."
    api = FakeApi({"number": task["issue"], "title": task["title"], "body": body})
    before = roadmap.ROADMAP.read_text(encoding="utf-8")
    assert roadmap.edit_issue(task["issue"], task["title"], None, api) == 0
    assert api.writes == []
    assert roadmap.ROADMAP.read_text(encoding="utf-8") == before


def test_edit_of_an_epic_keeps_its_body_without_a_parent_line(
    planned: dict[str, Any], tmp_path: Path
) -> None:
    epic = planned["epic"]
    title = roadmap.load()["milestones"][0]["epics"][0]["title"]
    api = FakeApi({"number": epic, "title": title, "body": "Old."})
    assert roadmap.edit_issue(epic, None, body_file(tmp_path, "New epic body.\n"), api) == 0
    assert api.writes[0][2] == {"body": "New epic body."}
    # A title different on GitHub goes back to the one of the plan only with `--title`.
    api = FakeApi({"number": epic, "title": "Renamed by hand", "body": "New epic body."})
    assert roadmap.edit_issue(epic, title, body_file(tmp_path, "New epic body.\n"), api) == 0
    assert api.writes[0][2] == {"title": title}


def test_edit_without_a_title_never_writes_one(
    planned: dict[str, Any], capsys: pytest.CaptureFixture[str]
) -> None:
    # #458: run from a checkout behind origin/main, `edit 54` set the old title of the file on
    # GitHub again. Without `--title` the title is reported, never written.
    task = planned["task"]
    body = f"Part of #{planned['epic']}.\n\nSame."
    api = FakeApi({"number": task["issue"], "title": "A newer title", "body": body})
    assert roadmap.edit_issue(task["issue"], None, None, api) == 0
    assert api.writes == []
    err = capsys.readouterr().err
    assert "'A newer title'" in err
    assert f"'{task['title']}'" in err
    assert f"roadmap.py edit {task['issue']} --title" in err


@pytest.mark.parametrize(
    ("number", "title", "message"),
    [
        (99999, "Anything", "#99999 is not in the roadmap"),
        (None, "feat: a type prefix", "without a type prefix"),
        (None, "A full stop.", "without a type prefix or a full stop"),
    ],
)
def test_edit_refuses_before_writing(
    planned: dict[str, Any], number: int | None, title: str | None, message: str
) -> None:
    task = planned["task"]
    api = FakeApi({"number": task["issue"], "title": task["title"], "body": ""})
    before = roadmap.ROADMAP.read_text(encoding="utf-8")
    with pytest.raises(SystemExit, match=message):
        roadmap.edit_issue(number or task["issue"], title, None, api)
    assert api.writes == []
    assert roadmap.ROADMAP.read_text(encoding="utf-8") == before


def test_edit_refuses_a_title_another_task_already_has(planned: dict[str, Any]) -> None:
    d = roadmap.load()
    other = roadmap.tasks(d)[1][2]["title"]
    task = planned["task"]
    api = FakeApi({"number": task["issue"], "title": task["title"], "body": ""})
    with pytest.raises(SystemExit, match="same title"):
        roadmap.edit_issue(task["issue"], other, None, api)
    assert api.writes == []


def test_links_reports_an_epic_without_an_issue_instead_of_failing(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    d = data()
    epic = d["milestones"][0]["epics"][0]
    del epic["issue"]
    issues, _children, _blockers, _labels = github_mirror(data())
    monkeypatch.setattr(roadmap, "load", lambda: d)
    monkeypatch.setattr(roadmap, "github_issues", lambda: issues)
    monkeypatch.setattr(_github, "pages", lambda path, **_k: [])
    assert roadmap.links() == 1
    assert f"epic '{epic['title']}' has no issue on GitHub" in capsys.readouterr().out


def test_check_reports_a_pull_request_body_file_it_cannot_read(tmp_path: Path) -> None:
    # `--pr-body` names a file; a body given as text is a missing file, reported, not a trace.
    missing = tmp_path / "Closes #1"
    with pytest.raises(SystemExit, match="Cannot read the pull request body"):
        roadmap.check(missing)


def test_edit_alone_adopts_an_issue_opened_outside_new(planned: dict[str, Any]) -> None:
    # #387: a report of the workflows, planned as a task by hand, had no milestone, no parent
    # line and no parent; the scheduled `links` check failed on main until it was repaired.
    task, epic = planned["task"], planned["epic"]
    api = FakeApi(
        {"number": task["issue"], "title": task["title"], "body": "Report."}, linked=False
    )
    assert roadmap.edit_issue(task["issue"], None, None, api) == 0
    assert api.writes == [
        (
            f"repos/{roadmap.REPO}/issues/{task['issue']}",
            "PATCH",
            {"body": f"Part of #{epic}.\n\nReport.", "milestone": 3},
        ),
        (
            f"repos/{roadmap.REPO}/issues/{epic}/sub_issues",
            "POST",
            {"sub_issue_id": 7000 + task["issue"], "replace_parent": True},
        ),
    ]
    # A second run finds it in line and writes nothing.
    linked = FakeApi(
        {"number": task["issue"], "title": task["title"], "body": f"Part of #{epic}.\n\nReport."}
    )
    assert roadmap.edit_issue(task["issue"], None, None, linked) == 0
    assert linked.writes == []


def test_edit_refuses_a_milestone_missing_on_github(planned: dict[str, Any]) -> None:
    task = planned["task"]
    api = FakeApi({"number": task["issue"], "title": task["title"], "body": ""}, linked=False)
    api.milestone = "Another"
    with pytest.raises(SystemExit, match="does not exist on GitHub"):
        roadmap.edit_issue(task["issue"], None, None, api)
    assert api.writes == []
