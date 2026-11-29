"""The gate of a pull request before it is opened (scripts/pr_gate.py), without the network."""

from __future__ import annotations

import re
import shutil
import subprocess
import tomllib
from collections.abc import Sequence
from pathlib import Path
from typing import Any

import _git
import _github
import _labels
import pr_gate
import pytest
import yaml
from conftest import ROOT

BRANCH = "chore/388-pr-gate"
TITLE = "chore(scripts): check a pull request before it is opened"


def body_file(tmp_path: Path, text: str) -> Path:
    path = tmp_path / "body.md"
    path.write_text(text, encoding="utf-8")
    return path


# ---- the release fragment rule


@pytest.mark.parametrize(
    ("paths", "needed"),
    [
        (["crates/wayloop-core/src/lib.rs"], True),
        (["docs/en/index.md", "schemas/events/x/v1.json"], True),
        (["crates/wayloop-core/tests/cases.rs", "crates/wayloop-cli/Cargo.toml"], False),
        (["docs/en/index.md", "scripts/pr_gate.py"], False),
        (["crates/src/lib.rs", "xschemas/a.json"], False),
        ([], False),
    ],
)
def test_user_facing_paths_need_a_fragment(paths: list[str], needed: bool) -> None:
    assert (pr_gate.first_user_facing(paths) is not None) is needed


def test_ci_states_the_fragment_rule_only_through_the_gate() -> None:
    """CI calls the gate for the fragment rule instead of a copy of its pattern."""
    workflow = yaml.safe_load((ROOT / ".github" / "workflows" / "ci.yml").read_text("utf-8"))
    steps = workflow["jobs"]["checks"]["steps"]
    fragment = [s for s in steps if "pr_gate.py fragment" in s.get("run", "")]
    assert len(fragment) == 1
    assert _labels.NO_RELEASE_NOTE in fragment[0]["if"]
    assert not any("towncrier check" in s.get("run", "") for s in steps)


def test_a_waived_fragment_reads_no_change(monkeypatch: pytest.MonkeyPatch) -> None:
    read: list[str] = []

    def changed(base: str, **_: Any) -> list[str]:
        read.append(base)
        return []

    monkeypatch.setattr(_git, "changed", changed)
    assert pr_gate.fragment_problems("origin/main", [_labels.NO_RELEASE_NOTE]) == []
    assert read == []  # the label waives the rule before any diff


def test_fragment_runs_towncrier_only_for_user_facing_changes(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    calls: list[Sequence[str]] = []

    def run(command: Sequence[str], **_: Any) -> int:
        calls.append(command)
        return 1

    monkeypatch.setattr(pr_gate, "run", run)
    monkeypatch.setattr(_git, "changed", lambda *_, **__: ["docs/en/index.md"])
    assert pr_gate.fragment_problems("origin/main", []) == []
    assert calls == []

    monkeypatch.setattr(
        _git, "changed", lambda *_, **__: ["crates/wayloop-core/src/a.rs", "schemas/b"]
    )
    problems = pr_gate.fragment_problems("origin/main", [])
    assert calls[0][-4:] == ["towncrier", "check", "--compare-with", "origin/main"]
    assert len(problems) == 1
    assert "crates/wayloop-core/src/a.rs" in problems[0]
    assert "schemas/b" not in problems[0]  # the first path, never the whole list
    assert _labels.NO_RELEASE_NOTE in problems[0]


# ---- conventions and roadmap, through the functions of their own scripts


def test_conventions_read_title_branch_and_body() -> None:
    assert pr_gate.conventions_problems(TITLE, BRANCH, "Closes #388", []) == []
    problems = pr_gate.conventions_problems("Check a PR.", BRANCH, "Refs #1", [])
    assert any(p.startswith("title:") for p in problems)
    assert any("#388" in p for p in problems)


def test_roadmap_refuses_a_closing_keyword_for_an_issue_outside_the_plan() -> None:
    body = "Summary: this fixes #987654 in passing.\n\nCloses #388"
    problems = pr_gate.roadmap_problems(body)
    assert any("#987654" in p and "not in the roadmap" in p for p in problems)


# ---- Clippy and the pinned toolchain


def test_pinned_toolchain_is_read_from_its_file() -> None:
    assert (
        pr_gate.pinned_toolchain()
        == tomllib.loads((ROOT / "rust-toolchain.toml").read_text(encoding="utf-8"))["toolchain"][
            "channel"
        ]
    )


@pytest.mark.parametrize(
    ("environment", "installed", "use", "says"),
    [
        (None, ["1.100.0-x86_64-unknown-linux-gnu", "stable-x (default)"], None, None),
        ("1.100.0", [], None, None),
        ("1.97.0", ["1.97.0-x"], None, "RUSTUP_TOOLCHAIN=1.97.0"),
        (None, ["stable-x86_64 (default)", "1.97.0-x"], "stable-x86_64", "not installed"),
        (None, ["1.97.0-x"], "1.97.0-x", "not installed"),
        (None, ["1.100.01-x"], "1.100.01-x", "not installed"),
        (None, [], None, "no toolchain"),
        (None, None, None, "rustup is not installed"),
    ],
)
def test_clippy_toolchain_says_when_it_is_not_the_pinned_one(
    environment: str | None, installed: list[str] | None, use: str | None, says: str | None
) -> None:
    toolchain, note = pr_gate.clippy_toolchain("1.100.0", environment, installed)
    assert toolchain == use
    if says is None:
        assert note is None
    else:
        assert note is not None
        assert says in note
        assert "1.100.0" in note


def test_clippy_reports_the_toolchain_it_ran_with(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    seen: list[dict[str, str] | None] = []

    def run(command: Sequence[str], env: dict[str, str] | None = None) -> int:
        seen.append(env)
        return 0 if "clippy" in command else 1

    monkeypatch.setattr(pr_gate, "run", run)
    monkeypatch.delenv("RUSTUP_TOOLCHAIN", raising=False)
    monkeypatch.setattr(shutil, "which", lambda _: "/usr/bin/rustup")
    monkeypatch.setattr(pr_gate, "installed_toolchains", lambda: ["stable-x (default)"])
    assert pr_gate.clippy_problems() == []
    out = capsys.readouterr().out
    assert "Note:" in out
    assert "stable-x" in out
    assert seen[-1] is not None
    assert seen[-1]["RUSTUP_TOOLCHAIN"] == "stable-x"


def test_clippy_failure_names_the_command(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(pr_gate, "run", lambda command, env=None: 101)
    monkeypatch.setenv("RUSTUP_TOOLCHAIN", pr_gate.pinned_toolchain())
    problems = pr_gate.clippy_problems()
    assert problems
    assert " ".join(pr_gate.CLIPPY) in problems[0]


def test_clippy_command_is_the_one_of_ci_and_the_justfile() -> None:
    command = " ".join(pr_gate.CLIPPY)
    assert f"run: {command}" in (ROOT / ".github" / "workflows" / "ci.yml").read_text("utf-8")
    assert command in (ROOT / "justfile").read_text(encoding="utf-8")


# ---- the order of the steps


def test_check_runs_the_steps_in_order_and_stops_at_the_first_failure(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    ran: list[str] = []

    def step(name: str, problems: list[str]) -> Any:
        def run(*_: Any) -> list[str]:
            ran.append(name)
            return problems

        return run

    monkeypatch.setattr(pr_gate, "conventions_problems", step("conventions", []))
    monkeypatch.setattr(pr_gate, "roadmap_problems", step("roadmap", []))
    monkeypatch.setattr(pr_gate, "fragment_problems", step("fragment", ["no fragment"]))
    monkeypatch.setattr(pr_gate, "clippy_problems", step("clippy", []))
    assert not pr_gate.check(TITLE, BRANCH, "Closes #388", "origin/main", [])
    assert ran == ["conventions", "roadmap", "fragment"]
    out = capsys.readouterr().out
    assert "no fragment" in out
    assert "Release note fragment" in out

    ran.clear()
    monkeypatch.setattr(pr_gate, "fragment_problems", step("fragment", []))
    assert pr_gate.check(TITLE, BRANCH, "Closes #388", "origin/main", [])
    assert ran == ["conventions", "roadmap", "fragment", "clippy"]


# ---- open and update


def recorder(calls: list[tuple[Any, ...]]) -> Any:
    """A `check` that passes and records its arguments."""

    def check(*args: Any) -> bool:
        calls.append(args)
        return True

    return check


@pytest.fixture
def github(monkeypatch: pytest.MonkeyPatch) -> list[tuple[str, str, Any]]:
    """Calls of the REST API, recorded; nothing reaches the network."""
    calls: list[tuple[str, str, Any]] = []

    def api(path: str, *, method: str = "GET", payload: Any = None, **_: Any) -> Any:
        calls.append((method, path, payload))
        if method == "GET":
            return {
                "title": TITLE,
                "head": {"ref": BRANCH},
                "base": {"ref": "main"},
                "labels": [{"name": "area:scripts"}],
            }
        return {"number": 400, "html_url": "https://github.com/o/r/pull/400"}

    monkeypatch.setattr(_github, "api", api)
    monkeypatch.setattr(_github, "repository", lambda: "o/r")
    monkeypatch.setattr(pr_gate, "current_branch", lambda: BRANCH)
    monkeypatch.setattr(pr_gate, "publish_problems", lambda branch: [])
    return calls


def test_open_sends_nothing_when_the_check_fails(
    github: list[tuple[str, str, Any]], monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    monkeypatch.setattr(pr_gate, "check", lambda *_: False)
    code = pr_gate.main(["open", "--title", TITLE, "--body", str(body_file(tmp_path, "x"))])
    assert code == 1
    assert github == []


def test_open_creates_the_pull_request_after_the_check(
    github: list[tuple[str, str, Any]], monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    checked: list[tuple[Any, ...]] = []
    monkeypatch.setattr(pr_gate, "check", recorder(checked))
    body = body_file(tmp_path, "Closes #388\n")
    argv = ["open", "--title", TITLE, "--body", str(body), "--label", "no-release-note"]
    assert pr_gate.main(argv) == 0
    assert checked == [(TITLE, BRANCH, "Closes #388\n", "origin/main", ["no-release-note"])]
    assert github[0] == (
        "POST",
        "repos/o/r/pulls",
        {"title": TITLE, "head": BRANCH, "base": "main", "body": "Closes #388\n", "draft": False},
    )
    assert github[1] == ("POST", "repos/o/r/issues/400/labels", {"labels": ["no-release-note"]})


def test_open_refuses_an_unpublished_branch(
    github: list[tuple[str, str, Any]], monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    monkeypatch.setattr(pr_gate, "check", lambda *_: True)
    monkeypatch.setattr(pr_gate, "publish_problems", lambda branch: ["push it"])
    code = pr_gate.main(["open", "--title", TITLE, "--body", str(body_file(tmp_path, "x"))])
    assert code == 1
    assert github == []


def test_update_checks_the_pull_request_as_it_will_be(
    github: list[tuple[str, str, Any]], monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    checked: list[tuple[Any, ...]] = []
    monkeypatch.setattr(pr_gate, "check", recorder(checked))
    body = body_file(tmp_path, "Closes #388\n")
    assert pr_gate.main(["update", "--number", "400", "--body", str(body)]) == 0
    assert checked == [(TITLE, BRANCH, "Closes #388\n", "origin/main", ["area:scripts"])]
    assert github[-1] == ("PATCH", "repos/o/r/pulls/400", {"body": "Closes #388\n"})


def test_update_refuses_the_pull_request_of_another_branch(
    github: list[tuple[str, str, Any]], monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    monkeypatch.setattr(pr_gate, "current_branch", lambda: "chore/1-other")
    monkeypatch.setattr(pr_gate, "check", lambda *_: True)
    body = body_file(tmp_path, "x")
    assert pr_gate.main(["update", "--number", "400", "--body", str(body)]) == 1
    assert [c[0] for c in github] == ["GET"]


def test_publish_problems_read_the_working_tree_and_the_remote(
    git_repo: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def git(*args: str) -> None:
        subprocess.run(["git", *args], cwd=git_repo, check=True, capture_output=True)

    git("-c", "user.name=t", "-c", "user.email=t@e", "commit", "-q", "--allow-empty", "-m", "a")
    monkeypatch.setattr(_git, "ROOT", git_repo)
    monkeypatch.setattr(pr_gate, "ROOT", git_repo)
    problems = pr_gate.publish_problems("main")
    assert any("git push -u origin HEAD" in p for p in problems)
    git("update-ref", "refs/remotes/origin/main", "HEAD")
    assert pr_gate.publish_problems("main") == []
    (git_repo / "new.txt").write_text("x", encoding="utf-8")
    problems = pr_gate.publish_problems("main")
    assert any("new.txt" in p for p in problems)


def test_the_body_is_a_file(tmp_path: Path) -> None:
    with pytest.raises(SystemExit, match="Cannot read the pull request body"):
        pr_gate.main(["check", "--title", TITLE, "--body", str(tmp_path / "Closes #388")])


def test_documented_in_the_commands_of_agents_md() -> None:
    agents = (ROOT / "AGENTS.md").read_text(encoding="utf-8")
    assert re.search(r"`uv run just pr check", agents)
