"""The kinds of event registered by 0.1.0 (plan of SPEC-0002, Event kinds registered by 0.1.0;
SPEC-0003 R22, R65): the contracts under `schemas/events/` are exactly the kinds the plan lists
up to task T2d, read from the plan, independently of the registry of `wayloop-schemas` that
generated them; the kinds of SPEC-0002 R91 and R38 come with the tasks that build them; and the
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


# The marker of the count of the kinds that the contracts hold after task T5 (#48), which adds
# `hold_removed` to the 49 kinds of task T2d (#393).
AFTER_T2D = "the contracts hold 50 kinds after T5"

# The kinds that enter the contracts with the engine version that builds their requirement, each
# with the task that adds it (SPEC-0003 R65; #393, decided by the maintainer on 2026-11-30). The
# task that adds a kind moves it from here to the count of the plan.
LATER_KINDS = {"issue_base_moved": "T7b", "pull_request_checks_requested": "T8"}


def kinds_paragraph() -> str:
    """The first paragraph of the section, with its lines joined by spaces."""
    section = PLAN.read_text(encoding="utf-8").split("### Event kinds registered by 0.1.0")[1]
    return " ".join(section.strip().split("\n\n")[0].split())


def planned_kinds() -> set[str]:
    """Every `snake_case` name in backticks of the first paragraph of the section, up to the
    count of the kinds after task T2d, with the seven pull request kinds that the paragraph names
    by their prefix: the 44 kinds of the slice, the five that T2d adds (#376) and `hold_removed`
    of T5 (#48), 50 kinds."""
    paragraph = kinds_paragraph()
    assert "the seven pull request kinds" in paragraph
    assert ": 44 kinds." in paragraph
    assert AFTER_T2D in paragraph
    # The kinds after the count are added later or are outside the slice.
    registered = paragraph.split(AFTER_T2D)[0]
    kinds = set(re.findall(r"`([a-z_]+)`", registered))
    return kinds | {f"pull_request_{kind}" for kind in PULL_REQUEST_KINDS}


def test_the_event_contracts_are_the_50_kinds_of_the_plan() -> None:
    planned = planned_kinds()
    assert len(planned) == 50
    published = {folder.name for folder in EVENTS.iterdir() if folder.is_dir()}
    assert published == planned


def test_the_kinds_of_r91_and_r38_come_with_the_tasks_that_build_them() -> None:
    # The plan names each later kind after the count of T2d, with the task that adds it, and no
    # contract publishes it before that task.
    later = kinds_paragraph().split(AFTER_T2D)[1]
    for kind, task in LATER_KINDS.items():
        assert re.search(rf"`{kind}` with [^.]*? in task {task}\b", later), kind
        assert not (EVENTS / kind).exists(), kind
    assert "min_engine_version_raised" in later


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


def test_the_input_names_of_input_ignored_are_the_inputs_of_the_specification() -> None:
    inputs = specified_inputs()
    assert len(inputs) == len(set(inputs)) == 35
    schema = json.loads((EVENTS / "input_ignored" / "v1.json").read_text(encoding="utf-8"))
    assert schema["$defs"]["InputName"]["enum"] == inputs
