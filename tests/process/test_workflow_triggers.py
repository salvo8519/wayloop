"""No workflow of the repository uses `pull_request_target` (#444).

GitHub Actions blocks `pull_request_target` by default in public repositories since 2026-12-02,
unless an Actions event policy allows it: a workflow that uses it fails at startup, reports no
check and leaves every required check it carries missing. The repository needs no such
privileged trigger, so none may come back without a deliberate change of this test.
"""

from pathlib import Path

import yaml

WORKFLOWS = Path(__file__).resolve().parents[2] / ".github" / "workflows"
BLOCKED = "pull_request_target"


def triggers(path: Path) -> list[str]:
    workflow = yaml.safe_load(path.read_text(encoding="utf-8"))
    # PyYAML reads the key `on` as the boolean True.
    found = workflow.get(True, workflow.get("on"))
    if isinstance(found, str):
        return [found]
    return list(found)


def test_no_workflow_uses_pull_request_target() -> None:
    offenders = [path.name for path in sorted(WORKFLOWS.glob("*.yml")) if BLOCKED in triggers(path)]
    assert offenders == [], f"{BLOCKED} is blocked by default on GitHub: {offenders}"


def test_the_check_reads_a_workflow_that_uses_it(tmp_path: Path) -> None:
    workflow = tmp_path / "w.yml"
    workflow.write_text("on:\n  pull_request_target:\n    types: [opened]\njobs: {}\n")
    assert BLOCKED in triggers(workflow)
