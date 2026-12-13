"""scripts/ledger_examples.py: the ledger fixtures of SPEC-0003 are the generation of the valid
ledger, hashed again by an implementation independent of the crates under test, with one defect
per invalid fixture (SPEC-0003, Hashing rule, section Examples; #356)."""

from __future__ import annotations

import hashlib
import json
from typing import Any

import ledger_examples as examples
import pytest
from conftest import ROOT


def test_the_committed_fixtures_are_their_generation() -> None:
    assert examples.main(["--check"]) == 0


def test_the_valid_ledger_chains_and_writes_every_person_as_one_handle() -> None:
    text = (examples.EXAMPLES / examples.VALID).read_text(encoding="utf-8")
    previous = examples.GENESIS_PREV
    for seq, line in enumerate(text.splitlines()):
        event = json.loads(line)
        assert event["seq"] == seq
        assert event["prev_hash"] == previous
        body = {k: v for k, v in event.items() if k != "hash"}
        canonical = json.dumps(body, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
        assert event["hash"] == hashlib.sha256(canonical.encode()).hexdigest()
        assert examples.canonical(event) == line
        previous = event["hash"]
        if event["actor"]["kind"] == "person":
            assert event["actor"]["id"] == examples.handle(event["actor"]["id"])
            assert event["actor"]["id"].startswith("@")


def test_a_handle_has_one_spelling_and_normalising_is_idempotent() -> None:
    assert examples.handle("Example-Owner") == "@example-owner"
    assert examples.handle("@example-owner") == "@example-owner"
    event = {
        "actor": {"kind": "person", "id": "A"},
        "payload": {"approvers": ["B", "@c"], "by": "D", "note": "E"},
    }
    once = examples.normalise(json.loads(json.dumps(event)))
    assert once == {
        "actor": {"kind": "person", "id": "@a"},
        "payload": {"approvers": ["@b", "@c"], "by": "@d", "note": "E"},
    }
    assert examples.normalise(json.loads(json.dumps(once))) == once


def test_a_value_outside_the_canonical_domain_is_refused() -> None:
    for value in ({"n": 1.5}, {"perch\u00e9": 1}, [{"n": 0.5}], {"n": 2**53}, [-(2**53)]):
        with pytest.raises(examples.OutsideCanonicalDomainError):
            examples.canonical(value)


def handle_members(schema: Any, found: dict[str, bool]) -> None:
    """Collect, by name, every member of `schema` whose value or items have the format
    `tracker-handle`; the value says whether the member is a list."""
    if isinstance(schema, dict):
        for name, member in schema.get("properties", {}).items():
            if isinstance(member, dict):
                if member.get("format") == "tracker-handle":
                    found[name] = False
                elif member.get("items", {}).get("format") == "tracker-handle":
                    found[name] = True
        for value in schema.values():
            handle_members(value, found)
    elif isinstance(schema, list):
        for value in schema:
            handle_members(value, found)


def test_the_handle_members_of_the_script_are_those_of_the_event_contracts() -> None:
    found: dict[str, bool] = {}
    for folder in sorted((ROOT / "schemas" / "events").iterdir()):
        index = json.loads((folder / "index.json").read_text(encoding="utf-8"))
        current = json.loads((folder / f"v{index['current']}.json").read_text(encoding="utf-8"))
        handle_members(current, found)
    assert tuple(sorted(k for k, is_list in found.items() if not is_list)) == (
        examples.HANDLE_MEMBERS
    )
    assert tuple(sorted(k for k, is_list in found.items() if is_list)) == examples.HANDLE_LISTS
