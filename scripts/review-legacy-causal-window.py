#!/usr/bin/env python3
"""Read the retained audit window of a pinned v0.4.126 World, without replay."""
import argparse
from dataclasses import dataclass
import json
from pathlib import Path
import runpy
import sys

HERE = Path(__file__).resolve().parent
WINDOW = 128
MAX_SAFE = (1 << 53) - 1
CAUSAL_FIELDS = ("causalSeq", "causalEvents", "supplyCause")
EVENT_FIELDS = {"id", "t", "kind", "parent", "value"}
KINDS = {"road.closed", "road.opened", "supply.blocked", "supply.delivered", "price.changed"}


@dataclass(frozen=True)
class Event:
    id: int
    second: int
    kind: str
    parent: int
    value: int

    def report(self, first):
        return {
            "id": self.id, "second": self.second, "kind": self.kind, "value": self.value,
            "parent": self.parent or None,
            "parent_scope": "root" if not self.parent else "evicted" if self.parent < first else "retained",
        }


@dataclass(frozen=True)
class Window:
    capacity: int
    seed: int
    ticks: int
    second: int
    sequence: int
    events: tuple[Event, ...]
    legacy_default: bool

    @property
    def first(self):
        return self.sequence - len(self.events) + 1


def integer(value, low=0, high=MAX_SAFE):
    if type(value) is not int or not low <= value <= high:
        raise ValueError("outside supported integral bounds")
    return value


def read_window(source, sha256):
    helper = runpy.run_path(str(HERE / "export-legacy-neutral-admission.py"))
    raw, reader = helper["verified_bytes"](source, sha256, None, None, None, None)
    root = json.loads(raw.decode("utf-8"), parse_int=helper["json_integer"],
                      object_pairs_hook=reader["unique_object"], parse_constant=reader["nonstandard_constant"])
    if type(root) is not dict or integer(root["v"], 3, 3) != 3:
        raise ValueError("expected bounded World v3")
    reader["known_world_shape"](root, 3)
    capacity = integer(root["capacity"], 1)
    seed = integer(root["seed"], 0, (1 << 32) - 1)
    tick = integer(root["tickCount"])
    observed = root["time"]
    if type(observed) not in (int, float) or not 0 <= observed <= MAX_SAFE:
        raise ValueError("invalid historical observation time")
    second = int(observed)
    present = tuple(name in root for name in CAUSAL_FIELDS)
    if not any(present):
        return Window(capacity, seed, tick, second, 0, (), True)
    if not all(present):
        raise ValueError("partial causal window")
    sequence = integer(root["causalSeq"])
    # The archived reader validates the pointer, but it is domain state and is
    # never published or used to trigger a native effect.
    integer(root["supplyCause"], 0, sequence)
    rows = root["causalEvents"]
    if type(rows) is not list or len(rows) != min(sequence, WINDOW):
        raise ValueError("incorrect causal retention window")
    events = []
    for expected, row in enumerate(rows, sequence - len(rows) + 1):
        if type(row) is not dict or set(row) != EVENT_FIELDS or row["kind"] not in KINDS:
            raise ValueError("unknown causal event shape or kind")
        events.append(Event(integer(row["id"], expected, expected), integer(row["t"], 0, second),
                            row["kind"], integer(row["parent"], 0, expected - 1), integer(row["value"])))
    return Window(capacity, seed, tick, second, sequence, tuple(events), False)


def continue_window(previous, current, after):
    """Return only unseen records after proving every shared retained record."""
    if (previous.legacy_default or current.legacy_default
            or (previous.seed, previous.capacity) != (current.seed, current.capacity)
            or current.sequence < previous.sequence or current.ticks < previous.ticks
            or current.second < previous.second):
        raise ValueError("incompatible source or decreasing frontier")
    after = integer(after, max(previous.first, current.first) - 1, previous.sequence)
    left = max(previous.first, current.first)
    right = previous.sequence
    if left > right:
        raise ValueError("no retained overlap; full unseen history cannot be proved")
    old_start = left - previous.first
    new_start = left - current.first
    length = right - left + 1
    if previous.events[old_start:old_start + length] != current.events[new_start:new_start + length]:
        raise ValueError("changed historical overlap")
    unseen = current.events[after + 1 - current.first:]
    return left, right, unseen


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--source-sha256", required=True)
    parser.add_argument("--previous", type=Path)
    parser.add_argument("--previous-sha256")
    parser.add_argument("--after", type=int)
    args = parser.parse_args()
    pair = (args.previous is not None, args.previous_sha256 is not None, args.after is not None)
    if any(pair) and not all(pair):
        parser.error("comparison requires the previous source, pin and cursor")
    try:
        current = read_window(args.source, args.source_sha256)
        overlap = None
        rows = current.events
        if all(pair):
            previous = read_window(args.previous, args.previous_sha256)
            first, last, rows = continue_window(previous, current, args.after)
            overlap = [first, last]
        report = {"scope": "legacy-v3-causal-observations-v1", "retained": len(current.events),
                  "sequence": current.sequence, "first_retained": current.first if current.events else None,
                  "legacy_default": current.legacy_default, "verified_overlap": overlap,
                  "after": args.after, "source_sha256": args.source_sha256,
                  "previous_sha256": args.previous_sha256, "side_effects_replayed": False,
                  "events": [row.report(current.first) for row in rows]}
    except (OSError, ValueError, KeyError, TypeError, RecursionError, OverflowError):
        print("historical causal observations refused: source, retention or continuation did not verify",
              file=sys.stderr)
        return 2
    print(json.dumps(report, sort_keys=True, separators=(",", ":"), allow_nan=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
