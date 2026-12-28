"""The table of artifact transitions of the core is the prose of SPEC-0001 (T4 of SPEC-0002).

The lines "Transitions:" of every artifact type in `specs/0001-artifact-model/spec.md` state
which status changes the type allows and who takes each one, a person or the engine. The core
holds them as data in `crates/wayloop-core/src/artifacts/transitions.rs`. A crate embeds no
file outside its folder, so the comparison runs here: both sides are read into one set of
`(kind, from, to, actor)` and compared, each side read by its own reader. The table Initial
statuses of the specification and the initial statuses of the core (R19, T15 of SPEC-0001) are
compared the same way, as `(kind, status)`. Each reader fails on text it cannot read instead of
skipping it.
"""

from __future__ import annotations

import json
import re

import pytest
import schema_snapshots as snapshots
from conftest import ROOT

SPEC = ROOT / "specs" / "0001-artifact-model" / "spec.md"
STATE_MACHINE = ROOT / "specs" / "0002-state-machine" / "spec.md"
TABLE = ROOT / "crates" / "wayloop-core" / "src" / "artifacts" / "transitions.rs"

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
# A transition written in prose: what a reader must never leave unread.
MOTIF = re.compile(r"`\w+` to `\w+`")
ROW = re.compile(r"\s*(\w+) => (\w+) by (\w+);")
OR_ACTOR = re.compile(r"\bor (?:person|engine)\b")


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
    message = f"unclosed bracket: {text[start - 1 :]}"
    raise AssertionError(message)


def actors(note: str) -> set[str]:
    """Who takes a transition: the actor the note starts with, and the actor of each clause
    of the note that starts with `or <actor>`. An `or <actor>` anywhere else fails."""
    clauses = [clause.strip() for clause in re.split(r"[;,:]", note)]
    first = clauses[0]
    assert first in ACTORS, note
    found = {first}
    leading = 0
    for clause in clauses[1:]:
        match = OR_ACTOR.match(clause)
        if match is not None:
            found.add(match.group(0).removeprefix("or "))
            leading += 1
    assert len(OR_ACTOR.findall(note)) == leading, f"an actor out of place: {note}"
    return found


def unread(rest: str) -> None:
    """Fails when the text left after the transitions still names a transition."""
    assert MOTIF.search(rest) is None, f"a transition left unread: {rest}"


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
    unread(rest)
    return rows


def entries(lines: list[str]) -> list[str]:
    """The lines of the specification, each indented continuation joined to its entry."""
    joined: list[str] = []
    for line in lines:
        if joined and line[:1].isspace() and line.strip() and joined[-1].startswith("- "):
            joined[-1] = f"{joined[-1]} {line.strip()}"
        else:
            joined.append(line)
    return joined


def specification() -> set[Row]:
    """The transitions of every artifact type of SPEC-0001, by `kind`."""
    lines = entries(SPEC.read_text(encoding="utf-8").splitlines())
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
            unread(text[derived.end() :])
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


def current_snapshot(kind: str) -> dict[str, object]:
    """The current schema snapshot of the artifact type `kind`, named by its manifest."""
    manifest = snapshots.read_manifest(ROOT, f"artifacts/{kind}")
    assert manifest, kind
    file = manifest["versions"][manifest["current"]]["file"]
    snapshot: dict[str, object] = json.loads(
        (ROOT / snapshots.SCHEMAS / file).read_text(encoding="utf-8")
    )
    return snapshot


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
        defs = current_snapshot(snake(kind))["$defs"]
        assert isinstance(defs, dict), kind
        known = defs[enum]["enum"]
        for line in block.splitlines():
            if not line.strip():
                continue
            row = ROW.fullmatch(line)
            assert row, f"a row of {kind} the reader cannot read: {line!r}"
            source, target, by = row.groups()
            count += 1
            for status in (source, target):
                assert snake(status) in known, (kind, status)
            rows |= {(snake(kind), snake(source), snake(target), actor) for actor in takers[by]}
    assert count == len({row[:3] for row in rows}), "one row per kind, source and target"
    return rows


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
# Transitions that the engine records on the decision of a person: the actor is the person
# (SPEC-0001, Statuses and transitions; #347, decided by the maintainer on 2026-11-28).
RECORDED_FOR_A_PERSON = {("gate", "draft", "done")}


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
        rows |= {(kind, source, target) for kind in kinds for source, target in pairs}
    return rows


def test_the_table_of_the_core_is_the_transitions_of_the_specification() -> None:
    spec, table = specification(), core()
    assert sorted(spec - table) == [], "in SPEC-0001, not in the core"
    assert sorted(table - spec) == [], "in the core, not in SPEC-0001"


def test_every_transition_the_engine_takes_is_a_row_of_the_engine() -> None:
    table = core()
    for kind, source, target in sorted(engine_transitions()):
        if (kind, source, target) in RECORDED_FOR_A_PERSON:
            assert (kind, source, target, "person") in table
            assert (kind, source, target, "engine") not in table
            continue
        assert (kind, source, target, "engine") in table, (kind, source, target)


def test_every_row_of_the_engine_has_a_trigger_in_the_state_machine() -> None:
    # R43: the engine takes its transitions only on the triggers of SPEC-0002. No exception.
    triggered = engine_transitions()
    for kind, source, target, actor in sorted(core()):
        if actor == "engine":
            assert (kind, source, target) in triggered, (kind, source, target)


def test_the_reader_of_the_specification_reads_the_amended_and_derived_lines() -> None:
    spec = specification()
    # Amended on 2026-11-25: the task from `approved` to `done`, and the gate of a rejection.
    assert ("task", "approved", "done", "engine") in spec
    assert {("gate", "draft", "superseded", a) for a in ACTORS} <= spec
    # The supersession of a task is the decision of a person, also on an expansion (#347).
    assert ("task", "approved", "superseded", "engine") not in spec
    # The epic is as the milestone except who takes `implementing` to `done`.
    assert ("epic", "implementing", "done", "engine") in spec
    assert ("epic", "implementing", "done", "person") not in spec
    assert ("milestone", "implementing", "done", "person") in spec
    # Any non-terminal status of a specification, `surveyed` included.
    assert ("specification", "surveyed", "superseded", "person") in spec
    assert not any(row[1] in TERMINAL for row in spec)


def test_the_readers_fail_on_what_they_cannot_read() -> None:
    with pytest.raises(AssertionError, match="left unread"):
        transitions("`draft` to `approved` (person). Then `approved` to `done`.", ["draft"])
    with pytest.raises(AssertionError, match="out of place"):
        actors("person, then the engine or engine")
    with pytest.raises(AssertionError, match="unclosed bracket"):
        bracketed("(person", 1)
    assert actors("person, or engine when the subject is superseded") == {"person", "engine"}
    assert actors("person: approval on the issue, recorded by the engine") == {"person"}
    assert ROW.fullmatch("        Approved=>Done by PERSON;") is None
    joined = entries(["- Transitions: `a` to `b` (person);", "  `b` to `c` (engine).", ""])
    assert joined[0] == "- Transitions: `a` to `b` (person); `b` to `c` (engine)."


# The names of the table Initial statuses of SPEC-0001, with their `kind`.
INITIAL_NAMES = {
    "brief": "brief",
    "council report": "council_report",
    "milestone": "milestone",
    "epic": "epic",
    "user story": "story",
    "change delta": "change",
    "task": "task",
    "gate issue": "gate",
    "living specification": "specification",
    "hand-over record": "handover",
}
INITIAL_HEADER = "| Type | Initial statuses |"
INITIAL_ROW = re.compile(r"\s*(\w+): (\w+) \[(\w+(?:, \w+)*)\];")


def specification_initial() -> set[tuple[str, str]]:
    """The `(kind, status)` of the table Initial statuses of SPEC-0001 (R19)."""
    text = SPEC.read_text(encoding="utf-8")
    pairs: set[tuple[str, str]] = set()
    named: list[str] = []
    for line in text.split(INITIAL_HEADER, 1)[1].splitlines()[2:]:
        if not line.startswith("|"):
            break
        cells = [cell.strip() for cell in line.split("|")]
        kinds = [INITIAL_NAMES[name.strip().lower()] for name in cells[1].split(",")]
        named += kinds
        statuses = re.findall(r"`(\w+)`", cells[2])
        if not statuses:
            assert cells[2].startswith("none"), line
        pairs |= {(kind, status) for kind in kinds for status in statuses}
    assert sorted(named) == sorted(INITIAL_NAMES.values()), "every type once"
    return pairs


def core_initial() -> set[tuple[str, str]]:
    """The `(kind, status)` of the table of initial statuses of the core."""
    text = TABLE.read_text(encoding="utf-8")
    body = re.search(r"initial! \{(.*?)\n\}", text, re.DOTALL)
    assert body, "the initial statuses of transitions.rs"
    pairs: set[tuple[str, str]] = set()
    for line in body.group(1).splitlines():
        if not line.strip():
            continue
        row = INITIAL_ROW.fullmatch(line)
        assert row, f"a row the reader cannot read: {line!r}"
        kind, enum, statuses = row.groups()
        known = current_snapshot(snake(kind))["$defs"]
        assert isinstance(known, dict), kind
        for status in statuses.split(", "):
            assert snake(status) in known[enum]["enum"], (kind, status)
            pairs.add((snake(kind), snake(status)))
    return pairs


def test_the_initial_statuses_of_the_core_are_those_of_the_specification() -> None:
    spec, table = specification_initial(), core_initial()
    assert sorted(spec - table) == [], "in SPEC-0001, not in the core"
    assert sorted(table - spec) == [], "in the core, not in SPEC-0001"
    assert ("specification", "surveyed") in spec
