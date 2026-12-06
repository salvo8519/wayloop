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
- for each row, its source states, its inputs, its targets and the events it records with the
  rows it chains, in the order of the column Recorded; the holds it enters and whether it counts
  an attempt;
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

import pytest
from conftest import ROOT

SPEC = ROOT / "specs" / "0002-state-machine" / "spec.md"
LEDGER = ROOT / "specs" / "0003-ledger" / "spec.md"
COPY = ROOT / "crates" / "wayloop-core" / "tests" / "state_table.txt"
STATE = ROOT / "crates" / "wayloop-core" / "src" / "state" / "mod.rs"

GATE_STATES = ("pending", "resolved", "withdrawn")
ROW_ID = re.compile(r"[ISGP]\d+")
TICKED = re.compile(r"`([a-z_]+)`")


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


def catalogue() -> set[str]:
    """The kinds of the event catalogue of SPEC-0003: the first column of its first table."""
    section = LEDGER.read_text(encoding="utf-8").split("### Event catalogue")[1]
    rows = tables(section.split("\n### ")[0], "| Kind |")
    kinds = {TICKED.fullmatch(cells[0]).group(1) for cells in rows}  # type: ignore[union-attr]
    assert "gate_waived" in kinds
    return kinds


def issue_states() -> list[list[str]]:
    """The rows of the table Issue states: each state with its meaning, actor and turn."""
    return tables(SPEC.read_text(encoding="utf-8"), "| `issue_state` | Meaning |")


# The states of the table Issue states, in its order; `N`, `X` and the executor steps of the
# introduction of the table Issue transitions: the non-terminal states, the states from `claim`
# to `pull_request`, and the steps whose start counts a turn.
ISSUE_STATES = tuple(TICKED.fullmatch(cells[0]).group(1) for cells in issue_states())  # type: ignore[union-attr]
N = tuple(
    state
    for state, cells in zip(ISSUE_STATES, issue_states(), strict=True)
    if "terminal" not in cells[1]
)
X = ISSUE_STATES[ISSUE_STATES.index("claim") : ISSUE_STATES.index("pull_request") + 1]
EXECUTOR_STEPS = tuple(
    state for state, cells in zip(ISSUE_STATES, issue_states(), strict=True) if cells[3] == "Yes"
)

# The inputs of the table Inputs of section Events.
INPUTS = {
    name
    for cells in tables(SPEC.read_text(encoding="utf-8"), "| Input | Class |")
    for name in TICKED.findall(cells[0])
}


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


# A state named in the column To as a condition or as a step, not as a target: `at x or y`,
# `from x`, `as x`, `before x`, `is x`, `of x and y`, `skips x`, `leads to x`, `the x step`.
NOT_A_TARGET = re.compile(
    r"\b(?:at|from|as|before|is|of|skips|leads to) `\w+`(?:(?:,| or| and) `\w+`)*"
    r"|`\w+` step\b"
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


def holds(cell: str) -> list[str]:
    """The holds a row enters: each `hold x` of a clause that does not remove it."""
    found: list[str] = []
    for clause in unbracketed(cell).split(";"):
        for part in re.split(r",(?![^`]*`)", clause):
            if "removed" in part:
                continue
            found.extend(re.findall(r"\bhold `(\w+)`", part))
    return found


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
    r"|(?P<cascade>(?:the artifact )?transitions of R43)"
    r"|(?P<task>task to `\w+`)"
    r"|(?:a )?hold `\w+`"
    r"|without `\w+` and `\w+`"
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


def recorded(cell: str, kinds: set[str]) -> list[str]:
    """The events a row records and the rows it chains, in the order of its column Recorded."""
    text = unbracketed(cell)
    if text == "Nothing":
        return []
    # An event written "last" is recorded after every other event of the row.
    last = re.search(r"`(\w+)` last\b", text)
    found: list[str] = []
    for match in RECORDED.finditer(text):
        group = match.lastgroup
        value = match.group(group) if group else None
        if group == "of":
            found.append(f"checklist_events_of:{value}")
        elif group == "through":
            found.append(f"failing_row_through:{value}")
        elif group in ("events", "move"):
            found.append(f"chain:{value}")
        elif group == "one_of":
            found.append("chain:" + "|".join(ROW_ID.findall(value or "")))
        elif group == "task":
            found.append("artifact_status_changed")
        elif group == "kind":
            if value in kinds:
                found.append(value)
            else:
                assert value in NOT_EVENTS, f"{value} is neither an event nor a known word: {cell}"
        elif group is not None:
            found.append(
                {
                    "checklist": "checklist_events",
                    "selected": "selected_row",
                    "moved": "moved_head_row",
                    "resolution": "resolution_events",
                    "approval": "approval_row",
                    "observed": "observed_event",
                    "cascade": "artifact_transitions",
                }[group]
            )
    if last and last.group(1) in found:
        found.remove(last.group(1))
        found.append(last.group(1))
    return found


def error_codes() -> list[str]:
    """Every code of section Errors, in its order."""
    section = SPEC.read_text(encoding="utf-8").split("### Errors")[1].split("\n### ")[0]
    return [
        code
        for cells in tables(section, "| Requirement or row |")
        for code in TICKED.findall(cells[1])
    ]


def readiness_codes() -> list[str]:
    """The codes of the conditions of readiness (R19), in the order of the table of section Ready
    work and lanes: the guard "ready" of I1 and I2."""
    codes = set(error_codes())
    rows = tables(SPEC.read_text(encoding="utf-8"), "| Condition | Code |")
    return [code for cells in rows for code in TICKED.findall(cells[1]) if code in codes]


def subject_codes() -> list[str]:
    """The codes of the subject guards of every gate kind (R15), in the order of the table
    Approval states."""
    codes = set(error_codes())
    rows = tables(SPEC.read_text(encoding="utf-8"), "| Gate kind | Opened when |")
    return [code for cells in rows for code in in_brackets(cells[2]) if code in codes]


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


def result_rows(text: str) -> tuple[set[str], list[str], list[str]]:
    """The executor result rows of the introduction of the table Issue transitions, and the
    guards that every result row and every executor result row has before its own, read from
    that introduction as codes."""
    intro = text.split("Issue transitions. `X` is any state")[1].split("| # | From |")[0]
    intro = " ".join(intro.split())
    listed = re.search(r"A result row of an executor step \(([^)]*)\)", intro).group(1)  # type: ignore[union-attr]
    executor = set(expand(listed))
    codes = set(error_codes())
    every = re.search(r"Every result row has, before its own guards, (.*?); a result row", intro)
    more = re.search(r"also has, after those two, (.*?); and its column Recorded", intro)
    result = [c for c in in_brackets(every.group(1)) if c in codes]  # type: ignore[union-attr]
    executor_more = [c for c in in_brackets(more.group(1)) if c in codes]  # type: ignore[union-attr]
    return executor, result, result + executor_more


def expand(listed: str) -> list[str]:
    """The rows of a list such as `I6 to I9, I13 and I14`, in order."""
    rows: list[str] = []
    for start, end in re.findall(r"(I\d+)(?: to (I\d+))?", listed):
        if end:
            rows.extend(f"I{k}" for k in range(int(start[1:]), int(end[1:]) + 1))
        else:
            rows.append(start)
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


# The rows whose "As I6" is read without the guard on the items (see `own_guards`).
WITHOUT_ITEMS = {"I13"}


def own_guards(row: str, rows: dict[str, list[str]]) -> list[str]:
    """The codes of the guards of a row, in the order of its column Guard, without the guards
    that every result row has: each code written in brackets, and each reference resolved to the
    codes it names. "As the table says" (I32) is the removal of a hold by an approver (R14); "hand-
    over valid and within its budget" (S5) are the guards of S2, whose codes the table Errors
    lists for S2 and S5."""
    cell = rows[row][3]
    codes = set(error_codes())
    events: list[tuple[int, list[str]]] = []
    for match in GUARD_WORDS.finditer(cell):
        group = match.lastgroup
        if group == "without":
            named = [
                c for c in own_guards(match.group("w"), rows) if c != "checklist_items_unchecked"
            ]
        elif group == "alias" and row in WITHOUT_ITEMS:
            # R69 and the row of `checklist_items_unchecked` in section Errors name only I6, I8
            # and I9: "As I6" of I13 is read without the guard on the items. A question parked
            # for the maintainer (#357).
            named = [
                c
                for c in own_guards(match.group("alias"), rows)
                if c != "checklist_items_unchecked"
            ]
        elif group == "alias":
            named = own_guards(match.group("alias"), rows)
        elif group == "of":
            named = own_guards(match.group("of"), rows)
        else:
            named = {
                "holds": ["actor_not_authorised"],
                "failing": ["failing_row"],
                "outcome": ["outcome_row"],
                "ready": readiness_codes(),
                "subject": subject_codes(),
                "handover": ["handover_input", "handover_budget"],
            }[group or ""]
        events.append((match.start(), named))
    events.extend((index, [word]) for index, word in bracketed_words(cell) if word in codes)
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
    text = SPEC.read_text(encoding="utf-8")
    executor, result, executor_result = result_rows(text)
    results = {
        name
        for cells in tables(text, "| Input | Class |")
        if cells[1] == "Result"
        for name in TICKED.findall(cells[0])
    }
    prefix: list[str] = []
    if row in executor:
        prefix = executor_result
    elif set(inputs_of_row) & results:
        prefix = result
    return prefix + own_guards(row, rows)


def before(row: str, rows: dict[str, list[str]]) -> str:
    """The rows a row is evaluated before: every row for the row the introduction of the table
    Issue transitions names, and the rows of "has priority over" in its column Guard."""
    text = SPEC.read_text(encoding="utf-8")
    first = re.search(r"Row (I\d+) is evaluated before every other row", " ".join(text.split()))
    if first and first.group(1) == row:
        return "all"
    priority = re.search(r"has priority over ([^.;]*)", rows[row][3])
    return " ".join(expand(priority.group(1))) if priority else "-"


def row_number(row: str) -> tuple[str, int]:
    """The order of a row identifier: its table, then its number."""
    return row[0], int(row[1:])


def transition_lines() -> list[str]:
    """The lines of the rows of the tables Issue, Session and Gate transitions, and the line of
    the identifiers of the table Project transitions."""
    text = SPEC.read_text(encoding="utf-8")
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
                    "input " + " ".join(sorted(set(inputs(cells[2], rows)))),
                    "guards " + (" ".join(guards(row, rows, inputs(cells[2], rows))) or "-"),
                    "before " + before(row, rows),
                    "to " + " ".join(sorted(set(targets(table, cells[5])))),
                    "holds " + (" ".join(sorted(set(holds(cells[5])))) or "-"),
                    "attempt " + ("yes" if "attempt plus one" in cells[5] else "no"),
                    "records " + (" ".join(recorded(cells[6], kinds)) or "-"),
                ]
            )
        )
    lines.append("outside " + " ".join(sorted(projects, key=row_number)))
    return lines


def condition_lines() -> list[str]:
    """The named conditions with the places that cite them (section Named conditions)."""
    section = SPEC.read_text(encoding="utf-8").split("### Named conditions")[1].split("\n### ")[0]
    lines = []
    for name, _, cited in tables(section, "| Name |"):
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
    section = SPEC.read_text(encoding="utf-8").split("### Errors")[1].split("\n### ")[0]
    lines = []
    for cells in tables(section, "| Requirement or row |"):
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
    section = SPEC.read_text(encoding="utf-8").split("### Autonomy profiles")[1].split("\n### ")[0]
    lines = []
    for cells in tables(section, "| Gate class |"):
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
    text = SPEC.read_text(encoding="utf-8")
    rows = {cells[0]: cells for cells in tables(text, "| # | From |")}
    return sorted(
        (
            row
            for row, cells in rows.items()
            if row.startswith("I")
            and "review" in sources("I", cells[1], rows)
            and "checklist_events" in recorded(cells[6], catalogue())
        ),
        key=row_number,
    )


def checklist_lines() -> list[str]:
    """The table Cycle phases and the column Confirmed by of the table Evidence kinds."""
    section = SPEC.read_text(encoding="utf-8").split("### Checklists")[1].split("\n### ")[0]
    lines = []
    for phase, states, left, checked in tables(section, "| `cycle_phase` |"):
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
    for cells in tables(section, "| `evidence_kind` |"):
        kind = TICKED.match(cells[0]).group(1)  # type: ignore[union-attr]
        outside, _, review = cells[3].partition("for the phase `review`")
        if outside.startswith("The engine"):
            who, at = "engine", ROW_ID.findall(outside)
        else:
            # A verifier of `review` answers the item in the result of its dispatch: the rows of a
            # result at `review` whose column Recorded writes the checklist events.
            assert outside.startswith("A verifier of `review`"), cells
            who, at = "agent", verifier_rows()
        parts = [f"evidence {kind}", f"outside {who} " + " ".join(at)]
        parts.append("review " + ("engine " + " ".join(ROW_ID.findall(review)) if review else "-"))
        lines.append(" | ".join(part.strip() for part in parts))
    return lines


def specification_lines() -> list[str]:
    """Every line the copy must hold, in its order."""
    return [
        *transition_lines(),
        *condition_lines(),
        *code_lines(),
        *profile_lines(),
        *checklist_lines(),
    ]


def copy_lines() -> list[str]:
    """The lines of the copy, without comments and blank lines."""
    text = COPY.read_text(encoding="utf-8")
    return [line for line in text.splitlines() if line and not line.startswith("#")]


def key(line: str) -> str:
    """The identifier of a line: its first two words."""
    return " ".join(line.split(" | ")[0].split()[:2])


def test_the_copy_holds_the_tables_of_the_specification() -> None:
    expected = {key(line): line for line in specification_lines()}
    found = {key(line): line for line in copy_lines()}
    assert len(expected) == len(specification_lines()), "two lines of one key"
    differences = [
        f"{name}:\n  spec: {expected.get(name)}\n  copy: {found.get(name)}"
        for name in sorted(expected.keys() | found.keys())
        if expected.get(name) != found.get(name)
    ]
    assert not differences, "\n".join(differences)


def test_the_module_of_the_state_machine_denies_wildcard_matches() -> None:
    # Plan rule 2: a new state, input or event kind fails to compile until every match names it.
    text = STATE.read_text(encoding="utf-8")
    assert "#![deny(clippy::wildcard_enum_match_arm)]" in text


def test_the_retired_row_i40_is_absent_from_the_tables() -> None:
    rows = {cells[0] for cells in tables(SPEC.read_text(encoding="utf-8"), "| # | From |")}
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
