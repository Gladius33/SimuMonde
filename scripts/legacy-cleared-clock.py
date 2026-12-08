#!/usr/bin/env python3
"""Check an explicitly retained, already verified cut after its journal is cleared."""
import hashlib
from pathlib import Path
import re
import runpy

HERE = Path(__file__).resolve().parent
SOURCE = runpy.run_path(str(HERE / "legacy-source-reader.py"))
DIGEST = re.compile(r"[a-f0-9]{64}")


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def require(ok, message):
    if not ok:
        raise ValueError(message)


def observe_cleared(base, expected_base, expected_intent):
    """Observe exactly one stopped post-clear cut, never repair or replay it."""
    require(not re.search(r"\.(?:journal|compact|lock|new-[0-9]+)$", base.name, re.IGNORECASE),
            "expected the published base")
    require(DIGEST.fullmatch(expected_base) and DIGEST.fullmatch(expected_intent),
            "expected exact source and intent pins")
    recognize = SOURCE["regular_input"]
    identity = SOURCE["file_identity"]
    journal = base.with_name(base.name + ".journal")
    intent = base.with_name(base.name + ".compact")
    lock = base.with_name(base.name + ".lock")
    with SOURCE["frozen_legacy_marker"](lock, require_lease=True) as verify_lock:
        raw_base, base_ident = recognize(base, "published successor")
        raw_intent, intent_ident = recognize(intent, "recorded pending intent", limit=4096)
        empty, journal_ident = recognize(journal, "cleared journal", limit=0)
        require(not empty and sha(raw_base) == expected_base and sha(raw_intent) == expected_intent,
                "post-clear cut did not exactly match the retained witness")
        marker = SOURCE["observed_compaction_marker"](raw_intent)
        require(marker["next"] == expected_base and marker["previous"] != expected_base
                and marker["journal"] != sha(b""), "intent does not describe the old nonempty journal")
        verify_lock()
        require(all(identity(p.lstat()) == checked for p, checked in
                    ((base, base_ident), (intent, intent_ident), (journal, journal_ident))),
                "stopped cut changed during capture")
    return raw_base
