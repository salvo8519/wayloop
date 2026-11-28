"""The published meaning of every step of the issue cycle is its meaning in SPEC-0002.

The doc comments of `IssueStep` are the descriptions of its schema; the table Issue states of
SPEC-0002 is their source (T1 of the tasks of SPEC-0002). A crate embeds no file outside its
folder, so the comparison runs here, on the generated snapshot that publishes them.
"""

from __future__ import annotations

import json

from conftest import ROOT

SPEC = ROOT / "specs" / "0002-state-machine" / "spec.md"
HANDOVER = ROOT / "schemas" / "artifacts" / "handover" / "v1.json"
HEADER = "| `issue_state` | Meaning | Actor | Turn |"


def meanings_of_the_specification() -> dict[str, str]:
    """The column Meaning of the table Issue states, by state."""
    table = SPEC.read_text(encoding="utf-8").split(HEADER, 1)[1].splitlines()[2:]
    rows: dict[str, str] = {}
    for line in table:
        if not line.startswith("|"):
            break
        cells = [cell.strip() for cell in line.split("|")]
        rows[cells[1].strip("`")] = cells[2]
    return rows


def test_each_step_is_described_as_in_the_table_of_issue_states() -> None:
    schema = json.loads(HANDOVER.read_text(encoding="utf-8"))["$defs"]["IssueStep"]
    expected = meanings_of_the_specification()
    for step in schema["enum"]:
        assert f"- `{step}`: {expected[step]}." in schema["description"], step
    # The merge may be waived under the policy (ADR 0029): a person is not the only actor.
    assert "waived" in expected["merge"]
