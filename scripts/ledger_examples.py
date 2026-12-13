"""Regenerate the ledger fixtures of SPEC-0003 (`specs/0003-ledger/examples/ledger.*.jsonl`).

The valid ledger is the source: its events are normalised, then every line is hashed again and
chained (SPEC-0003, Hashing rule), and each invalid fixture is derived from it with its one
defect. The hashing is independent of the crates under test: Python's `json` writes the canonical
form of RFC 8785 for these events, whose keys are ASCII and whose numbers are integers (both
checked), and `hashlib` computes SHA-256.

Normalisation, idempotent: every handle of a person is written `@` and the user name in lower
case, the one spelling of a person (#356, decided by the maintainer on 2026-11-28): the
identifier of an actor of kind `person`, and the handle members of the payloads.

    python scripts/ledger_examples.py          # write the fixtures
    python scripts/ledger_examples.py --check  # fail when a fixture differs
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
EXAMPLES = ROOT / "specs" / "0003-ledger" / "examples"
VALID = "ledger.valid.jsonl"
GENESIS_PREV = "0" * 64
# The largest magnitude of an integer of the contracts, 2^53 - 1 (SPEC-0003 R29).
SAFE_INTEGER = 2**53 - 1

# The members of a payload that hold the handle of a person, or a list of handles. A deliberate
# copy of the members typed `TrackerHandle` in the event contracts: the script must not use the
# crates under test, so it cannot read the types; tests/process/test_ledger_examples.py keeps it
# equal to the members of format `tracker-handle` in the current snapshots of schemas/events/.
HANDLE_MEMBERS = ("approved_by", "by", "merged_by", "policy_approved_by", "reviewer")
HANDLE_LISTS = ("approvers",)

# The line, from 1, that each defect touches.
EDITED_LINE = 5
NON_CANONICAL_LINE = 3
REMOVED_LINE = 7
OUT_OF_ORDER_LINE = 9
OUT_OF_ORDER_TIME = "2027-01-15T11:00:00Z"
# The edit of the line `EDITED_LINE`: the member of its payload and the value written there.
EDITED_MEMBER = ("mode", "unattended")
# The torn tail keeps the last line up to the first digits of its `hash`, without line feed.
TORN_MEMBER = '"hash":"'
TORN_DIGITS = 4

Event = dict[str, Any]


def canonical(value: Any) -> str:
    """The canonical JSON of an event of the fixtures (RFC 8785 for ASCII keys and integers)."""
    check_canonical_domain(value)
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


class OutsideCanonicalDomainError(ValueError):
    """A value for which `json.dumps` does not write the canonical form of RFC 8785."""

    def __init__(self, what: object) -> None:
        super().__init__(f"outside the canonical domain of the fixtures: {what!r}")


def check_canonical_domain(value: Any) -> None:
    """Refuse a value outside the domain where `json.dumps` is the canonical form: a number that
    is not an integer, an integer beyond `SAFE_INTEGER` in magnitude, or a key outside ASCII."""
    if isinstance(value, float):
        raise OutsideCanonicalDomainError(value)
    if isinstance(value, int) and not isinstance(value, bool) and abs(value) > SAFE_INTEGER:
        raise OutsideCanonicalDomainError(value)
    if isinstance(value, dict):
        for key, member in value.items():
            if not key.isascii():
                raise OutsideCanonicalDomainError(key)
            check_canonical_domain(member)
    elif isinstance(value, list):
        for item in value:
            check_canonical_domain(item)


def hashed(event: Event) -> str:
    """The hash of an event: SHA-256 of its canonical JSON without `hash`."""
    body = {key: value for key, value in event.items() if key != "hash"}
    return hashlib.sha256(canonical(body).encode("utf-8")).hexdigest()


def handle(text: str) -> str:
    """A handle in its one spelling: `@` and the user name in lower case."""
    return "@" + text.removeprefix("@").lower()


def normalise(event: Event) -> Event:
    """The event with every handle of a person in its one spelling."""
    if event["actor"]["kind"] == "person":
        event["actor"]["id"] = handle(event["actor"]["id"])
    payload = event["payload"]
    for member in HANDLE_MEMBERS:
        if isinstance(payload.get(member), str):
            payload[member] = handle(payload[member])
    for member in HANDLE_LISTS:
        if isinstance(payload.get(member), list):
            payload[member] = [handle(item) for item in payload[member]]
    return event


def chained(events: list[Event], start: int = 0) -> list[Event]:
    """The events with `prev_hash` and `hash` written again from the line `start` (from 0)."""
    previous = events[start - 1]["hash"] if start > 0 else GENESIS_PREV
    for event in events[start:]:
        event["prev_hash"] = previous
        event["hash"] = hashed(event)
        previous = event["hash"]
    return events


def lines(events: list[Event]) -> str:
    """The text of a ledger: one canonical line per event, each ending with a line feed."""
    return "".join(canonical(event) + "\n" for event in events)


def copy(events: list[Event]) -> list[Event]:
    """A deep copy of the events."""
    copied: list[Event] = json.loads(json.dumps(events))
    return copied


def fixtures(source: str) -> dict[str, str]:
    """Every fixture, by file name, from the text of the valid ledger."""
    valid = chained([normalise(json.loads(line)) for line in source.splitlines()])
    out = {VALID: lines(valid)}

    edited = copy(valid)
    member, value = EDITED_MEMBER
    edited[EDITED_LINE - 1]["payload"][member] = value
    out["ledger.edited-line.invalid.jsonl"] = lines(edited)

    rehashed = copy(edited)
    rehashed[EDITED_LINE - 1]["hash"] = hashed(rehashed[EDITED_LINE - 1])
    out["ledger.rehashed-line.invalid.jsonl"] = lines(rehashed)

    text = lines(valid).splitlines(keepends=True)
    loose = json.dumps(valid[NON_CANONICAL_LINE - 1], sort_keys=True, ensure_ascii=False)
    text[NON_CANONICAL_LINE - 1] = loose + "\n"
    out["ledger.non-canonical.invalid.jsonl"] = "".join(text)

    gap = copy(valid)
    del gap[REMOVED_LINE - 1]
    out["ledger.sequence-gap.invalid.jsonl"] = lines(gap)

    late = copy(valid)
    late[OUT_OF_ORDER_LINE - 1]["recorded_at"] = OUT_OF_ORDER_TIME
    out["ledger.time-order.invalid.jsonl"] = lines(chained(late, OUT_OF_ORDER_LINE - 1))

    last = canonical(valid[-1])
    cut = last.index(TORN_MEMBER) + len(TORN_MEMBER) + TORN_DIGITS
    out["ledger.torn-tail.invalid.jsonl"] = lines(valid[:-1]) + last[:cut]
    return out


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="fail when a fixture differs")
    args = parser.parse_args(argv)
    source = (EXAMPLES / VALID).read_bytes().decode("utf-8")
    differ = []
    for name, text in fixtures(source).items():
        path = EXAMPLES / name
        # Bytes, not text: the fixtures keep their line feeds on every platform.
        if path.read_bytes() == text.encode("utf-8"):
            continue
        differ.append(name)
        if not args.check:
            path.write_bytes(text.encode("utf-8"))
    if args.check and differ:
        print(f"Ledger fixtures differ from their generation: {', '.join(differ)}.")
        print("Run: uv run python scripts/ledger_examples.py")
        return 1
    print(f"Ledger fixtures {'checked' if args.check else 'written'}: {len(fixtures(source))}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
