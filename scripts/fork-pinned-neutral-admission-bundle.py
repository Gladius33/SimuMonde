#!/usr/bin/env python3
"""Review and continue one pinned immutable neutral admission bundle."""
import argparse
import hashlib
import hmac
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
LIMIT = 4 * 1024 * 1024
SCOPE = "neutral-registry-bundle-fork-review-v1"
REPORT_LIMIT = 65536
MAX_REVISION = (1 << 64) - 1


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def wire(record):
    return (json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True,
                       allow_nan=False) + "\n").encode("ascii")


def require(ok):
    if not ok:
        raise ValueError("the reviewed neutral bundle transition did not verify")


def result(run, *args):
    response = run(*args)
    require(not response.returncode and not response.stderr and 0 < len(response.stdout) <= REPORT_LIMIT)
    decoded = json.loads(response.stdout.decode("ascii"))
    require(type(decoded) is dict)
    return decoded


def review(run, source, source_pin, native_pin, key, revision, elapsed, mode):
    observed = result(run, "bundle-preview-advance", source, key, str(revision), str(elapsed), mode)
    required = {"scope", "outcome", "published", "source_revision", "receipt_revision",
                "receipt_ticks", "receipt_batch", "catalogue"}
    numbers = ("source_revision", "receipt_revision", "receipt_ticks", "receipt_batch")
    require(set(observed) == required and observed["scope"] == "neutral-registry-bundle-preview-v1"
            and observed["published"] is False
            and observed["outcome"] in ("would-apply", "replayed")
            and all(type(observed[k]) is int and 0 <= observed[k] <= MAX_REVISION for k in numbers)
            and observed["receipt_batch"] <= 2)
    catalogue = observed["catalogue"]
    rev = observed["source_revision"]
    receipt = observed["receipt_revision"]
    require(type(catalogue) is dict and catalogue.get("schema") == "simumonde-neutral-clocked-place-catalogue-json-v1"
            and type(catalogue.get("revision")) is int and type(catalogue.get("ticks")) is int
            and type(catalogue.get("places")) is list and 0 < len(catalogue["places"]) <= 128)
    if observed["outcome"] == "would-apply":
        require(rev == revision and receipt == rev + 1 and catalogue["revision"] == receipt
                and catalogue["ticks"] == observed["receipt_ticks"])
    else:
        require(receipt <= rev and catalogue["revision"] == rev and catalogue["ticks"] >= observed["receipt_ticks"])
    return {"schema": SCOPE, "source_sha256": source_pin, "native_sha256": native_pin,
            "request": {"key": key, "revision": revision, "elapsed_ms": elapsed, "mode": mode},
            "preview": observed}


def fork(source, source_pin, native, native_pin, key, revision, elapsed, mode,
         *, destination=None, review_pin=None, verify_existing=False):
    require(type(revision) is int and 0 <= revision <= MAX_REVISION and type(elapsed) is int
            and 0 <= elapsed <= 4000 and mode in ("running", "paused")
            and re.fullmatch(r"[a-z0-9][a-z0-9-]{11,63}", key) is not None)
    require((destination is None) == (review_pin is None) and (not verify_existing or destination is not None))
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    require(reader["digest"](source_pin) and reader["digest"](native_pin)
            and (review_pin is None or reader["digest"](review_pin)))
    raw, _ = reader["regular_input"](source, "receiver bundle", limit=LIMIT)
    require(hmac.compare_digest(sha(raw), source_pin))
    if destination is not None:
        destination = destination.absolute()
        require(verify_existing or not os.path.lexists(destination))
    publication = runpy.run_path(str(HERE / "pinned-native-publication.py"))
    # Pin before dispatch and pass only immutable private input bytes to the
    # selected executable. No caller path is given to a subprocess.
    parent = destination.parent if destination is not None and not verify_existing else None
    with publication["verified_linux_runner"](native, native_pin) as run, tempfile.TemporaryDirectory(
            prefix=".simumonde-bundle-fork-", dir=parent) as work:
        area = Path(work)
        staged_source, candidate = area / "source.bundle", area / "derived.bundle"
        staged_source.write_bytes(raw)
        plan = review(run, staged_source, source_pin, native_pin, key, revision, elapsed, mode)
        approved = sha(wire(plan))
        if destination is None:
            require(sha(staged_source.read_bytes()) == source_pin and not candidate.exists())
            return plan
        require(hmac.compare_digest(approved, review_pin))
        observed = plan["preview"]
        expected_apply = observed["outcome"] == "would-apply"
        receipt = result(run, "bundle-fork-advance", staged_source, candidate, key, str(revision), str(elapsed), mode)
        require(receipt == {"scope": "neutral-registry-bundle-fork-v1",
                            "outcome": "applied" if expected_apply else "replayed",
                            "published": expected_apply,
                            **{k: observed[k] for k in ("receipt_revision", "receipt_ticks", "receipt_batch")}})
        require(sha(staged_source.read_bytes()) == source_pin)
        receipt["review_sha256"] = approved
        if not expected_apply:
            require(not verify_existing and not candidate.exists())
            return receipt
        require(result(run, "bundle-catalogue-json", candidate) == observed["catalogue"])
        candidate_bytes, _ = reader["regular_input"](candidate, "derived bundle", limit=LIMIT)
        receipt["successor_sha256"] = sha(candidate_bytes)
        if verify_existing:
            existing, _ = reader["regular_input"](destination, "received successor", limit=LIMIT)
            require(hmac.compare_digest(existing, candidate_bytes))
            receipt.update(published=False, verified_existing=True)
        else:
            # Publication is exclusive even if the destination appeared
            # after checking. The staged candidate lives on the same filesystem.
            os.link(candidate, destination)
        return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    outputs = parser.add_mutually_exclusive_group()
    outputs.add_argument("--publish", type=Path)
    outputs.add_argument("--verify-existing", type=Path)
    parser.add_argument("--expect-review-sha256")
    parser.add_argument("--source-sha256", required=True)
    parser.add_argument("--native-bin", type=Path, required=True)
    parser.add_argument("--native-sha256", required=True)
    parser.add_argument("--key", required=True)
    parser.add_argument("--revision", type=int, required=True)
    parser.add_argument("--elapsed-ms", type=int, required=True)
    parser.add_argument("--mode", choices=("running", "paused"), required=True)
    args = parser.parse_args()
    try:
        report = fork(args.source, args.source_sha256, args.native_bin, args.native_sha256,
                      args.key, args.revision, args.elapsed_ms, args.mode,
                      destination=args.publish or args.verify_existing,
                      review_pin=args.expect_review_sha256,
                      verify_existing=args.verify_existing is not None)
    except (OSError, ValueError, TypeError, KeyError, RecursionError, subprocess.SubprocessError):
        parser.exit(2, "pinned neutral bundle fork refused\n")
    sys.stdout.buffer.write(wire(report))


if __name__ == "__main__":
    main()
