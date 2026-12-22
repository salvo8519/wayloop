"""`.github/actions/changes`: which checks a pull request needs (#473, #510).

The script of the action runs as GitHub runs a bash step (`bash -eo pipefail`), with its own
patterns, in a throwaway repository whose `origin/main` is the base of the change.
"""

from __future__ import annotations

import os
import subprocess
from pathlib import Path
from typing import Any

import pytest
import yaml
from conftest import GIT_ENV, ROOT, git

ACTION = ROOT / ".github" / "actions" / "changes" / "action.yml"
OUTPUTS = ("code", "state", "scripts")


def step() -> dict[str, Any]:
    action = yaml.safe_load(ACTION.read_text(encoding="utf-8"))
    steps: list[dict[str, Any]] = action["runs"]["steps"]
    return next(s for s in steps if s.get("id") == "classify")


def classify(repo: Path, event: str, tmp_path: Path) -> dict[str, str]:
    classify_step = step()
    env = {
        k: v for k, v in classify_step["env"].items() if not str(v).startswith("${{")
    }  # the patterns; the event and the base come from the test
    output = tmp_path / "output"
    summary = tmp_path / "summary"
    subprocess.run(
        ["bash", "--noprofile", "--norc", "-eo", "pipefail", "-c", classify_step["run"]],
        cwd=repo,
        env={
            **os.environ,
            **GIT_ENV,
            **env,
            "EVENT": event,
            "BASE_REF": "main",
            "GITHUB_OUTPUT": str(output),
            "GITHUB_STEP_SUMMARY": str(summary),
        },
        check=True,
    )
    pairs = (line.split("=", 1) for line in output.read_text(encoding="utf-8").splitlines())
    return dict(pairs)


def change(git_repo: Path, paths: list[str]) -> Path:
    """A base commit as `origin/main`, then a commit that writes each path."""
    (git_repo / "base.txt").write_text("base\n", encoding="utf-8")
    git(git_repo, "add", "-A")
    git(git_repo, "commit", "-q", "-m", "base")
    git(git_repo, "update-ref", "refs/remotes/origin/main", "HEAD")
    for path in paths:
        target = git_repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text("changed\n", encoding="utf-8")
    if paths:
        git(git_repo, "add", "-A")
        git(git_repo, "commit", "-q", "-m", "change")
    return git_repo


@pytest.mark.parametrize(
    ("paths", "expected"),
    [
        # Documentation, roadmap and a fragment: none of the heavy checks.
        (
            ["docs/en/guides/start.md", "roadmap/roadmap.yaml", "changes/1.feature.md"],
            ("false", "false", "false"),
        ),
        (["README.md", "docs/it/index.md", ".agents/journal/2026-12-22-x.md"], ("false",) * 3),
        # Pages and templates the process tests read run them.
        (["docs/en/project/conventions.md"], ("false", "false", "true")),
        ([".agents/journal/_template.md"], ("false", "false", "true")),
        (["sprints/_template.yaml"], ("false", "false", "true")),
        (["AGENTS.md"], ("false", "false", "true")),
        # Process files that are code of the process: the hooks and the roles.
        ([".claude/hooks/format.sh"], ("false", "false", "true")),
        ([".agents/skills/release/SKILL.md"], ("false", "false", "true")),
        # Scripts and their tests.
        (["scripts/roadmap.py"], ("true", "false", "true")),
        (["tests/process/test_roadmap.py"], ("true", "false", "true")),
        # The engine outside the state machine; inside it; how it builds.
        (["crates/wayloop-core/src/naming/mod.rs"], ("true", "false", "true")),
        (["crates/wayloop-core/src/state/guards.rs"], ("true", "true", "true")),
        (["Cargo.lock"], ("true", "true", "true")),
        (["crates/wayloop-core/Cargo.toml"], ("true", "true", "true")),
        # A workflow.
        ([".github/workflows/ci.yml"], ("true", "false", "true")),
    ],
)
def test_a_pull_request_runs_the_checks_its_files_need(
    git_repo: Path, tmp_path: Path, paths: list[str], expected: tuple[str, str, str]
) -> None:
    found = classify(change(git_repo, paths), "pull_request", tmp_path)
    assert tuple(found[name] for name in OUTPUTS) == expected


def test_a_push_runs_every_check(git_repo: Path, tmp_path: Path) -> None:
    found = classify(change(git_repo, ["docs/en/guides/start.md"]), "push", tmp_path)
    assert found == dict.fromkeys(OUTPUTS, "true")


def test_a_pull_request_with_no_changed_file_runs_every_check(
    git_repo: Path, tmp_path: Path
) -> None:
    found = classify(change(git_repo, []), "pull_request", tmp_path)
    assert found == dict.fromkeys(OUTPUTS, "true")


def test_a_base_that_cannot_be_compared_runs_every_check(git_repo: Path, tmp_path: Path) -> None:
    repo = change(git_repo, ["docs/en/guides/start.md"])
    git(repo, "update-ref", "-d", "refs/remotes/origin/main")
    found = classify(repo, "pull_request", tmp_path)
    assert found == dict.fromkeys(OUTPUTS, "true")


def test_every_output_of_the_action_is_classified() -> None:
    action = yaml.safe_load(ACTION.read_text(encoding="utf-8"))
    assert tuple(action["outputs"]) == OUTPUTS
