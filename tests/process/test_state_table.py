"""The copy of the tables of SPEC-0002 that the transition table of the core is checked against
is the specification (task T14: AC54, AC55; R54, R55).

A test of the core reads no file outside its crate, so the comparison runs in two steps. This test
reads `specs/0002-state-machine/spec.md` and writes each table in a fixed text form, which must
equal the copy `crates/wayloop-core/tests/state_table.txt` line by line; the test
`crates/wayloop-core/tests/state_table.rs` renders the table of the core in the same form and
compares it with the same copy. A row added, removed or changed on one side fails here or there
with the identifier of the row. The copy is a deliberate copy of the specification, kept equal to
it by this test (AGENTS.md, Hard rules).

What is compared, as section Issue transitions writes it:

- the identifiers of the rows of the tables Issue transitions, Session transitions and Gate
  transitions, and of the table Project transitions, which the core names as outside the slice;
- for each row, its source states, its inputs (with the outcome of a `step_result` it takes, and
  a result its step does not accept named apart, `input_names`), its targets and the events it
  records with the rows it chains, in the order of the column Recorded, each under the condition
  or the input it is written for (`RECORD_CONDITIONS`); the holds it enters and whether it counts
  an attempt; its effects, read through one table of phrases (`EFFECT_PHRASES`), every part of
  the column To that names a change of the state included, so that none is dropped; and the
  clauses of its selection, read from the columns From, Input and Guard, with the rows written
  only in prose listed apart (`SELECTOR_EXCEPTIONS`);
- the named conditions with the places that cite them (section Named conditions);
- the codes of section Errors with their severity;
- the table Profiles, the table Cycle phases and the column Confirmed by of the table Evidence
  kinds.

Each reader reads the words of its column as the specification writes them; a text in brackets
is a note or a decision and is not read, except in the column Confirmed by, where the brackets
name the rows. A reader that meets a row it cannot read fails instead of skipping it.
"""

from __future__ import annotations

import re
from functools import cache

import pytest
from conftest import ROOT

SPEC_PATH = ROOT / "specs" / "0002-state-machine" / "spec.md"
LEDGER_PATH = ROOT / "specs" / "0003-ledger" / "spec.md"
# The specifications, read once.
SPEC = SPEC_PATH.read_text(encoding="utf-8")
LEDGER = LEDGER_PATH.read_text(encoding="utf-8")
COPY = ROOT / "crates" / "wayloop-core" / "tests" / "state_table.txt"
STATE = ROOT / "crates" / "wayloop-core" / "src" / "state" / "mod.rs"

GATE_STATES = ("pending", "resolved", "withdrawn")
# The code of the guard on the items, which "As I6" of I13 and "without the guard on the items"
# leave out.
ITEMS_UNCHECKED = "checklist_items_unchecked"
ROW_ID = re.compile(r"[ISGP]\d+")
TICKED = re.compile(r"`([a-z_]+)`")


def ticked(cell: str) -> str:
    """The word in backticks that is the whole cell."""
    match = TICKED.fullmatch(cell)
    assert match, cell
    return match.group(1)


def unbracketed(text: str) -> str:
    """`text` without its bracketed parts, nested brackets included, spaces normalised."""
    kept: list[str] = []
    depth = 0
    for char in text:
        if char == "(":
            depth += 1
        elif char == ")":
            assert depth > 0, f"unbalanced bracket: {text}"
            depth -= 1
        elif depth == 0:
            kept.append(char)
    assert depth == 0, f"unclosed bracket: {text}"
    return " ".join("".join(kept).split()).replace(" ,", ",").replace(" ;", ";")


def section(text: str, title: str) -> str:
    """The section `### <title>` of `text`, up to the next section of that level."""
    return text.split(f"### {title}")[1].split("\n### ")[0]


def tables(text: str, header: str) -> list[list[str]]:
    """The rows of every table of `text` whose header line starts with `header`, each split into
    its cells; every row of one table has the cells of its header."""
    rows: list[list[str]] = []
    lines = text.splitlines()
    for index, line in enumerate(lines):
        if not line.startswith(header):
            continue
        width = len(line.strip("|").split(" | "))
        for row in lines[index + 2 :]:
            if not row.startswith("| "):
                break
            cells = [cell.strip() for cell in row.strip().strip("|").split(" | ")]
            assert len(cells) == width, f"a row of {width} cells has {len(cells)}: {row}"
            rows.append(cells)
    return rows


@cache
def catalogue() -> frozenset[str]:
    """The kinds of the event catalogue of SPEC-0003: the first column of its first table."""
    rows = tables(section(LEDGER, "Event catalogue"), "| Kind |")
    kinds = {ticked(cells[0]) for cells in rows}
    assert "gate_waived" in kinds
    return frozenset(kinds)


# The rows of the table Issue states: each state with its meaning, actor and turn.
ISSUE_STATE_ROWS = tables(SPEC, "| `issue_state` | Meaning |")

# The states of the table Issue states, in its order; `N`, `X` and the executor steps of the
# introduction of the table Issue transitions: the non-terminal states, the states from `claim`
# to `pull_request`, and the steps whose start counts a turn.
ISSUE_STATES = tuple(ticked(cells[0]) for cells in ISSUE_STATE_ROWS)
N = tuple(
    state
    for state, cells in zip(ISSUE_STATES, ISSUE_STATE_ROWS, strict=True)
    if "terminal" not in cells[1]
)
X = ISSUE_STATES[ISSUE_STATES.index("claim") : ISSUE_STATES.index("pull_request") + 1]
EXECUTOR_STEPS = tuple(
    state for state, cells in zip(ISSUE_STATES, ISSUE_STATE_ROWS, strict=True) if cells[3] == "Yes"
)

# The inputs of the table Inputs of section Events, and those of the class Result.
INPUT_ROWS = tables(SPEC, "| Input | Class |")
INPUTS = {name for cells in INPUT_ROWS for name in TICKED.findall(cells[0])}
RESULT_INPUTS = {
    name for cells in INPUT_ROWS if cells[1] == "Result" for name in TICKED.findall(cells[0])
}


@cache
def step_result_outcomes() -> tuple[str, ...]:
    """The outcomes of a `step_result` that the table Inputs lists, in its order: the outcomes
    that a step may accept (R18); `changes_requested` is not one (#357)."""
    cells = next(cells for cells in INPUT_ROWS if TICKED.findall(cells[0]) == ["step_result"])
    listed = re.search(r"outcome ((?:`\w+`(?:, | or )?)+)", unbracketed(cells[2]))
    assert listed, cells
    return tuple(TICKED.findall(listed.group(1)))


def sources(table: str, cell: str, rows: dict[str, list[str]]) -> list[str]:
    """The source states of a row, as its column From names them."""
    if cell == "(none)":
        return [{"S": "session:none", "G": "gate:none"}[table]]
    text = unbracketed(cell)
    if table == "S":
        sessions = []
        if "Ended `abandoned`" in text:
            sessions.append("session:abandoned")
        if re.search(r"\bOpen\b", text):
            sessions.append("session:open")
        assert sessions, cell
        return sessions
    if table == "G":
        return [f"gate:{state}" for state in TICKED.findall(text) if state in GATE_STATES]
    alias = re.match(r"As (I\d+)", text)
    if alias:
        return sources(table, rows[alias.group(1)][1], rows)
    if text.startswith("Any state with a dispatch"):
        return list(X)
    if text.startswith("An executor step"):
        return list(EXECUTOR_STEPS)
    if text == "Any":
        return list(ISSUE_STATES)
    if ";" in text:
        # Only I12 writes a second clause: the states of the rows whose failure it applies to,
        # I52 and the answer `rebuild` of a question `lane_overlap`, which I53 raises in any
        # non-terminal state (R85). Read explicitly, so that no other clause is read silently.
        assert text.endswith(
            "for I52 and a `lane_overlap` resolved by `rebuild`, the state they apply in"
        ), cell
        listed = sources(table, text.split(";")[0], rows)
        return [
            *listed,
            *sources(table, rows["I52"][1], rows),
            *sources(table, rows["I53"][1], rows),
        ]
    found: list[str] = []
    named = TICKED.findall(text)
    if "`X`" in text:
        found.extend(X)
    excluded = re.search(r"`N` (?:except|other than) `(\w+)`", text)
    if "`N`" in text:
        found.extend(s for s in N if not excluded or s != excluded.group(1))
    found.extend(
        state
        for state in named
        if state in ISSUE_STATES and not (excluded and state == excluded.group(1))
    )
    assert found, cell
    return found


def inputs(cell: str, rows: dict[str, list[str]]) -> list[str]:
    """The inputs of a row, as its column Input names them."""
    text = unbracketed(cell)
    alias = re.match(r"As (I\d+)", text)
    if alias:
        return inputs(rows[alias.group(1)][2], rows)
    for start, name in (
        ("Any observation", "any_observation"),
        ("Due:", "lease_ended"),
        ("Subject reaches an approval state", "approval_state"),
        ("Subject superseded", "withdrawal_trigger"),
        ("A failure that ends an attempt", "attempt_ended"),
        ("Input of the table Holds", "holds_input"),
    ):
        if text.startswith(start):
            return [name]
    found = [name for name in dict.fromkeys(TICKED.findall(text)) if name in INPUTS]
    if "at once" in text or "a row that chains" in text:
        found.append("chained")
    assert found, cell
    return found


# The words of the column Input that name a result its step does not accept (I28): each result
# input written before them is the refused result, `refused:<input>` as `state_table.rs` writes
# `InputKind::Refused`.
REFUSED = re.compile(r"of a kind or an outcome the step of its dispatch does not accept")
# The words of the column Input that name every outcome a step accepts (I52), instead of one.
ACCEPTED_OUTCOMES = "an outcome its step accepts"


def input_names(cell: str, rows: dict[str, list[str]]) -> list[str]:
    """The inputs of a row as the copy names them: `step_result:<outcome>` for each outcome of a
    `step_result` the row takes, `refused:<input>` for a result its step does not accept, and the
    name of any other input, as `inputs` reads it."""
    text = unbracketed(cell)
    alias = re.match(r"As (I\d+)", text)
    if alias:
        return input_names(rows[alias.group(1)][2], rows)
    refused = REFUSED.search(text)
    outcomes = re.findall(r"outcome `(\w+)`", text)
    if ACCEPTED_OUTCOMES in text:
        assert not outcomes, cell
        outcomes = list(step_result_outcomes())
    found: list[str] = []
    for name in inputs(cell, rows):
        if refused and name in RESULT_INPUTS and text.find(f"`{name}`") < refused.start():
            found.append(f"refused:{name}")
        elif name == "step_result":
            assert outcomes, f"a `step_result` with no outcome: {cell}"
            found.extend(f"step_result:{outcome}" for outcome in outcomes)
        else:
            found.append(name)
    return found


# A state named in the column To as a condition or as a step, not as a target: `at x or y`,
# `from x`, `as x`, `before x`, `is x`, `of x and y`, `skips x`, `leads to x`, `the x step`.
NOT_A_TARGET = re.compile(
    r"\b(?:at|from|as|before|is|of|skips|leads to) `\w+`(?:(?:,| or| and) `\w+`)*"
    r"|`\w+` step\b"
    # I32: the move of R49, which the row records (`Record::MoveOfR49`), not a target of its own.
    r"|`pull_request` when it was the last and `no_unit_acknowledged` is set"
)


def targets(table: str, cell: str) -> list[str]:
    """The targets of a row, as its column To names them."""
    text = unbracketed(cell)
    if table == "S":
        if text.startswith("Unchanged"):
            return ["same"]
        if text.startswith("Ended `abandoned`"):
            return ["session:abandoned"]
        word = text.split(",")[0].split()[0].lower()
        assert word in ("open", "ended"), cell
        return [f"session:{word}"]
    if table == "G":
        if text.startswith("No gate"):
            return ["gate:none"]
        return [f"gate:{TICKED.match(text).group(1)}"]  # type: ignore[union-attr]
    found: list[str] = []
    if re.match(r"(Same state|Unchanged)\b", text) or "otherwise the state it is in" in text:
        found.append("same")
    if text.startswith("The step that checked the earliest refuted item"):
        found.append("refuted_step")
    if "the target of the table Holds" in text:
        found.append("holds_target")
    if text.startswith("The state and the effects of the row"):
        found.append("selected_row")
    cleaned = NOT_A_TARGET.sub("", text)
    found.extend(state for state in TICKED.findall(cleaned) if state in ISSUE_STATES)
    assert found, cell
    return found


# The targets of the column To written under a clause, by row: the clause, as `state_table.rs`
# writes `Target::When`, with the phrase of the specification that states it.
TARGET_CONDITIONS: dict[str, tuple[str, str, str]] = {
    "I2": (
        r"with `base_moved` set and the issue at `build` or later, `build`",
        "build",
        "resumes_from_base",
    ),
    "I6": (r"`checklist` when the tier skips it", "checklist", "counter_review_skipped"),
    "I10": (r"`pull_request` when the tier skips `review`", "pull_request", "review_skipped"),
    "I12": (r"`build` from `build` or a later state", "build", "at_build_or_later"),
    "I13": (r"otherwise `pull_request` when the tally", "pull_request", "last_lens"),
    "I15": (r"`pull_request` from `merge`", "pull_request", "at_merge"),
    # At `pull_request` the state stays; at `merge`, unless the row of a moved head decides it.
    "I26": (
        r"`pull_request` when the issue is at `pull_request` or `merge` at that moment",
        "pull_request",
        "all(at_merge,not:reopens_at_a_new_head)",
    ),
}


def conditioned_targets(row: str, table: str, cell: str) -> list[str]:
    """The targets of a row, each under the clause of `TARGET_CONDITIONS` it is written with."""
    found = targets(table, cell)
    if row not in TARGET_CONDITIONS:
        return found
    pattern, state, clause = TARGET_CONDITIONS[row]
    assert re.search(pattern, unbracketed(cell)), f"{row}: the condition of its target: {pattern}"
    return [f"if:{clause}/{t}" if t == state else t for t in found]


def entered(row: str, rows: dict[str, list[str]], inputs_of_row: list[str]) -> list[str]:
    """The holds a row enters, under any clause: each `hold:x` of its effects."""
    return sorted(
        {
            m.group(1)
            for e in effects(row, rows, inputs_of_row)
            for m in [re.search(r"(?:^|/)hold:(\w+)$", e)]
            if m
        }
    )


RECORDED = re.compile(
    r"the checklist events of (?P<of>I\d+)"
    r"|(?P<checklist>the checklist events)"
    r"|[Tt]he events of the failing row up to `(?P<through>\w+)`"
    r"|(?P<selected>the events of that row other than its observed event)"
    r"|(?P<moved>the events of the row of a moved head other than its observed event)"
    r"|(?P<resolution>the events of its resolution)"
    r"|(?P<approval>the events of the row of the approval of its kind)"
    r"|[Tt]he events of (?P<events>[IS]\d+)"
    r"|the shared move of (?P<move>I\d+)"
    r"|the row (?P<one_of>(?:I\d+, )*I\d+,? or I\d+) that"
    r"|(?P<observed>[Tt]he observed event)"
    r"|(?P<cascade>(?:the artifact )?transitions of R43"
    # A transition of the task under the condition of its status is the artifact transition of
    # R43 that the status allows, none otherwise (I2; #48, T6a).
    r"|task to `\w+` if `\w+`)"
    r"|(?P<task>task to `\w+`)"
    r"|(?:a )?hold `\w+`"
    r"|without `\w+` and `\w+`"
    r"|no row of the checks and no `\w+`"
    r"|this `\w+`"
    r"|`\w+` of [IS]\d+"
    r"|`(?P<kind>\w+)`"
)


# The words in backticks of the column Recorded that are not events: fields, steps, states,
# reasons and codes that qualify an event. Any other word fails the reader.
NOT_EVENTS = {
    "approved",
    "at_verified_head",
    "build",
    "by",
    "checks",
    "command",
    "critical",
    "draft",
    "executor_failure",
    "failures",
    "head_pending",
    "head_sha",
    "implementing",
    "late",
    "merge",
    "moved_after_verify",
    "no_unit_acknowledged",
    "pull_request",
    "pull_request_step_completed",
    "requirement",
    "resumed_from",
    "review",
    "status_change",
    "status_change_unapproved",
    "true",
}


# The clause of the selection under which I15 records and enters the hold of an unlinked pull
# request, as `state_table.rs` writes `Record::If` and `Effect::If`: `if:<clause>/<record>`.
UNLINKED = "if:not:pull_request_closes_issue"
# The clause under which I15 enters that hold and records its `issue_blocked`: the issue is not
# held with `reconciliation_required` yet ((cc) of T7a, #515, decided by the maintainer on
# 2026-12-28).
UNLINKED_ENTERS = "if:unlinked_enters_hold"
# The refused results of I28 and I29, as `state_table.rs` writes `InputKind::Refused`.
REFUSED_RESULTS = ("refused:step_result", "refused:verification_result")

# The conditions of the column Recorded under which a part of it is recorded, by row: each with
# the extent of the part and the prefixes of the records it holds, one record per prefix, as
# `state_table.rs` writes `Record::If` (`if:<clause>/<record>`) and `Record::ForInput`
# (`<input>/<record>`). I15 records the hold of an unlinked pull request and stops, and chains the
# row of the checks only for a pull request that closes the issue; I28 records `result_rejected`
# for a refused result and `step_retried` for an `executor_failure` (R23), and I29
# `result_rejected` for a refused result only. A pattern that matches nothing fails the reader.
#
# Each clause that chooses what a row records is a clause of the table of the core (task T5;
# #358, review of the step of the effects, 2026-12-19), written as `state_table.rs` prints it; a
# record inside several parts carries the clauses of each, the outer first.
CHECKED_OUT = "if:checked_out"
NO_UNIT_QUESTION = "if:no_unit_question_pending"
RELEASED_IF_CHECKED_OUT = (r"`checkout_released` if checked out", (CHECKED_OUT,))
MERGE_GATE_TO_WITHDRAW = "if:merge_gate_to_withdraw"
# I22, I25, I39: the pending or the approved merge gate, a waived gate having nothing to withdraw
# ((p) of T7a, decided by the maintainer on 2026-12-23; I25, R16 and R36, reading confirmed by the
# orchestrator on 2026-12-24).
WITHDRAWN_FOR_AN_OPENED_MERGE_GATE = (
    r"`gate_withdrawn` for a pending merge gate or an approved one",
    (MERGE_GATE_TO_WITHDRAW,),
)
WITHDRAWN_FOR_THE_QUESTION_OF_I46 = (
    r"when the question of I46 is pending, `gate_withdrawn`",
    (NO_UNIT_QUESTION,),
)
RECORD_CONDITIONS: dict[str, tuple[tuple[str, tuple[str, ...]], ...]] = {
    "I13": (
        (r"at `pull_request`, `checklist_items_defined`.*?by item identifier", ("if:last_lens",)),
        (
            r"`checklist_items_defined` while the checklist holds no `requirement` item",
            ("if:not:review_requirements_defined",),
        ),
    ),
    "I15": (
        (r"when the branch or the body does not close the issue,[^;]*", (UNLINKED,)),
        (r"for an issue not yet held with that reason, `issue_blocked`", (UNLINKED_ENTERS,)),
        (r"when they close it,.*", ("if:pull_request_closes_issue",)),
    ),
    # The condition of I13 for the kind `command` is in a parenthesis of the column.
    "I16": (
        (
            r"`checklist_items_defined`, `checklist_item_checked` and `checklist_item_confirmed`"
            r" of the `command` items[^,]*, one per required check",
            ("if:required_checks_listed",),
        ),
        (
            r"`checklist_items_defined`(?=, `checklist_item_checked`)",
            ("if:not:review_commands_defined",),
        ),
    ),
    "I19": (
        (
            r"`pull_request_review_submitted` when it is the input",
            ("pull_request_review_submitted",),
        ),
    ),
    "I20": ((r"`gate_withdrawn` at `merge`", (MERGE_GATE_TO_WITHDRAW,)),),
    "I22": (WITHDRAWN_FOR_AN_OPENED_MERGE_GATE,),
    "I23": (
        (r"For a check run, `pull_request_checks_completed`", ("pull_request_checks_completed",)),
    ),
    "I24": (
        (r"`gate_withdrawn` for pending gates", ("if:gate_pending",)),
        RELEASED_IF_CHECKED_OUT,
    ),
    "I25": (
        WITHDRAWN_FOR_AN_OPENED_MERGE_GATE,
        RELEASED_IF_CHECKED_OUT,
    ),
    "I26": (
        (
            r"at `pull_request` with no dispatch, the row I12",
            ("if:at_pull_request_without_dispatch",),
        ),
    ),
    "I4": ((r"with no pull request, `checkout_released`.*", ("if:without_pull_request",)),),
    "I31": ((r"when a dispatch was open, `attempt_failed`", ("if:dispatch_is_open",)),),
    "I32": (
        (r"`approval_recorded` with the `status_change`", ("if:status_change_approved",)),
        (r"`attempt_failed` for the answer rebuild", ("if:rebuilds",)),
    ),
    "I34": (
        RELEASED_IF_CHECKED_OUT,
        (r"`gate_withdrawn` for each pending gate", ("if:gate_pending",)),
    ),
    "I39": (WITHDRAWN_FOR_AN_OPENED_MERGE_GATE,),
    "I43": (WITHDRAWN_FOR_THE_QUESTION_OF_I46,),
    "I44": (
        RELEASED_IF_CHECKED_OUT,
        (
            r"when `at_verified_head` holds and `head_pending` is false, the row",
            ("if:when:at_verified_head",),
        ),
        (r"`head_pending` is false, the row", ("if:not:head_pending",)),
    ),
    "I48": (WITHDRAWN_FOR_THE_QUESTION_OF_I46,),
    "I52": ((r"when that step is `build`, `attempt_failed`", ("if:refuted_at_build",)),),
    "I53": (
        (r"under R79, `reconciliation_required`", ("if:status_change_unapproved",)),
        (r"under R85, `gate_opened`", ("if:lane_overlap_asked",)),
        (
            r"`issue_blocked` for each hold that the input enters",
            ("if:any(status_change_enters_hold,lane_overlap_asked)",),
        ),
        (
            r"when its class is waived, `gate_waived` and the events of its resolution",
            ("if:lane_overlap_waived",),
        ),
    ),
    "I28": (
        (r"`result_rejected` for a refused result", REFUSED_RESULTS),
        (r"`step_retried` for an `executor_failure`", ("executor_failure",)),
    ),
    "I29": ((r"`result_rejected` for a refused result", REFUSED_RESULTS),),
}


def recorded(row: str, cell: str, kinds: frozenset[str]) -> list[str]:
    """The events a row records and the rows it chains, in the order of its column Recorded,
    each under the conditions of `RECORD_CONDITIONS` it is written in."""
    text = unbracketed(cell)
    if text == "Nothing":
        return []
    conditions = spans(row, "Recorded", text, RECORD_CONDITIONS.get(row, ()))
    found: list[str] = []
    for at, value in recorded_at(text, kinds):
        found.extend(prefixed(value, at, conditions))
    return found


Span = tuple[int, int, tuple[str, ...]]


def spans(
    row: str, column: str, text: str, conditions: tuple[tuple[str, tuple[str, ...]], ...]
) -> list[Span]:
    """The parts of `text` that each condition of a row covers, with its prefixes, the outer part
    first; each condition must be written in the column."""
    found: list[Span] = []
    for pattern, prefixes in conditions:
        matches = list(re.finditer(pattern, text))
        assert matches, f"{row}: the condition of its column {column} is not written: {pattern}"
        found.extend((match.start(), match.end(), prefixes) for match in matches)
    return sorted(found, key=lambda c: (c[0], -c[1]))


def prefixed(value: str, at: int, conditions: list[Span]) -> list[str]:
    """`value`, read at `at`, under the prefixes of every part that covers it, the outer first,
    one name for each prefix of a part."""
    names = [value]
    for _, _, prefixes in reversed([c for c in conditions if c[0] <= at < c[1]]):
        names = [f"{prefix}/{name}" for prefix in prefixes for name in names]
    return names


def recorded_at(text: str, kinds: frozenset[str]) -> list[tuple[int, str]]:
    """The records of the column Recorded `text`, each with its position, in their order."""
    # An event written "last" is recorded after every other event of the row.
    last = re.search(r"`(\w+)` last\b", text)
    found: list[tuple[int, str]] = []
    for match in RECORDED.finditer(text):
        at = match.start()
        group = match.lastgroup
        value = match.group(group) if group else None
        if group == "of":
            found.append((at, f"checklist_events_of:{value}"))
        elif group == "through":
            found.append((at, f"failing_row_through:{value}"))
        elif group in ("events", "move"):
            found.append((at, f"chain:{value}"))
        elif group == "one_of":
            found.append((at, "chain:" + "|".join(ROW_ID.findall(value or ""))))
        elif group == "task":
            found.append((at, "artifact_status_changed"))
        elif group == "kind":
            if value in kinds:
                found.append((at, value or ""))
            else:
                assert value in NOT_EVENTS, f"{value} is neither an event nor a known word: {text}"
        elif group is not None:
            found.append(
                (
                    at,
                    {
                        "checklist": "checklist_events",
                        "selected": "selected_row",
                        "moved": "moved_head_row",
                        "resolution": "resolution_events",
                        "approval": "approval_row",
                        "observed": "observed_event",
                        "cascade": "artifact_transitions",
                    }[group],
                )
            )
    named = [entry for entry in found if last and entry[1] == last.group(1)]
    if named:
        found.remove(named[0])
        found.append(named[0])
    return found


# Every code of section Errors, in its order, and the same codes as a set.
ERROR_CODES = tuple(
    code
    for cells in tables(section(SPEC, "Errors"), "| Requirement or row |")
    for code in TICKED.findall(cells[1])
)
CODES = frozenset(ERROR_CODES)


@cache
def readiness_codes() -> tuple[str, ...]:
    """The codes of the conditions of readiness (R19), in the order of the table of section Ready
    work and lanes: the guard "ready" of I1 and I2."""
    rows = tables(SPEC, "| Condition | Code |")
    return tuple(code for cells in rows for code in TICKED.findall(cells[1]) if code in CODES)


@cache
def subject_codes() -> tuple[str, ...]:
    """The codes of the subject guards of every gate kind (R15), in the order of the table
    Approval states."""
    rows = tables(SPEC, "| Gate kind | Opened when |")
    return tuple(code for cells in rows for code in in_brackets(cells[2]) if code in CODES)


def bracketed_words(cell: str) -> list[tuple[int, str]]:
    """The words in backticks of `cell` that stand inside brackets, each with its position, in
    one pass: a bracket inside backticks is part of the word, not a bracket."""
    found: list[tuple[int, str]] = []
    depth = 0
    index = 0
    while index < len(cell):
        char = cell[index]
        if char == "`":
            end = cell.find("`", index + 1)
            assert end > index, f"unclosed backtick: {cell}"
            if depth > 0:
                found.append((index, cell[index + 1 : end]))
            index = end + 1
            continue
        if char == "(":
            depth += 1
        elif char == ")":
            depth -= 1
        index += 1
    return found


def in_brackets(cell: str) -> list[str]:
    """The words in backticks of `cell` that stand inside brackets, in their order."""
    return [word for _, word in bracketed_words(cell)]


@cache
def result_rows() -> tuple[frozenset[str], tuple[str, ...], tuple[str, ...]]:
    """The executor result rows of the introduction of the table Issue transitions, and the
    guards that every result row and every executor result row has before its own, read from
    that introduction as codes."""
    intro = SPEC.split("Issue transitions. `X` is any state")[1].split("| # | From |")[0]
    intro = " ".join(intro.split())
    listed = re.search(r"A result row of an executor step \(([^)]*)\)", intro).group(1)  # type: ignore[union-attr]
    executor = frozenset(expand(listed))
    every = re.search(r"Every result row has, before its own guards, (.*?) only;", intro)
    more = re.search(r"also has, after it, (.*?); and its column Recorded", intro)
    result = tuple(c for c in in_brackets(every.group(1)) if c in CODES)  # type: ignore[union-attr]
    executor_more = tuple(c for c in in_brackets(more.group(1)) if c in CODES)  # type: ignore[union-attr]
    return executor, result, result + executor_more


def expand(listed: str) -> list[str]:
    """The rows of a list such as `I6 to I9, I13 and G4`, in order: a range stays in the table of
    its first row. An identifier joined to a word by a hyphen names a finding, not a row (the
    check N-S1 of I46)."""
    rows: list[str] = []
    for table, start, end in re.findall(r"(?<![\w-])([ISGP])(\d+)(?: to [ISGP](\d+))?", listed):
        if end:
            rows.extend(f"{table}{k}" for k in range(int(start), int(end) + 1))
        else:
            rows.append(f"{table}{start}")
    return rows


GUARD_WORDS = re.compile(
    r"(?P<without>As (?P<w>[IS]\d+), without the guard on the items)"
    r"|(?P<holds>As the table says)"
    r"|As (?P<alias>[IS]\d+)\b"
    r"|[Tt]he guards of (?P<of>I\d+)"
    r"|(?P<failing>the guards of the failing row)"
    r"|(?P<outcome>[Tt]he guards of the row of its outcome)"
    r"|(?P<ready>\bready \(R19\))"
    r"|(?P<subject>subject guards \(R15\))"
    r"|(?P<handover>hand-over valid and within its budget\b(?! \())"
)


def own_guards(row: str, rows: dict[str, list[str]]) -> list[str]:
    """The codes of the guards of a row, in the order of its column Guard, without the guards
    that every result row has: each code written in brackets, and each reference resolved to the
    codes it names. "As the table says" (I32) is the removal of a hold by an approver (R14), an
    answer keeping the guards of G4 (table Holds, column Removed by); "hand-over valid and
    within its budget" (S5) are the guards of S2, whose codes the table Errors lists for S2 and
    S5."""
    cell = rows[row][3]
    events: list[tuple[int, list[str]]] = []
    for match in GUARD_WORDS.finditer(cell):
        group = match.lastgroup
        if group == "without":
            alias = match.group("w")
            named = [c for c in own_guards(alias, rows) if c != ITEMS_UNCHECKED]
        elif group == "alias":
            named = own_guards(match.group("alias"), rows)
        elif group == "of":
            named = own_guards(match.group("of"), rows)
        else:
            named = {
                "holds": ["actor_not_authorised", "option_unknown"],
                "failing": ["failing_row"],
                "outcome": ["outcome_row"],
                "ready": list(readiness_codes()),
                "subject": list(subject_codes()),
                "handover": ["handover_input", "handover_budget"],
            }[group or ""]
        events.append((match.start(), named))
    events.extend((index, [word]) for index, word in bracketed_words(cell) if word in CODES)
    # "For a `<input>`, ..." binds the codes after it, to the end of the cell, to that input.
    bound = re.search(r"\bFor a `(\w+)`,", cell)
    if bound:
        assert bound.group(1) in INPUTS, cell
    return [
        f"{code}@{bound.group(1)}" if bound and index > bound.start() else code
        for index, named in sorted(events, key=lambda e: e[0])
        for code in named
    ]


def guards(row: str, rows: dict[str, list[str]], inputs_of_row: list[str]) -> list[str]:
    """The codes of every guard of a row: those of a result row first, then its own."""
    executor, result, executor_result = result_rows()
    prefix: tuple[str, ...] = ()
    if row in executor:
        prefix = executor_result
    elif set(inputs_of_row) & RESULT_INPUTS:
        prefix = result
    return [*prefix, *own_guards(row, rows)]


def before(row: str, rows: dict[str, list[str]]) -> str:
    """The rows a row is evaluated before: every row for the row the introduction of the table
    Issue transitions names, and the rows of "has priority over" in its column Guard."""
    first = re.search(r"Row (I\d+) is evaluated before every other row", " ".join(SPEC.split()))
    if first and first.group(1) == row:
        return "all"
    priority = re.search(r"has priority over ([^.;]*)", rows[row][3])
    return " ".join(expand(priority.group(1))) if priority else "-"


def consume(text: str, phrases: tuple[tuple[str, tuple[str, ...]], ...]) -> tuple[list[str], str]:
    """The values of the phrases found in `text`, in the order of `phrases`, and `text` with
    each phrase found blanked, so that a later and shorter phrase never reads a part of an
    earlier one. Each phrase is a regular expression; `{r}` in a value is the group `r`."""
    found, rest = consume_at(text, phrases)
    return [value for _, value in found], rest


def consume_at(
    text: str, phrases: tuple[tuple[str, tuple[str, ...]], ...]
) -> tuple[list[tuple[int, str]], str]:
    """As `consume`, each value with the position of its phrase in `text`."""
    found: list[tuple[int, str]] = []
    for pattern, values in phrases:
        for match in re.finditer(pattern, text):
            groups = {name: value for name, value in match.groupdict().items() if value}
            found.extend((match.start(), value.format(**groups)) for value in values)
            text = text[: match.start()] + " " * (match.end() - match.start()) + text[match.end() :]
    return found, text


# The effects of the column To, each phrase of the specification with the effects it names, in the
# order the reader tries them; the names are those of `Effect` in `transitions.rs`, as the test
# `state_table.rs` writes them. A phrase that names no effect maps to nothing: a target, a
# condition or a note. "Dispatch closed" is the close of the dispatch by its own result in a
# result row, and its cancellation otherwise (I33: "every other row that closes a dispatch by
# another input keeps it there too").
CLOSED = "dispatch_closed_or_cancelled"
EFFECT_PHRASES: tuple[tuple[str, tuple[str, ...]], ...] = (
    (
        r"the resumption of R91: .*?with no event of its own; `base_moved` and `awaited_lane`"
        r" cleared",
        ("if:resumes_from_base/base_resumed", "base_moved_cleared", "awaited_lane_cleared"),
    ),
    (
        r"`closed_pull_request` restored as `pull_request` with its head, `heads`, `checks`,"
        r" `seen_checks` and `head_pending` as recorded at the close, and dropped",
        ("closed_pull_request_restored", "closed_pull_request_dropped"),
    ),
    # I26: the effects of the row of a moved head (`moved_head_row`), which records the head.
    (r"that head is then recorded as by a `pull_request_synchronized`", ()),
    # I26: the hold of the reopen, `pull_request_closed`.
    (
        r"\bhold removed(?=; `pull_request` when the issue is at `pull_request` or `merge`)",
        ("hold_removed:pull_request_closed",),
    ),
    # Notes and conditions, each with its row: they name no effect of their own.
    # I26: the events recorded, and the effects of the row of a moved head (`moved_head_row`).
    (r"the only observed event recorded is `pull_request_reopened`", ()),
    (r"its observed event is not recorded and no synthetic event is added", ()),
    (r"the effects of that row apply", ()),
    (r"against the restored pull request", ()),
    # I3: the condition of `items_due`.
    # I53: the effects of the row it selects (`selected_row`); G7: the effects of the approval.
    (r"The state and the effects of the row I\d+, I\d+ or I\d+ that the observation selects", ()),
    (r"the effect of `approved` of its kind", ()),
    # I10: a condition of the target `pull_request`. I32: a condition of the target.
    (r"the changed paths at that head are recorded", ()),
    (r"`no_unit_acknowledged` is set", ()),
    # I39, I43, I51; I42; I51: what does not change.
    (r"no attempt counted", ()),
    (r"no `attempt_failed` and no count of R27 changes", ()),
    (r"no count of R27 changed", ()),
    # I19: the pull request stays. I49: the checks are applied later, by I44.
    (r"pull request kept", ()),
    (r"applied by I44 when the dispatch closes", ()),
    (r"dispatch closed and kept in `cancelled_dispatches`", ("dispatch_cancelled",)),
    (r"dispatch closed", (CLOSED,)),
    (r"not checked out", ("released",)),
    (r"checked out", ("checked_out",)),
    (r"dispatch open", ("dispatch_opened",)),
    (
        r"`items_due` set to the items of the kind `requirement` checked and not confirmed",
        ("items_due_set",),
    ),
    (
        r"a hold `(?P<r>\w+)` removed with `closed_pull_request`",
        ("hold_removed:{r}", "closed_pull_request_dropped"),
    ),
    (
        r"while the hold `(?P<r>\w+)` remains, that hold removed with `closed_pull_request`",
        ("hold_removed:{r}", "closed_pull_request_dropped"),
    ),
    (
        r"a hold `(?P<r>\w+)` with the code `status_change_unapproved` removed",
        ("hold_removed:{r}",),
    ),
    (r"\b[Hh]old removed", ("named_hold_removed",)),
    (r"That hold removed", ("named_hold_removed",)),
    (r"\bhold `(?P<r>\w+)`", ("hold:{r}",)),
    (r"\bholds cleared", ("holds_cleared",)),
    (r"\battempt plus one", ("attempt_plus_one",)),
    (r"\bretries plus one", ("retries_plus_one",)),
    (r"`agent_questions` plus one", ("agent_questions_plus_one",)),
    (r"\bhead recorded", ("head_recorded",)),
    (r"`checks` set for that head as the field `seen_checks` says", ("head_recorded",)),
    (r"`head_pending` false", ("head_pending_cleared",)),
    (r"`head_pending`", ("head_pending",)),
    (r"`checks` updated", ("checks_updated",)),
    (r"conclusions kept in `pending_checks`", ("pending_checks_kept",)),
    (
        r"the conclusions of a check run are applied to `seen_checks` at its head",
        ("seen_checks_kept",),
    ),
    (r"`verified_head` set to that head", ("verified_head_set",)),
    (r"`verified_head` cleared", ("verified_head_cleared",)),
    # I16, I17; I20, I22, I25, I39 ((p) of T7a, decided by the maintainer on 2026-12-23).
    (r"the merge gate opened", ("merge_gate_opened",)),
    (r"the merge gate waived", ("merge_gate_waived",)),
    (r"the merge gate cleared", ("merge_gate_cleared",)),
    # I25: what the close of the pull request leaves to the return from `merge`.
    (r"a waived gate being cleared by the return from `merge` that follows", ()),
    (r"pull request recorded", ("pull_request_recorded",)),
    (r"pull request cleared and kept in `closed_pull_request`", ("pull_request_closed_kept",)),
    (r"`closed_pull_request` deleted", ("closed_pull_request_dropped",)),
    (r"`pull_request_step_completed` set", ("pull_request_step_completed",)),
    (r"`pull_request_pass_completed` set", ("pull_request_pass_completed",)),
    (r"`pull_request_pass_completed` cleared", ("pull_request_pass_cleared",)),
    (r"`changed_paths` recorded with their head", ("changed_paths_recorded",)),
    (r"the items of R71 reopened", ("items_reopened",)),
    (r"the review step abandoned and `panel_repeated` cleared", ("review_abandoned",)),
    (r"lease extended", ("lease_extended",)),
)

# A word that names a change of the state: a part of the column To that holds one and that no
# phrase of `EFFECT_PHRASES` read fails the reader, so that no effect is dropped.
EFFECT_WORD = re.compile(
    r"\b(?:hold|holds cleared|checked out|dispatch open|dispatch closed|attempt|plus one|"
    r"cleared|set|recorded|removed|kept|restored|deleted|dropped|updated|reopened|"
    r"step abandoned|extended|false|reset|counted)\b|`head_pending`|`checks`"
)

# The effects that the specification writes in a column other than To: the hold of an unlinked
# pull request in the column Guard of I15, and in the column Recorded the counts of `failures`
# (I10, I11), the release of a checkout (`checkout_released`, under the clause of I4) and the hold
# removed with the withdrawal of the question of I46 (I43, I48).
GUARD_EFFECT_PHRASES: tuple[tuple[str, tuple[str, ...]], ...] = (
    (
        r"otherwise hold `reconciliation_required` when the issue is not held with that reason yet",
        (f"{UNLINKED}/{UNLINKED_ENTERS}/hold:reconciliation_required",),
    ),
)
RECORDED_EFFECT_PHRASES: tuple[tuple[str, tuple[str, ...]], ...] = (
    (r"the counts of the passing checks reset in `failures`", ("failures_reset",)),
    # I11: the counts of R27 by check (#505, decided by the maintainer on 2026-12-22).
    (r"the counts of the failing checks plus one in `failures`", ("failures_counted",)),
    # I4: the release of R88 at the hold, with no pull request (#48).
    (r"with no pull request, `checkout_released`", ("if:without_pull_request/released",)),
    (r"`checkout_released`", ("released",)),
    (
        r"when the question of I46 is pending, `gate_withdrawn` for it, its hold removed",
        (f"{NO_UNIT_QUESTION}/hold_removed:question",),
    ),
    (
        r"`checklist_item_checked` and `checklist_item_confirmed` of the `requirement` items",
        ("if:last_lens/review_items_confirmed:requirement",),
    ),
    (
        r"`checklist_item_checked` and `checklist_item_confirmed` of the `command` items",
        ("if:required_checks_listed/review_items_confirmed:command",),
    ),
    # I17 waives the merge gate only with a required check (R78): the condition always holds.
    (r"the checklist events of I16", ("review_items_confirmed:command",)),
)

# R38: "THE ENGINE SHALL record the conclusion of every required check at the head it ran on": a
# check run at the recorded head updates `checks`, written in the column Input.
CHECKS_AT_THE_RECORDED_HEAD = re.compile(
    r"`pull_request_checks_completed`[^;]*? at the recorded head"
)

# A clause of the column To bound to one input of the row, up to the end of the clause: "for a
# `<input>`," (I39, I43).
FOR_INPUT = re.compile(r"\bfor a `(?P<input>\w+)`[^;]*")


def scoped(value: str, input_name: str, inputs_of_row: list[str]) -> str:
    """`value` bound to `input_name`, as `<input>/<effect>`, when the row has another input."""
    return f"{input_name}/{value}" if len(inputs_of_row) > 1 else value


# The clauses of the column To under which a part of it applies, by row: the phrase and the
# clause, as `state_table.rs` writes `Effect::If`; an effect read inside the phrase carries it.
STATUS_CHANGE_REMOVED = (
    r"a hold `reconciliation_required` with the code `status_change_unapproved` removed",
    ("if:status_change_hold",),
)
EFFECT_CONDITIONS: dict[str, tuple[tuple[str, tuple[str, ...]], ...]] = {
    "I3": ((r"for a dispatch of `review`, `items_due` set", ("if:review_requested",)),),
    "I10": ((r"`pull_request_pass_completed` cleared when it moves", ("if:review_skipped",)),),
    "I13": ((r"`pull_request_pass_completed` cleared when it moves", ("if:last_lens",)),),
    # R83: only the questions of the categories `decision` and `methodology_choice` count (#48,
    # reading confirmed by the orchestrator on 2026-12-22).
    "I25": ((r"the merge gate cleared when it is withdrawn", (MERGE_GATE_TO_WITHDRAW,)),),
    "I27": ((r"`agent_questions` plus one for those categories", ("if:question_counted",)),),
    "I31": ((r"when a dispatch was open, attempt plus one", ("if:dispatch_is_open",)),),
    "I32": (
        (
            r"for the answer rebuild to a question of the category lane overlap, attempt plus one",
            ("if:rebuilds",),
        ),
    ),
    "I43": (STATUS_CHANGE_REMOVED,),
    "I48": (STATUS_CHANGE_REMOVED,),
    "I50": (STATUS_CHANGE_REMOVED,),
    "I52": (
        (
            r"`verified_head` cleared when that step comes before `verify`",
            ("if:refuted_before_verify",),
        ),
        (r"when that step is `build`, attempt plus one", ("if:refuted_at_build",)),
    ),
    "I53": (
        (
            r"under R79, for an issue not yet held with it, hold `reconciliation_required`",
            ("if:status_change_enters_hold",),
        ),
        (r"under R85, hold `question`", ("if:lane_overlap_asked",)),
    ),
}


# The definition of the field `awaited_lane` (section Machines and state), which I1 and I2 apply.
AWAITED_LANE_CLEARED = re.compile(
    r"\| `awaited_lane` \|[^|]*cleared by the next `checkout_acquired` of the issue"
)


def effects(row: str, rows: dict[str, list[str]], inputs_of_row: list[str]) -> list[str]:
    """The effects of a row, sorted: the phrases of its column To, every part of which that
    names a change of the state must be read, each bound to its input after "for a `<input>`,";
    the effects written in its columns Guard and Recorded; the close of the dispatch of a result
    row by its own result; and the update of `checks` of R38, bound to its input."""
    cells = rows[row]
    result_row = bool(set(inputs_of_row) & RESULT_INPUTS)
    closed = "dispatch_closed" if result_row else "dispatch_cancelled"
    text = unbracketed(cells[5])
    scopes = [
        (match.start(), match.end(), match.group("input"))
        for match in FOR_INPUT.finditer(text)
        if match.group("input") in inputs_of_row
    ]
    clauses = spans(row, "To", text, EFFECT_CONDITIONS.get(row, ()))
    read, rest = consume_at(text, EFFECT_PHRASES)
    found: list[str] = []
    for at, value in read:
        value = closed if value == CLOSED else value
        bound = [name for start, end, name in scopes if start <= at < end]
        found.extend(
            f"{bound[0]}/{name}" if bound else name for name in prefixed(value, at, clauses)
        )
    left = EFFECT_WORD.search(rest)
    assert not left, f"{row}: a part of the column To that names an effect is not read: {rest!r}"
    found.extend(consume(unbracketed(cells[3]), GUARD_EFFECT_PHRASES)[0])
    found.extend(consume(unbracketed(cells[6]), RECORDED_EFFECT_PHRASES)[0])
    if result_row:
        found.append("dispatch_closed")
    # The field `awaited_lane` of section Machines and state is "cleared by the next
    # `checkout_acquired` of the issue": every row that records it clears it (I1, I2).
    if re.search(r"`checkout_acquired`", unbracketed(cells[6])):
        assert AWAITED_LANE_CLEARED.search(" ".join(SPEC.split())), "the field awaited_lane"
        found.append("awaited_lane_cleared")
    if CHECKS_AT_THE_RECORDED_HEAD.search(unbracketed(input_cell(row, rows))):
        found.append(scoped("checks_updated", "pull_request_checks_completed", inputs_of_row))
    return sorted(set(found))


def input_cell(row: str, rows: dict[str, list[str]]) -> str:
    """The column Input of a row, with "As I<k>" replaced by the column Input of that row."""
    text = rows[row][2]
    alias = re.match(r"As (I\d+)", text)
    return rows[alias.group(1)][2] + text[alias.end() :] if alias else text


def from_cell(row: str, rows: dict[str, list[str]]) -> str:
    """The column From of a row, with "As I<k>" replaced by the column From of that row."""
    text = rows[row][1]
    alias = re.match(r"As (I\d+)", text)
    return rows[alias.group(1)][1] + text[alias.end() :] if alias else text


# The selectors of a row, as `state_table.rs` writes the clauses of `Select`: `<selector>`,
# `not:<selector>`, `when:<condition>`, `unless:<condition>`, `not_row:<row>`, and
# `<input>/<clause>` for a clause of one input. Each phrase of the columns From, Input and Guard
# with the clauses it names, in the order the reader tries them in each column.
FROM_SELECTORS: tuple[tuple[str, tuple[str, ...]], ...] = (
    (r"no pull request recorded", ("not:pull_request_recorded",)),
    (r"pull request recorded|with a pull request", ("pull_request_recorded",)),
    (r"\b(?:no|without|with no) dispatch", ("not:dispatch_is_open",)),
    (r"dispatch open|with a dispatch", ("dispatch_is_open",)),
    (r"held with `pull_request_closed`", ("held_pull_request_closed",)),
    (r"^`N`, held$", ("held",)),
    (r"kind `question`", ("question_gate",)),
    # G5: a resolved gate only as an approved merge gate (review of #515).
    (r"`resolved` for an approved merge gate", ("withdrawable_gate",)),
)
INPUT_SELECTORS: tuple[tuple[str, tuple[str, ...]], ...] = (
    (r"^Any observation whose `external_id` is recorded$", ("external_id_recorded",)),
    (
        r"^Any observation of the issue not consistent with it\b",
        ("inconsistent_with_terminal_state",),
    ),
    (r"`approval` rejecting the merge gate", ("approval/not:decision_approve",)),
    (
        r"`pull_request_review_submitted` with the state `changes_requested` at the recorded head",
        (
            "pull_request_review_submitted/changes_requested",
            "pull_request_review_submitted/observed_at_recorded_head",
        ),
    ),
    (r"\bat (?:the head )?`verified_head`", ("observed_head_is_verified",)),
    (r"at a head other than `verified_head`", ("not:observed_head_is_verified",)),
    (r"at a head `h` for which `stale_head` holds", ("when:stale_head",)),
    (r"at a head of the pull request not in `heads`", ("head_not_in_heads",)),
    (r"at the recorded head", ("observed_at_recorded_head",)),
    (r"not marked as caused by the closing pull request", ("not:closed_by_pull_request",)),
    (r"marked as caused by the closing pull request", ("closed_by_pull_request",)),
    (r"of the number of `closed_pull_request`", ("reopens_closed_pull_request",)),
    (r"without a hand-over", ("not:handover_carried",)),
    (r"with a hand-over", ("handover_carried",)),
    (r"with decision `approve`", ("decision_approve",)),
    (r"with decision `reject`", ("not:decision_approve",)),
    (r"failing G2 to G4", ("guards_fail",)),
    (r"every check passed", ("verification_passed",)),
    (r"a check failed or an item that `verify` confirms failed", ("not:verification_passed",)),
    (r"the last lens", ("last_lens",)),
    (r"that refutes at least one item", ("refutes_item",)),
    (
        r"whose status changes hold a person transition that R79 does not allow, or whose paths"
        r" overlap another active lane",
        ("status_or_lane_conflict",),
    ),
    (r"other than the cases of (?P<a>I\d+) and (?P<b>I\d+)", ("not_row:{a}", "not_row:{b}")),
    (
        r"whose gate class is not in the effective set of person gates, outside the floor",
        ("gate_class_waived",),
    ),
)
GUARD_SELECTORS: tuple[tuple[str, tuple[str, ...]], ...] = (
    (r"\bnot (?P<r>[IGS]\d+)\b", ("not_row:{r}",)),
    (
        r"an executor step, turns at least the limit, not a dispatch of `review` covered by the"
        r" reserve",
        ("turn_limit_reached",),
    ),
    (r"`now` not earlier than the end of the lease", ("lease_end_reached",)),
    (r"limits of R27 not reached", ("not:attempt_limits_reached",)),
    (r"limits of R27 reached", ("attempt_limits_reached",)),
    (
        r"a lens of R49 has not voted yet, or the tally of R9 gives `covered` for every unit",
        ("lens_pending_or_all_covered",),
    ),
    (r"the tally gives a unit `uncovered`", ("tally_uncovered",)),
    (
        r"the tally gives no unit `uncovered` and a unit `needs_validation`",
        ("tally_needs_validation",),
    ),
    (
        r"neither `required_checks_green` nor `required_check_failed` holds.*?or"
        r" `verified_head_unpublished` holds.*?while the `pull_request` step has not completed"
        r" or the issue is checked out",
        ("checks_undecided_or_step_pending",),
    ),
    (
        r"the `pull_request` step has completed and the issue is not checked out",
        ("pull_request_step_done",),
    ),
    (r"the run reports a required check failed", ("run_reports_a_failure",)),
    (
        r"not at `merge`, or at `merge` while `required_check_failed` does not hold",
        ("no_failure_at_merge",),
    ),
    (
        r"at `pull_request`, `verified_head_unpublished` does not hold",
        ("unless:verified_head_unpublished",),
    ),
    (r"under `moved_after_verify` I39 applies instead", ()),
    (r"under `verified_head_unpublished` I51", ()),
    (r"`required_checks_green`", ("when:required_checks_green",)),
    (r"`required_check_failed`", ("when:required_check_failed",)),
    (r"`at_verified_head`", ("when:at_verified_head",)),
    (r"the merge gate class of the issue is a person gate", ("merge_gate_kept",)),
    (r"the merge gate class of the issue is waived", ("not:merge_gate_kept",)),
    (
        r"every item of the checklist other than the `command` items of the phase `review` is"
        r" confirmed or dropped|the items as I16",
        ("items_confirmed_or_dropped",),
    ),
    (
        r"an item of the checklist other than the `command` items of the phase `review` is"
        r" neither confirmed nor dropped",
        ("not:items_confirmed_or_dropped",),
    ),
    (r"merge gate `approved` or waived", ("merge_gate_approved_or_waived",)),
    (r"the `head_sha` of the merge equals the recorded head", ("merged_at_recorded_head",)),
    (r"retries below `limits.executor_retries`", ("not:retries_exhausted",)),
    (r"retries at least `limits.executor_retries`", ("retries_exhausted",)),
    (r"at `review`, the head equals `verified_head`", ("review_at_verified_head",)),
    (r"the task has no coverage unit", ("no_coverage_unit",)),
    (
        r"the type of the branch of the task, its `branch_type` or `feat` when it names none, is"
        r" not a type of the recorded policy",
        ("branch_type_outside_policy",),
    ),
    (r"the tier computed with these paths is `small`", ("tier_small",)),
    (r"the result refutes an item", ("refutes_item",)),
    (r"R79 or R85 holds", ("status_or_lane_conflict",)),
    (r"the input carries no hand-over", ("not:handover_carried",)),
    (r"the input carries a hand-over", ("handover_carried",)),
    (r"the subject guards of the kind hold", ("subject_guards_hold",)),
    (r"a `counter_review_recorded` of its subject", ("counter_review_recorded",)),
    (r"The tier, for `merge`, computed by the engine at the recorded head", ("merge_waivable",)),
)

# The selectors of a check run at the pull request (`check_run_at_the_pull_request` in the core):
# a pull request recorded, no dispatch, and a check run at the recorded head (I16, I17, I20, I51,
# I54), read as one clause.
CHECK_RUN_AT_THE_PULL_REQUEST = frozenset(
    {"pull_request_recorded", "not:dispatch_is_open", "observed_at_recorded_head"}
)

# The rows whose selectors the specification writes only in prose that the phrases above cannot
# read reliably: each with the row, the column and the words of the prose it transcribes, which a
# test keeps in the specification, and the clauses that prose states.
SELECTOR_EXCEPTIONS: dict[str, tuple[tuple[str, int, tuple[str, ...]], tuple[str, ...]]] = {
    # The column Input binds each clause to one input of four, and `verified_head_unpublished`
    # only in brackets.
    "I39": (
        (
            "I39",
            2,
            (
                "`pull_request_opened` or `pull_request_synchronized` at the branch of the issue,"
                " at a head other than `verified_head`",
                "at `pull_request` with a pull request recorded and no dispatch,"
                " `pull_request_checks_completed` at the recorded head while `moved_after_verify`"
                " and `required_checks_green` hold",
                "(under `verified_head_unpublished`, I51 instead",
                "or, at once, the issue reaching `pull_request` with no dispatch",
                "under `moved_after_verify` (section Named conditions)",
            ),
        ),
        (
            "chained/when:moved_after_verify",
            "pull_request_checks_completed/at_pull_request",
            "pull_request_checks_completed/check_run_at_the_pull_request",
            "pull_request_checks_completed/unless:verified_head_unpublished",
            "pull_request_checks_completed/when:moved_after_verify",
            "pull_request_checks_completed/when:required_checks_green",
            "pull_request_opened/not:observed_head_is_verified",
            "pull_request_synchronized/not:observed_head_is_verified",
        ),
    ),
    # G1 is selected when G7 is not: written in the column Guard of G7.
    "G1": (("G7", 3, ("; otherwise G1",)), ("not_row:G7",)),
}


def selectors(row: str, rows: dict[str, list[str]], inputs_of_row: list[str]) -> list[str]:
    """The selectors of a row, sorted: the phrases of its columns From, Input and Guard, or the
    clauses of `SELECTOR_EXCEPTIONS`."""
    if row in SELECTOR_EXCEPTIONS:
        (source, column, prose), transcribed = SELECTOR_EXCEPTIONS[row]
        for words in prose:
            assert words in rows[source][column], (
                f"{row}: the prose it transcribes changed: {words}"
            )
        return sorted(transcribed)
    found = [
        *consume(unbracketed(from_cell(row, rows)), FROM_SELECTORS)[0],
        *consume(unbracketed(input_cell(row, rows)), INPUT_SELECTORS)[0],
        *consume(unbracketed(rows[row][3]), GUARD_SELECTORS)[0],
    ]
    clauses = set(found)
    if (
        "pull_request_checks_completed" in inputs_of_row
        and clauses >= CHECK_RUN_AT_THE_PULL_REQUEST
    ):
        clauses = (clauses - CHECK_RUN_AT_THE_PULL_REQUEST) | {"check_run_at_the_pull_request"}
    return sorted(clauses)


def row_number(row: str) -> tuple[str, int]:
    """The order of a row identifier: its table, then its number."""
    return row[0], int(row[1:])


def transition_lines(text: str = SPEC) -> list[str]:
    """The lines of the rows of the tables Issue, Session and Gate transitions of `text`, and the
    line of the identifiers of the table Project transitions."""
    kinds = catalogue()
    rows = {cells[0]: cells for cells in tables(text, "| # | From |")}
    assert rows, "no transition table"
    lines: list[str] = []
    projects = []
    for row, cells in rows.items():
        table = row[0]
        if table == "P":
            projects.append(row)
            continue
        lines.append(
            " | ".join(
                [
                    f"row {row}",
                    "from " + " ".join(sorted(set(sources(table, cells[1], rows)))),
                    "input " + " ".join(sorted(set(input_names(cells[2], rows)))),
                    "guards " + (" ".join(guards(row, rows, inputs(cells[2], rows))) or "-"),
                    "before " + before(row, rows),
                    "to " + " ".join(sorted(set(conditioned_targets(row, table, cells[5])))),
                    "holds " + (" ".join(entered(row, rows, inputs(cells[2], rows))) or "-"),
                    "attempt " + ("yes" if "attempt plus one" in cells[5] else "no"),
                    "records " + (" ".join(recorded(row, cells[6], kinds)) or "-"),
                    "effects " + (" ".join(effects(row, rows, inputs(cells[2], rows))) or "-"),
                    "selectors " + (" ".join(selectors(row, rows, inputs(cells[2], rows))) or "-"),
                ]
            )
        )
    lines.append("outside " + " ".join(sorted(projects, key=row_number)))
    return lines


def condition_lines() -> list[str]:
    """The named conditions with the places that cite them (section Named conditions)."""
    lines = []
    for name, _, cited in tables(section(SPEC, "Named conditions"), "| Name |"):
        # A name is written with its argument when it has one: `new_head(h)`.
        condition = re.match(r"`([a-z_]+)", name).group(1)  # type: ignore[union-attr]
        errors = re.search(r"section Errors \(([^)]*)\)", cited)
        rest = unbracketed(cited)
        rows = [part for part in rest.split(", ") if ROW_ID.fullmatch(part)]
        elsewhere = [
            part
            for part in rest.split(", ")
            if not ROW_ID.fullmatch(part) and part != "section Errors"
        ]
        codes = sorted(TICKED.findall(errors.group(1))) if errors else []
        lines.append(
            " | ".join(
                [
                    f"condition {condition}",
                    "rows " + (" ".join(sorted(rows, key=row_number)) or "-"),
                    "errors " + (" ".join(codes) or "-"),
                    "elsewhere " + ("; ".join(elsewhere) or "-"),
                ]
            )
        )
    return lines


def code_lines() -> list[str]:
    """The codes of section Errors, each with its severities."""
    lines = []
    for cells in tables(section(SPEC, "Errors"), "| Requirement or row |"):
        severities = sorted({part.strip() for part in unbracketed(cells[3]).split(",")})
        assert set(severities) <= {"refusal", "recorded", "readiness"}, cells
        for code in TICKED.findall(cells[1]):
            lines.append(f"code {code} | " + " ".join(severities))
    return sorted(lines)


DECISIONS = {
    "Person gate": "person_gate",
    "Waived": "waived",
    "Waived, critical": "waived_critical",
}


def profile_lines() -> list[str]:
    """The rows of the table Profiles above the floor: the classes and each decision."""
    lines = []
    for cells in tables(section(SPEC, "Autonomy profiles"), "| Gate class |"):
        name = unbracketed(cells[0])
        if not name.startswith("`"):
            continue
        tier = re.match(r"`merge` of the tier `(\w+)`", name)
        categories = re.match(r"`question` of the (?:category|categories) (.*)", name)
        if tier:
            classes = [f"merge:{tier.group(1)}"]
        elif categories:
            classes = [f"question:{c}" for c in TICKED.findall(categories.group(1))]
        else:
            classes = TICKED.findall(name)
        decisions = []
        for cell in cells[1:]:
            words = cell.split(":")[0]
            words = re.sub(r", with the resolution .*", "", words)
            decisions.append(DECISIONS[words])
        lines.append(f"profile {' '.join(classes)} | " + " ".join(decisions))
    return lines


def verifier_rows() -> list[str]:
    """The rows of a result at `review` that record the checklist events, in their order."""
    rows = {cells[0]: cells for cells in tables(SPEC, "| # | From |")}
    return sorted(
        (
            row
            for row, cells in rows.items()
            if row.startswith("I")
            and "review" in sources("I", cells[1], rows)
            and "checklist_events" in recorded(row, cells[6], catalogue())
        ),
        key=row_number,
    )


def checklist_lines() -> list[str]:
    """The table Cycle phases and the column Confirmed by of the table Evidence kinds."""
    checklists = section(SPEC, "Checklists")
    lines = []
    for phase, states, left, checked in tables(checklists, "| `cycle_phase` |"):
        by = (
            "engine"
            if checked.startswith("Derived by the engine")
            else " ".join(TICKED.findall(checked))
        )
        lines.append(
            " | ".join(
                [
                    f"phase {TICKED.match(phase).group(1)}",  # type: ignore[union-attr]
                    "states " + " ".join(TICKED.findall(states)),
                    "left " + " ".join(ROW_ID.findall(left)),
                    "checked " + by,
                ]
            )
        )
    for cells in tables(checklists, "| `evidence_kind` |"):
        kind = TICKED.match(cells[0]).group(1)  # type: ignore[union-attr]
        outside, _, review = cells[3].partition("for the phase `review`")
        if outside.startswith("The engine"):
            who, at = "engine", ROW_ID.findall(outside)
        else:
            # A verifier of `review` answers the item in the result of its dispatch: the rows
            # written, which are the rows of a result at `review` whose column Recorded writes the
            # checklist events.
            assert outside.startswith("A verifier of `review`"), cells
            who, at = "agent", ROW_ID.findall(unbracketed(outside))
            assert at == verifier_rows(), (at, verifier_rows())
        parts = [f"evidence {kind}", f"outside {who} " + " ".join(at)]
        parts.append("review " + ("engine " + " ".join(ROW_ID.findall(review)) if review else "-"))
        lines.append(" | ".join(part.strip() for part in parts))
    return lines


def outcome_lines() -> list[str]:
    """The outcomes of a `step_result` of the table Inputs, which the result rows of the table
    Issue transitions are the only ones to take (R18): `changes_requested` is not one (#357)."""
    outcomes = step_result_outcomes()
    rows = tables(SPEC, "| # | From |")
    taken = {o for cells in rows for o in re.findall(r"outcome `(\w+)`", unbracketed(cells[2]))}
    assert taken == set(outcomes), (taken, outcomes)
    return ["outcomes step_result | " + " ".join(sorted(outcomes))]


def input_lines() -> list[str]:
    """The class of each input of the table Inputs (R4): the first word of its column Class."""
    lines: list[str] = []
    for cells in INPUT_ROWS:
        input_class = cells[1].split(",")[0].split()[0].lower()
        lines.extend(f"input {name} | class {input_class}" for name in TICKED.findall(cells[0]))
    return lines


# The effects and the targets of the removal of each hold, read from the last column of the table
# Holds (and, for `turn_limit`, from the column Removed by: the raise of its limit), as
# `state_table.rs` writes `HOLDS`; each phrase must be written in its cell. A cell that names no
# phrase is "None": no effect and no target.
RETRY = ("attempts_reset", "if:at_build_or_later/build")
HOLD_REMOVALS: dict[str, tuple[int, tuple[tuple[str, tuple[str, ...], tuple[str, ...]], ...]]] = {
    "turn_limit": (
        2,
        (
            (
                r"`limits_set` with `limits.turns_per_issue` above `turns`",
                ("turns_below_limit",),
                (),
            ),
        ),
    ),
    "executor_failure": (
        4,
        ((r"retries and the repetition of the panel reset", ("retries_reset",), ()),),
    ),
    "pull_request_closed": (
        4,
        (
            (
                r"After an unblock: `build` from `build` or a later state, otherwise the step the"
                r" issue is at, restarted, as the answer `retry`,"
                r" and `closed_pull_request` dropped",
                ("closed_pull_request_dropped",),
                (RETRY[1],),
            ),
            (r"the removal closes an open dispatch", ("dispatch_cancelled",), ()),
        ),
    ),
    "stopped_by_policy": (
        4,
        (
            (
                r"As the answer `retry`: `attempt` set to 1, `failures` reset,"
                r" the issue to `build`",
                (RETRY[0],),
                (RETRY[1],),
            ),
        ),
    ),
}

# The answers that change the state, read from the last column of the row `question` of the table
# Holds, as `state_table.rs` writes `ANSWERS`: `<category>:<option>`, or `any` for every option.
# The answer `proceed` adds to `accepted_overlaps`, a field of the state that the model of one
# issue does not hold (#48, decided by the maintainer on 2026-12-19); the answer to
# `needs_validation` of I38 keeps the issue at `review` and changes nothing.
ANSWER_PHRASES: tuple[tuple[str, str, tuple[str, ...], tuple[str, ...]], ...] = (
    (
        r"answer `retry` sets `attempt` to 1, resets `failures` and moves the issue to `build` from"
        r" `build` or a later state",
        "repeated_failure:retry",
        (RETRY[0],),
        (RETRY[1],),
    ),
    (
        r"answer `stop` replaces the hold with `stopped_by_person`",
        "repeated_failure:stop",
        ("hold:stopped_by_person",),
        (),
    ),
    (r"answer `rebuild`.*?moves the issue to `build`", "lane_overlap:rebuild", (), ("build",)),
    (r"answer `wait`.*?sets `awaited_lane`", "lane_overlap:wait", ("awaited_lane_set",), ()),
    (
        r"answer `proceed` adds the paths and the lane of the question to `accepted_overlaps`",
        "lane_overlap:proceed",
        ("overlaps_accepted",),
        (),
    ),
    (
        r"for `needs_validation` of I46.*?the answer sets `no_unit_acknowledged`",
        "no_coverage_unit:any",
        ("no_unit_acknowledged",),
        (),
    ),
)


def joined(words: tuple[str, ...] | list[str]) -> str:
    """`words` sorted, each once, joined by spaces; `-` when there is none."""
    return " ".join(sorted(set(words))) or "-"


def hold_lines() -> list[str]:
    """The table Holds: for each reason, whether a person may remove it, the effects and the
    target of its removal; then the answers that change the state."""
    lines: list[str] = []
    rows = tables(SPEC, "| Reason | Entered by |")
    for cells in rows:
        reason = ticked(cells[0])
        column, phrases = HOLD_REMOVALS.get(reason, (4, ()))
        text = " ".join(unbracketed(cells[column]).split())
        effects: list[str] = []
        to: list[str] = []
        for pattern, found_effects, found_to in phrases:
            assert re.search(pattern, text), f"{reason}: {pattern}"
            effects.extend(found_effects)
            to.extend(found_to)
        if not phrases and reason != "question":
            assert text.startswith("None"), f"{reason}: {text}"
        person = "yes" if cells[3] == "Yes" else "no"
        lines.append(
            f"hold {reason} | person {person} | effects {joined(effects)} | to {joined(to)}"
        )
    question = next(cells for cells in rows if ticked(cells[0]) == "question")
    text = " ".join(unbracketed(question[4]).split())
    for pattern, answer, effects_of, to_of in ANSWER_PHRASES:
        assert re.search(pattern, text), f"question: {pattern}"
        lines.append(f"answer {answer} | effects {joined(effects_of)} | to {joined(to_of)}")
    return lines


def specification_lines() -> list[str]:
    """Every line the copy must hold, in its order."""
    return [
        *transition_lines(),
        *outcome_lines(),
        *condition_lines(),
        *code_lines(),
        *profile_lines(),
        *checklist_lines(),
        *input_lines(),
        *hold_lines(),
    ]


def copy_lines() -> list[str]:
    """The lines of the copy, without comments and blank lines."""
    text = COPY.read_text(encoding="utf-8")
    return [line for line in text.splitlines() if line and not line.startswith("#")]


def key(line: str) -> str:
    """The identifier of a line: its first two words."""
    return " ".join(line.split(" | ")[0].split()[:2])


def differences(spec: list[str], copy: list[str]) -> list[str]:
    """The lines that differ between the specification and the copy, each named by its key."""
    expected = {key(line): line for line in spec}
    found = {key(line): line for line in copy}
    assert len(expected) == len(spec), "two lines of one key"
    return [
        f"{name}:\n  spec: {expected.get(name)}\n  copy: {found.get(name)}"
        for name in sorted(expected.keys() | found.keys())
        if expected.get(name) != found.get(name)
    ]


def test_the_copy_holds_the_tables_of_the_specification() -> None:
    found = differences(specification_lines(), copy_lines())
    assert not found, "\n".join(found)


def test_a_change_of_a_selector_only_fails_with_the_identifier_of_its_row() -> None:
    # I0 takes only an observation whose `external_id` is recorded (R33): written as any
    # observation, the row differs from the copy in its selectors alone, named by I0.
    cell = "| Any observation whose `external_id` is recorded |"
    assert SPEC.count(cell) == 1
    changed = transition_lines(SPEC.replace(cell, "| Any observation |"))
    found = differences(changed, transition_lines())
    assert len(found) == 1, found
    assert found[0].startswith("row I0:"), found
    spec_line, copy_line = (line.split(": ", 1)[1] for line in found[0].splitlines()[1:])
    assert spec_line.split(" | ")[:-1] == copy_line.split(" | ")[:-1]
    assert spec_line.endswith("selectors -")
    assert copy_line.endswith("selectors external_id_recorded")


def test_the_module_of_the_state_machine_denies_wildcard_matches() -> None:
    # Plan rule 2: a new state, input or event kind fails to compile until every match names it.
    text = STATE.read_text(encoding="utf-8")
    assert "#![deny(clippy::wildcard_enum_match_arm)]" in text


def test_the_retired_row_i40_is_absent_from_the_tables() -> None:
    rows = {cells[0] for cells in tables(SPEC, "| # | From |")}
    assert "I40" not in rows
    assert {"I39", "I41"} <= rows


@pytest.mark.parametrize(
    ("cell", "expected"),
    [
        ("`a` (`b` (c)) d", "`a` d"),
        ("x (y), z", "x, z"),
    ],
)
def test_bracketed_text_is_not_read(cell: str, expected: str) -> None:
    assert unbracketed(cell) == expected


def test_a_state_that_n_excludes_is_not_a_source() -> None:
    assert "open" not in sources("I", "`N` except `open`", {})
    assert "pull_request" not in sources("I", "`N` other than `pull_request`, with a", {})


def test_a_state_named_as_a_condition_is_not_a_target() -> None:
    cell = "`pull_request` when the issue is at `pull_request` or `merge` at that moment"
    assert targets("I", cell) == ["pull_request"]


def test_a_part_of_the_column_to_that_names_an_unknown_effect_fails_the_reader() -> None:
    rows = {
        "I99": [
            "I99",
            "`N`",
            "`issue_closed`",
            "None",
            "Engine",
            "Same state, budget reset",
            "Nothing",
        ]
    }
    with pytest.raises(AssertionError, match="I99: a part of the column To"):
        effects("I99", rows, ["issue_closed"])


def test_a_dispatch_closed_by_another_input_is_cancelled() -> None:
    cells = [
        "I99",
        "`N`",
        "`step_result`",
        "None",
        "Engine",
        "Same state, dispatch closed",
        "Nothing",
    ]
    assert effects("I99", {"I99": cells}, ["step_result"]) == ["dispatch_closed"]
    cells[2] = "`issue_closed`"
    assert effects("I99", {"I99": cells}, ["issue_closed"]) == ["dispatch_cancelled"]


def test_a_phrase_read_once_is_not_read_again_by_a_shorter_phrase() -> None:
    found, rest = consume("dispatch closed and kept in `cancelled_dispatches`", EFFECT_PHRASES)
    assert found == ["dispatch_cancelled"]
    assert not rest.strip()


def test_every_exception_names_a_row_of_the_tables() -> None:
    rows = {cells[0] for cells in tables(SPEC, "| # | From |")}
    assert set(SELECTOR_EXCEPTIONS) <= rows
    assert all(source in rows for (source, _, _), _ in SELECTOR_EXCEPTIONS.values())


def test_the_clauses_of_a_check_run_at_the_pull_request_are_read_as_one() -> None:
    cells = [
        "I99",
        "`pull_request`, pull request recorded, no dispatch",
        "`pull_request_checks_completed` at the recorded head",
        "None",
        "Engine",
        "Unchanged",
        "Nothing",
    ]
    assert selectors("I99", {"I99": cells}, ["pull_request_checks_completed"]) == [
        "check_run_at_the_pull_request"
    ]


def test_an_effect_after_for_a_input_is_bound_to_that_input() -> None:
    cells = [
        "I99",
        "`review`",
        "`branch_changes_observed` or `pull_request_synchronized`",
        "None",
        "Engine",
        "`verify`, `verified_head` cleared; for a `branch_changes_observed`, `changed_paths`"
        " recorded with their head; for a `pull_request_synchronized`, the head recorded",
        "Nothing",
    ]
    inputs_of_row = ["branch_changes_observed", "pull_request_synchronized"]
    assert effects("I99", {"I99": cells}, inputs_of_row) == [
        "branch_changes_observed/changed_paths_recorded",
        "pull_request_synchronized/head_recorded",
        "verified_head_cleared",
    ]


def test_a_selector_exception_fails_when_the_prose_it_transcribes_changes() -> None:
    rows = {cells[0]: list(cells) for cells in tables(SPEC, "| # | From |")}
    rows["G7"][3] = rows["G7"][3].replace("; otherwise G1", "; otherwise nothing")
    with pytest.raises(AssertionError, match="G1: the prose it transcribes changed"):
        selectors("G1", rows, ["approval_state"])


def test_a_change_of_the_outcome_of_a_result_row_fails_with_the_identifier_of_its_row() -> None:
    # I5 takes the outcome `completed` of a result of `claim`: written as `question_raised`, the
    # row differs from the copy in its inputs alone, named by I5 (review of #435).
    cell = "`step_result` (result) of `claim`, outcome `completed`"
    assert SPEC.count(cell) == 1
    changed = SPEC.replace(cell, cell.replace("`completed`", "`question_raised`"))
    found = differences(transition_lines(changed), transition_lines())
    assert len(found) == 1, found
    assert found[0].startswith("row I5:"), found
    spec_line, copy_line = (line.split(": ", 1)[1] for line in found[0].splitlines()[1:])
    changed_fields = [
        (a, b)
        for a, b in zip(spec_line.split(" | "), copy_line.split(" | "), strict=True)
        if a != b
    ]
    assert changed_fields == [("input step_result:question_raised", "input step_result:completed")]


def test_a_refused_result_is_read_apart_from_an_accepted_one() -> None:
    rows = {cells[0]: cells for cells in tables(SPEC, "| # | From |")}
    assert input_names(rows["I28"][2], rows) == [
        "refused:step_result",
        "refused:verification_result",
        "executor_failure",
    ]
    assert input_names(rows["I29"][2], rows) == input_names(rows["I28"][2], rows)
    assert input_names(rows["I10"][2], rows) == ["verification_result"]
    assert input_names(rows["I52"][2], rows) == [
        f"step_result:{outcome}" for outcome in step_result_outcomes()
    ]


def test_a_condition_of_the_column_recorded_that_is_not_written_fails_the_reader() -> None:
    cell = "`executor_call_recorded` when carried, `step_failed`, `issue_blocked`"
    with pytest.raises(AssertionError, match="I29: the condition of its column Recorded"):
        recorded("I29", cell, catalogue())


def test_the_events_of_i28_swapped_between_its_inputs_fail_the_reader() -> None:
    rows = {cells[0]: cells for cells in tables(SPEC, "| # | From |")}
    cell = rows["I28"][-1]
    assert recorded("I28", cell, catalogue()) == [
        "executor_call_recorded",
        *(f"{prefix}/result_rejected" for prefix in REFUSED_RESULTS),
        "executor_failure/step_retried",
    ]
    written = "`result_rejected` for a refused result, `step_retried` for an `executor_failure`"
    assert written in cell
    swapped = cell.replace(
        written, "`step_retried` for a refused result, `result_rejected` for an `executor_failure`"
    )
    with pytest.raises(AssertionError, match="I28: the condition of its column Recorded"):
        recorded("I28", swapped, catalogue())


def unnamed_rows(text: str = SPEC) -> list[tuple[str, list[str]]]:
    """For each input of the table Inputs of `text`, the rows of the transition tables that take
    it and that its column Used by does not name; the project rows are outside the slice (plan
    rule 10, Table).

    The check runs one way, from the rows to the column: the column also names rows that apply on
    behalf of an input without taking it (I12 after the failure of I11), one cell is shared by
    every observation of a pull request and names requirements and project rows, and some cells
    name what an input feeds rather than rows (readiness, lanes, a gate). The rows of the inputs
    of the table Holds and of any observation do not name the inputs they take, so they are not
    read as taking one."""
    rows = {
        cells[0]: cells for cells in tables(text, "| # | From |") if not cells[0].startswith("P")
    }
    taken: dict[str, set[str]] = {}
    for row, cells in rows.items():
        for name in inputs(cells[2], rows):
            taken.setdefault(name, set()).add(row)
    missing: list[tuple[str, list[str]]] = []
    for cells in tables(text, "| Input | Class |"):
        used_by = set(expand(unbracketed(cells[3])))
        for name in TICKED.findall(cells[0]):
            unnamed = taken.get(name, set()) - used_by
            if unnamed:
                missing.append((name, sorted(unnamed, key=row_number)))
    return missing


def test_every_row_that_takes_an_input_is_named_by_it_in_the_table_inputs() -> None:
    # The column Used by of the table Inputs names, for every input of every class, each row of
    # the transition tables that takes it (review of #435).
    assert unnamed_rows() == []


def test_a_row_missing_from_the_column_used_by_fails_with_its_input() -> None:
    cell = "| G2, G3, G6, P2, P5, P7, P8, I19"
    assert SPEC.count(cell) == 1
    changed = SPEC.replace(cell, cell.replace(" G6,", ""))
    assert unnamed_rows(changed) == [("approval", ["G6"])]
