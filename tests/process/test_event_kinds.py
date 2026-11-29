"""The kinds of event registered by 0.1.0 (plan of SPEC-0002, Event kinds registered by 0.1.0;
SPEC-0003 R22): the contracts under `schemas/events/` are exactly the kinds the plan lists, read
from the plan, independently of the registry of `wayloop-schemas` that generated them; and the
input names that `input_ignored` records are the inputs of the table Inputs of SPEC-0002."""

from __future__ import annotations

import json
import re

from conftest import ROOT

PLAN = ROOT / "specs" / "0002-state-machine" / "plan.md"
SPEC = ROOT / "specs" / "0002-state-machine" / "spec.md"
EVENTS = ROOT / "schemas" / "events"
PULL_REQUEST_KINDS = (
    "opened",
    "synchronized",
    "checks_completed",
    "review_submitted",
    "merged",
    "closed",
    "reopened",
)


def planned_kinds() -> set[str]:
    """Every `snake_case` name in backticks of the first paragraph of the section, with the
    seven pull request kinds that the paragraph names by their prefix."""
    section = PLAN.read_text(encoding="utf-8").split("### Event kinds registered by 0.1.0")[1]
    paragraph = section.strip().split("\n\n")[0]
    assert "the seven pull request kinds" in paragraph
    assert ": 44 kinds." in paragraph
    # The kinds that later tasks add (T2d, #376) follow the count; they are registered when
    # their task is done, so the published contracts are the kinds before the count.
    registered = paragraph.split(": 44 kinds.")[0]
    kinds = set(re.findall(r"`([a-z_]+)`", registered))
    return kinds | {f"pull_request_{kind}" for kind in PULL_REQUEST_KINDS}


def test_the_event_contracts_are_the_44_kinds_of_the_plan() -> None:
    planned = planned_kinds()
    assert len(planned) == 44
    published = {folder.name for folder in EVENTS.iterdir() if folder.is_dir()}
    assert published == planned


def test_each_event_contract_holds_its_kind_and_version_as_constants() -> None:
    for kind in planned_kinds():
        schema = json.loads((EVENTS / kind / "v1.json").read_text(encoding="utf-8"))
        assert schema["properties"]["kind"]["const"] == kind
        assert schema["properties"]["schema_version"]["const"] == 1
        assert schema["additionalProperties"] is False
        assert "payload" in schema["required"]


def specified_inputs() -> list[str]:
    """The names in backticks of the first column of the table Inputs of SPEC-0002, in order."""
    section = SPEC.read_text(encoding="utf-8").split("\nInputs:\n")[1]
    table = section.strip().split("\n\n")[0].splitlines()
    assert table[0].startswith("| Input | Class |")
    names: list[str] = []
    for row in table[2:]:
        names += re.findall(r"`([a-z_]+)`", row.split("|")[1])
    return names


# Inputs of the table that a task not yet done adds to the contract, with that task: the
# contract follows the specification when the task is done, and the entry is removed then.
PENDING_INPUTS = {"counter_review_report": "T2d (#376)"}


def test_the_input_names_of_input_ignored_are_the_inputs_of_the_specification() -> None:
    inputs = [name for name in specified_inputs() if name not in PENDING_INPUTS]
    assert len(inputs) == len(set(inputs)) == 34
    schema = json.loads((EVENTS / "input_ignored" / "v1.json").read_text(encoding="utf-8"))
    assert schema["$defs"]["InputName"]["enum"] == inputs
