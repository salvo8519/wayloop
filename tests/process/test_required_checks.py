"""The status checks required on main stay in step with the workflows and the ruleset."""

from __future__ import annotations

from pathlib import Path

import required_checks as rc
import yaml

WORKFLOW = """
name: CI
on:
  push:
    branches: [main]
  pull_request:
jobs:
  rust:
    name: Rust · MSRV 1.88
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
  python:
    name: Python ${{ matrix.python }} · ${{ matrix.os }}
    runs-on: ${{ matrix.os }}
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest]
        python: ["3.12", "3.15"]
        exclude:
          - {os: windows-latest, python: "3.12"}
    steps: [{run: "true"}]
  deploy:
    name: Deploy
    if: github.event_name != 'pull_request'
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
"""

FILTERED = """
name: Docs
on:
  pull_request:
    paths: ["docs/**"]
jobs:
  build:
    name: Build docs
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
"""


def workflows(tmp_path: Path) -> Path:
    (tmp_path / "ci.yml").write_text(WORKFLOW, encoding="utf-8")
    (tmp_path / "docs.yml").write_text(FILTERED, encoding="utf-8")
    return tmp_path


def test_matrix_names_are_expanded(tmp_path: Path) -> None:
    produced = rc.produced_on_pull_requests(workflows(tmp_path))
    assert {"Python 3.12 · ubuntu-latest", "Python 3.15 · ubuntu-latest"} <= set(produced)
    assert "Python 3.15 · windows-latest" in produced
    assert "Python 3.12 · windows-latest" not in produced  # excluded


def test_jobs_that_never_run_on_pull_requests_do_not_count(tmp_path: Path) -> None:
    produced = rc.produced_on_pull_requests(workflows(tmp_path))
    assert "Deploy" not in produced
    assert "Build docs" not in produced  # path filter: skipped on some pull requests


def test_a_renamed_job_is_reported(tmp_path: Path) -> None:
    produced = rc.produced_on_pull_requests(workflows(tmp_path))
    problems = rc.check(["Rust · MSRV 1.86", "Python 3.15 · ubuntu-latest"], produced)
    assert len(problems) == 1 and "Rust · MSRV 1.86" in problems[0]


def test_duplicates_are_reported() -> None:
    problems = rc.check(["Area labels", "Area labels"], {"Area labels": "pr.yml"})
    assert problems == ["'Area labels' is listed more than once"]


def test_comparison_with_the_ruleset() -> None:
    assert rc.compare(["A", "B"], {"A", "B"}) == []
    problems = rc.compare(["A", "B"], {"A", "C"})
    assert any("'B' is listed but the ruleset does not require it" in p for p in problems)
    assert any("'C' is required by the ruleset but missing" in p for p in problems)


def test_the_committed_list_matches_the_workflows() -> None:
    assert rc.check(rc.required(), rc.produced_on_pull_requests()) == []


def test_a_required_check_validates_the_artifacts_of_the_repository() -> None:
    # SPEC-0001 T19: `just validate` runs in a job the ruleset requires, so a pull request that
    # breaks an artifact of the repository cannot be merged.
    workflow = yaml.safe_load((rc.WORKFLOWS / "ci.yml").read_text(encoding="utf-8"))
    required = set(rc.required())
    gates = [
        job.get("name", job_id)
        for job_id, job in workflow["jobs"].items()
        if job.get("name", job_id) in required
        and any("just validate" in str(step.get("run", "")) for step in job.get("steps", []))
    ]
    assert gates, "no required job of ci.yml runs `just validate`"
