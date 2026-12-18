"""The bounds of the input of every command have one definition, in the module of the commands
(SPEC-0004 Q12, plan D5): `wayloop_core::command::bounds`."""

from __future__ import annotations

import re

from conftest import ROOT

BOUNDS = "crates/wayloop-core/src/command/bounds.rs"

DEFINITIONS = {
    "MAX_INPUT_BYTES": re.compile(r"^\s*(pub(\([^)]*\))?\s+)?const\s+MAX_INPUT_BYTES\b", re.M),
    "MAX_INPUT_NESTING": re.compile(r"^\s*(pub(\([^)]*\))?\s+)?const\s+MAX_INPUT_NESTING\b", re.M),
    "counted_bytes": re.compile(r"^\s*(pub(\([^)]*\))?\s+)?(const\s+)?fn\s+counted_bytes\b", re.M),
}


def test_the_bounds_of_an_input_are_defined_once_in_command_bounds() -> None:
    found: dict[str, list[str]] = {name: [] for name in DEFINITIONS}
    for source in sorted((ROOT / "crates").rglob("*.rs")):
        if "target" in source.relative_to(ROOT).parts:
            continue
        text = source.read_text(encoding="utf-8")
        for name, definition in DEFINITIONS.items():
            if definition.search(text):
                found[name].append(source.relative_to(ROOT).as_posix())
    assert found == {name: [BOUNDS] for name in DEFINITIONS}
