"""Every job that runs on a pull request stops within the budget of the checks (ADR 0033 C1).

Without `timeout-minutes` a stuck job runs for the six hours GitHub allows and holds the pull
request. The cap is twice the budget of about ten minutes, a margin for a cold cache.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import yaml

WORKFLOWS = Path(__file__).resolve().parents[2] / ".github" / "workflows"
CAP_MINUTES = 20
# Jobs that write rather than check, started on demand by a label: they gate nothing.
WRITERS = {("claude-docs.yml", "docs")}


def pull_request_jobs(directory: Path) -> list[tuple[str, str, dict[str, Any]]]:
    jobs = []
    for path in sorted(directory.glob("*.yml")):
        workflow = yaml.safe_load(path.read_text(encoding="utf-8"))
        triggers = workflow.get(True, workflow.get("on"))
        names = triggers if isinstance(triggers, (dict, list)) else [triggers]
        if "pull_request" in names or "pull_request_target" in names:
            jobs += [(path.name, job_id, job) for job_id, job in workflow["jobs"].items()]
    return jobs


def problems(directory: Path) -> list[str]:
    found = []
    for name, job_id, job in pull_request_jobs(directory):
        minutes = job.get("timeout-minutes")
        if minutes is None:
            found.append(f"{name}: job {job_id} has no timeout-minutes")
        elif (name, job_id) not in WRITERS and minutes > CAP_MINUTES:
            found.append(f"{name}: job {job_id} has {minutes} minutes, above {CAP_MINUTES}")
    return found


def test_every_pull_request_job_stops_within_the_cap() -> None:
    assert problems(WORKFLOWS) == []


def test_a_job_without_a_timeout_or_above_the_cap_is_refused(tmp_path: Path) -> None:
    (tmp_path / "x.yml").write_text(
        "on: pull_request\njobs:\n"
        "  a:\n    runs-on: ubuntu-latest\n    steps: []\n"
        "  b:\n    runs-on: ubuntu-latest\n    timeout-minutes: 45\n    steps: []\n"
        "  c:\n    runs-on: ubuntu-latest\n    timeout-minutes: 5\n    steps: []\n",
        encoding="utf-8",
    )
    (tmp_path / "y.yml").write_text(
        "on: push\njobs:\n  d:\n    runs-on: ubuntu-latest\n    steps: []\n", encoding="utf-8"
    )
    assert problems(tmp_path) == [
        "x.yml: job a has no timeout-minutes",
        "x.yml: job b has 45 minutes, above 20",
    ]


def test_every_job_of_every_workflow_declares_a_timeout() -> None:
    # Scheduled and reporting jobs too: the inventory of conventions.md states that every job
    # declares one, and no wait of the repository is unbounded (ADR 0033).
    missing = []
    for path in sorted(WORKFLOWS.glob("*.yml")):
        workflow = yaml.safe_load(path.read_text(encoding="utf-8"))
        missing += [
            f"{path.name}: {job_id}"
            for job_id, job in workflow["jobs"].items()
            if job.get("timeout-minutes") is None
        ]
    assert missing == []
