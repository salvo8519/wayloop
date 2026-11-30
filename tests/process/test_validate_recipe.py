"""`just validate`: the artifacts of a project checked by `wayloop validate` (SPEC-0001 T19).

The recipe builds the command line interface and runs it at the root of a project; a non-zero
exit code of the envelope fails the recipe. The fixtures are projects of two plan items, a
milestone and an epic, whose link to the milestone resolves or not (SPEC-0001 R3).
"""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

import pytest
from conftest import ROOT

needs_tools = pytest.mark.skipif(
    shutil.which("cargo") is None or shutil.which("just") is None,
    reason="cargo or just is not installed",
)

MILESTONE = """kind: milestone
schema_version: 1
id: M1
title: Time entries
status: draft
gate: A user records, lists and exports the entries of a month offline.
"""


def epic(milestone: str) -> str:
    return f"""kind: epic
schema_version: 1
id: EPIC-0001
title: Time entries are recorded from the terminal
status: draft
milestone: {milestone}
outcome: A user records a time entry with one command and lists the entries of a day.
area: core
"""


def project(tmp_path: Path, milestone: str) -> Path:
    items = tmp_path / "plan" / "items"
    items.mkdir(parents=True)
    (items / "M1.yaml").write_text(MILESTONE, encoding="utf-8")
    (items / "EPIC-0001.yaml").write_text(epic(milestone), encoding="utf-8")
    return tmp_path


def validate(root: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["just", "validate", str(root)],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )


@needs_tools
def test_the_recipe_passes_on_a_project_whose_links_resolve(tmp_path: Path) -> None:
    result = validate(project(tmp_path, "M1"))
    assert result.returncode == 0, result.stdout + result.stderr


@needs_tools
def test_the_recipe_fails_on_a_project_with_a_broken_link(tmp_path: Path) -> None:
    result = validate(project(tmp_path, "M9"))
    assert result.returncode != 0
    # The envelope is printed, so the failure names the error and where it is.
    assert '"code":"link_missing"' in result.stdout, result.stdout
    assert "plan/items/EPIC-0001.yaml" in result.stdout


@needs_tools
def test_the_recipe_passes_on_this_repository() -> None:
    result = validate(ROOT)
    assert result.returncode == 0, result.stdout + result.stderr


def test_the_full_gate_runs_the_recipe() -> None:
    justfile = (ROOT / "justfile").read_text(encoding="utf-8")
    gate = next(line for line in justfile.splitlines() if line.startswith("check:"))
    assert "validate" in gate.split()
