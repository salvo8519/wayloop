"""The table of artifact transitions of the core is the prose of SPEC-0001 (T4 of SPEC-0002).

The lines "Transitions:" of every artifact type in `specs/0001-artifact-model/spec.md` state
which status changes the type allows and who takes each one, a person or the engine. The core
holds them as data in `crates/wayloop-core/src/artifacts/transitions.rs`. A crate embeds no
file outside its folder, so the comparison runs here: both sides are read into one set of
`(kind, from, to, actor)` and compared, each side read by its own reader.
"""

from __future__ import annotations

import json
import re

from conftest import ROOT

SPEC = ROOT / "specs" / "0001-artifact-model" / "spec.md"
TABLE = ROOT / "crates" / "wayloop-core" / "src" / "artifacts" / "transitions.rs"
SNAPSHOTS = ROOT / "schemas" / "artifacts"

# The headings of SPEC-0001 that describe an artifact type, with its `kind`.
KINDS = {
    "Brief": "brief",
    "Council report": "council_report",
    "Gate issue": "gate",
    "Milestone": "milestone",
    "Epic": "epic",
    "User story": "story",
    "Living specification": "specification",
    "Change delta": "change",
    "Task": "task",
}
TERMINAL = ("done", "superseded")
ACTORS = ("person", "engine")

Row = tuple[str, str, str, str]

SOURCES = re.compile(
    r"(?P<sources>any non-terminal status|`\w+`(?:(?:, | or )`\w+`)*) to `(?P<to>\w+)` \("
)
EXCEPT = re.compile(
    r"as for the (?P<base>[a-z ]+), except `(?P<from>\w+)` to `(?P<to>\w+)`, "
    r"taken by the (?P<actor>person|engine)\b"
)


def bracketed(text: str, start: int) -> tuple[str, int]:
    """The text inside the bracket opened just before `start`, and the index after it."""
    depth = 1
    for index in range(start, len(text)):
        if text[index] == "(":
            depth += 1
        elif text[index] == ")":
            depth -= 1
            if depth == 0:
                return text[start:index], index + 1
    assert depth == 0, text[start - 1 :]
    return "", len(text)


def actors(note: str) -> set[str]:
    """Who takes a transition: the actor the note starts with, and each `or <actor>` of it."""
    first = note.split(maxsplit=1)[0].rstrip(",:")
    assert first in ACTORS, note
    return {first} | set(re.findall(r"\bor (person|engine)\b", note))


def transitions(text: str, statuses: list[str]) -> set[tuple[str, str, str]]:
    """The `(from, to, actor)` of the text after "Transitions:", read up to its first sentence
    that lists no transition."""
    rows: set[tuple[str, str, str]] = set()
    position = 0
    while (match := SOURCES.match(text, position)) is not None:
        note, position = bracketed(text, match.end())
        named = match.group("sources")
        sources = (
            [s for s in statuses if s not in TERMINAL]
            if named == "any non-terminal status"
            else re.findall(r"`(\w+)`", named)
        )
        for source in sources:
            assert source in statuses, (source, statuses)
            rows |= {(source, match.group("to"), actor) for actor in actors(note)}
        if text.startswith("; ", position):
            position += 2
    assert rows, text
    rest = text[position:]
    assert rest in ("", ".") or rest.startswith(". "), rest
    return rows


def specification() -> set[Row]:
    """The transitions of every artifact type of SPEC-0001, by `kind`."""
    lines = SPEC.read_text(encoding="utf-8").splitlines()
    by_heading: dict[str, set[tuple[str, str, str]]] = {}
    heading = ""
    statuses: list[str] = []
    for line in lines:
        if line.startswith("### "):
            heading, statuses = line.removeprefix("### "), []
        elif line.startswith("- Statuses: "):
            statuses = re.findall(r"`(\w+)`", line)
        elif line.startswith("- Transitions: "):
            assert heading in KINDS, heading
            assert statuses, heading
            text = line.removeprefix("- Transitions: ")
            derived = EXCEPT.match(text)
            if derived is None:
                by_heading[heading] = transitions(text, statuses)
                continue
            base = by_heading[derived.group("base").capitalize()]
            pair = (derived.group("from"), derived.group("to"))
            assert any(row[:2] == pair for row in base), pair
            by_heading[heading] = {row for row in base if row[:2] != pair} | {
                (*pair, derived.group("actor"))
            }
    assert sorted(by_heading) == sorted(KINDS)
    return {(KINDS[h], *row) for h, rows in by_heading.items() for row in rows}


def snake(name: str) -> str:
    """`CouncilReport` as `council_report`: the spelling of a variant of a contract enum."""
    return re.sub(r"(?<!^)([A-Z])", r"_\1", name).lower()


def core() -> set[Row]:
    """The rows of the table of the core, with the spellings of their enums."""
    text = TABLE.read_text(encoding="utf-8")
    body = re.search(r"transitions! \{(.*?)\n\}", text, re.DOTALL)
    assert body, "the table of transitions.rs"
    takers = {
        name: tuple(snake(actor) for actor in re.findall(r"ActorKind::(\w+)", value))
        for name, value in re.findall(r"const (\w+): &\[ActorKind\] = &\[(.*?)\];", text)
    }
    rows: set[Row] = set()
    count = 0
    for kind, enum, block in re.findall(r"(\w+): (\w+) \{(.*?)\}", body.group(1), re.DOTALL):
        snapshot = json.loads((SNAPSHOTS / snake(kind) / "v1.json").read_text(encoding="utf-8"))
        known = snapshot["$defs"][enum]["enum"]
        for source, target, by in re.findall(r"(\w+) => (\w+) by (\w+);", block):
            count += 1
            for status in (source, target):
                assert snake(status) in known, (kind, status)
            rows |= {(snake(kind), snake(source), snake(target), actor) for actor in takers[by]}
    assert count == len({row[:3] for row in rows}), "one row per kind, source and target"
    return rows


def test_the_table_of_the_core_is_the_transitions_of_the_specification() -> None:
    spec, table = specification(), core()
    assert sorted(spec - table) == [], "in SPEC-0001, not in the core"
    assert sorted(table - spec) == [], "in the core, not in SPEC-0001"


STATE_MACHINE = ROOT / "specs" / "0002-state-machine" / "spec.md"
ENGINE_HEADER = "| Artifact | Transition | Trigger |"
# The names of SPEC-0002 for the artifact types, with their `kind`.
ENGINE_NAMES = {
    "task": "task",
    "milestone": "milestone",
    "epic": "epic",
    "story": "story",
    "specification": "specification",
    "gate issue": "gate",
    "change delta": "change",
}


def engine_transitions() -> set[tuple[str, str, str]]:
    """The `(kind, from, to)` of the table Artifact transitions taken by the engine (R43)."""
    text = STATE_MACHINE.read_text(encoding="utf-8")
    rows: set[tuple[str, str, str]] = set()
    for line in text.split(ENGINE_HEADER, 1)[1].splitlines()[2:]:
        if not line.startswith("|"):
            break
        cells = [cell.strip() for cell in line.split("|")]
        kinds = [ENGINE_NAMES[name.strip().lower()] for name in cells[1].split(",")]
        pairs = re.findall(r"`(\w+)` to `(\w+)`", cells[2])
        assert pairs, line
        rows |= {(kind, *pair) for kind in kinds for pair in pairs}
    return rows


def test_every_transition_the_engine_takes_is_a_row_of_the_engine() -> None:
    table = core()
    for kind, source, target in sorted(engine_transitions()):
        if (kind, source, target) == ("gate", "draft", "done"):
            # The engine records the approval of a person (G2): the actor is the person who
            # decides (SPEC-0001, Statuses and transitions; #347).
            assert (kind, source, target, "person") in table
            assert (kind, source, target, "engine") not in table
            continue
        assert (kind, source, target, "engine") in table, (kind, source, target)


def test_the_reader_of_the_specification_reads_the_amended_and_derived_lines() -> None:
    spec = specification()
    # Amended on 2026-11-25: the task from `approved` to `done`, and the gate of a rejection.
    assert ("task", "approved", "done", "engine") in spec
    assert {("gate", "draft", "superseded", a) for a in ACTORS} <= spec
    # The epic is as the milestone except who takes `implementing` to `done`.
    assert ("epic", "implementing", "done", "engine") in spec
    assert ("epic", "implementing", "done", "person") not in spec
    assert ("milestone", "implementing", "done", "person") in spec
    # Any non-terminal status of a specification, `surveyed` included.
    assert ("specification", "surveyed", "superseded", "person") in spec
    assert not any(row[1] in TERMINAL for row in spec)
