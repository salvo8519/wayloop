"""The full explorer of the state machine runs in two parallel jobs, each test exactly once.

SPEC-0002 plan rule 10 (CI and time budget): the searches and the conformance on the explored
worlds are two jobs of `ci.yml`, so that neither waits for the other (#515, decided by the
orchestrator on 2026-12-25, under the rule of the maintainer that slow checks are split into
parallel jobs). The recipes of the justfile select the two parts: the conformance is the module
`state::explore::conformance`, the searches every other test of `state::explore`, so that no test
runs twice and none is left out.
"""

from __future__ import annotations

import re
from pathlib import Path
from typing import Any

import yaml

ROOT = Path(__file__).resolve().parents[2]
CI = ROOT / ".github" / "workflows" / "ci.yml"
JUSTFILE = ROOT / "justfile"
EXPLORER = "state::explore"
CONFORMANCE = "state::explore::conformance"


def recipe(name: str) -> str:
    """The body of the recipe `name` of the justfile, its indented lines joined."""
    lines = JUSTFILE.read_text(encoding="utf-8").splitlines()
    start = next(i for i, line in enumerate(lines) if re.match(rf"{name}( |:)", line))
    body = []
    for line in lines[start + 1 :]:
        if not line.startswith((" ", "\t")):
            break
        body.append(line.strip())
    return "\n".join(body)


def ci() -> dict[str, Any]:
    workflow: dict[str, Any] = yaml.safe_load(CI.read_text(encoding="utf-8"))
    return workflow


def test_the_two_parts_select_every_explorer_test_once() -> None:
    searches = recipe("explore-searches")
    conformance = recipe("explore-conformance")
    assert f"--lib {EXPLORER} -- --include-ignored --skip {CONFORMANCE}" in searches
    assert f"--lib {CONFORMANCE} -- --include-ignored" in conformance
    assert "--skip" not in conformance
    # `just explore` runs both parts, locally and before a release.
    header = next(
        line
        for line in JUSTFILE.read_text(encoding="utf-8").splitlines()
        if line.startswith("explore:")
    )
    assert header.split(":", 1)[1].split() == ["explore-searches", "explore-conformance"]


def test_each_part_is_a_job_of_ci_gated_by_the_state_machine() -> None:
    jobs = ci()["jobs"]
    explore = jobs["explore"]
    assert explore["strategy"]["matrix"]["part"] == ["searches", "conformance"]
    assert explore["strategy"]["fail-fast"] is False
    steps = explore["steps"]
    runs = [s for s in steps if "run" in s and "just explore" in s["run"]]
    assert [s["run"] for s in runs] == ["uv run just explore-${{ matrix.part }}"]
    assert runs[0]["if"] == "steps.changes.outputs.state == 'true'"
    # The two parts share the cache of one release build.
    caches = [s for s in steps if str(s.get("uses", "")).startswith("Swatinem/rust-cache@")]
    assert [c["with"]["shared-key"] for c in caches] == ["explore-release"]
    # The explorer no longer runs in the job `checks`, so no test runs twice.
    for step in jobs["checks"]["steps"]:
        assert "just explore" not in str(step.get("run", ""))
