#!/usr/bin/env python3
"""Audit the historical-test evidence inventory in an exact, committed tree."""
import argparse
import ast
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys


INVENTORY = "fixtures/reference-test-inventory-v0.4.126.tsv"
HEADER = "id\tstatus\tevidence\ttitle"
TOTAL = 320
STATUSES = ("verified", "partial", "unassessed")
SHA = re.compile(r"(?:[a-f0-9]{40}|[a-f0-9]{64})\Z")
SYMBOL = re.compile(r"[A-Za-z_][A-Za-z0-9_]{0,159}\Z")
PATH = re.compile(r"(?:crates|scripts|docs|fixtures)/(?:[A-Za-z0-9_.-]+/)*[A-Za-z0-9_.-]+\Z")


class AuditError(ValueError):
    """The pinned inventory or a proof reference failed its structural contract."""


def git(repo, *args):
    run = subprocess.run(
        ("git", "--no-replace-objects", "-C", str(repo), *args),
        stdin=subprocess.DEVNULL, capture_output=True, check=False, timeout=30,
    )
    if run.returncode:
        raise AuditError("could not read exact Git object")
    return run.stdout


def require(condition, reason):
    if not condition:
        raise AuditError(reason)


class Snapshot:
    def __init__(self, repo, revision):
        require(bool(SHA.fullmatch(revision)), "an exact commit ID is required")
        require(git(repo, "rev-parse", revision + "^{commit}").decode("ascii").strip() == revision,
                "an exact commit ID is required")
        self.repo = repo
        self.revision = revision
        self.paths = {}
        self.cache = {}
        for record in git(repo, "ls-tree", "-r", "-z", revision, "--",
                          "crates", "scripts", "docs", "fixtures").split(b"\0"):
            if not record:
                continue
            stamp, raw_path = record.split(b"\t", 1)
            mode, kind, oid = stamp.decode("ascii").split(" ")
            path = raw_path.decode("utf-8")
            if kind == "blob" and mode in ("100644", "100755"):
                self.paths[path] = oid

    def read(self, path, limit=1024 * 1024):
        require(path in self.paths, "proof path is not a regular committed file")
        if path not in self.cache:
            oid = self.paths[path]
            require(int(git(self.repo, "cat-file", "-s", oid)) <= limit, "proof file exceeds bound")
            self.cache[path] = git(self.repo, "cat-file", "blob", oid)
        return self.cache[path]


def parse(raw):
    lines = raw.decode("utf-8").splitlines()
    require(len(lines) == TOTAL + 1 and lines[0] == HEADER, "invalid inventory shape")
    rows = {}
    for number, line in enumerate(lines[1:], 1):
        fields = line.split("\t")
        require(len(fields) == 4 and fields[0] == str(number),
                "case IDs must appear once in exact order")
        _, status, references, title = fields
        refs = [] if references == "-" else references.split(";")
        require(status in STATUSES and bool(title.strip()) and len(title) <= 512,
                f"invalid classification for case {number}")
        require(len(refs) <= 16 and len(set(refs)) == len(refs)
                and all(ref and ref.strip() == ref for ref in refs)
                and bool(refs) == (status != "unassessed"),
                f"invalid evidence list for case {number}")
        rows[number] = (status, refs)
    return rows


def runnable_reference(tree, ref, number):
    path, sep, fragment = ref.partition("#")
    failure = f"invalid committed proof reference for case {number}"
    require(bool(PATH.fullmatch(path)) and not any(part in (".", "..") for part in path.split("/")),
            failure)
    source = tree.read(path).decode("utf-8")
    if path.endswith(".md"):
        # A note can support interpretation but is never a runnable witness.
        return False
    require(bool(sep and SYMBOL.fullmatch(fragment)), failure)
    if path.endswith(".py"):
        node = ast.parse(source, filename=path)
        found = [part for part in ast.walk(node) if isinstance(part, ast.FunctionDef)
                 and part.name == fragment and fragment.startswith("test_")]
        require(len(found) == 1, failure)
        return True
    require(path.endswith(".rs"), failure)
    definitions = re.findall(
        r"^((?:[ \t]*#\[[^\n]+\][ \t]*\n)+)[ \t]*"
        r"(?:pub(?:\([^)]*\))?\s+)?fn\s+" + re.escape(fragment) + r"\s*\(",
        source, re.MULTILINE,
    )
    require(len(definitions) == 1 and any(line.strip() == "#[test]"
                                         for line in definitions[0].splitlines()), failure)
    return True


def audit(repo, revision, baseline=None):
    tree = Snapshot(repo, revision)
    raw = tree.read(INVENTORY, limit=256 * 1024)
    rows = parse(raw)
    for number, (status, refs) in rows.items():
        if status == "verified":
            # Evaluate all references, not just the first executable source.
            witnesses = [runnable_reference(tree, ref, number) for ref in refs]
            require(any(witnesses), f"case {number} lacks a runnable proof reference")
    counts = Counter(s for s, _ in rows.values())
    result = {
        "schema": "simumonde-historical-test-inventory-audit-v1",
        "revision": revision,
        "inventory_sha256": hashlib.sha256(raw).hexdigest(),
        "total": TOTAL,
        "counts": {key: counts[key] for key in STATUSES},
        "proof_locations_checked": True,
        "tests_executed": False,
        "criteria_qualified": False,
    }
    if baseline:
        base_tree = Snapshot(repo, baseline)
        old = parse(base_tree.read(INVENTORY, limit=256 * 1024))
        result["baseline"] = baseline
        result["changed_status"] = [
            {"case": i, "from": old[i][0], "to": rows[i][0]}
            for i in rows if old[i][0] != rows[i][0]
        ]
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path("."))
    parser.add_argument("--revision", required=True, help="exact merged or candidate commit ID")
    parser.add_argument("--baseline", help="exact comparison commit; never rewrites statuses")
    args = parser.parse_args()
    try:
        result = audit(args.repo, args.revision, args.baseline)
    except (OSError, ValueError, SyntaxError, subprocess.SubprocessError) as error:
        # Don't echo path or source text from a malformed/untrusted Git tree.
        reason = str(error) if isinstance(error, AuditError) else "unreadable committed material"
        parser.exit(2, f"inventory audit refused: {reason}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
