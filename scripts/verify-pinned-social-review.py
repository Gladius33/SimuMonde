#!/usr/bin/env python3
"""Verify an existing household checkpoint against an independently pinned review."""
import argparse
import hmac
from pathlib import Path
import runpy
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
SOCIAL = runpy.run_path(str(HERE / "migrate-pinned-legacy-social.py"))
READER = SOCIAL["READER"]
NATIVE = SOCIAL["NATIVE"]
require, sha, wire = (SOCIAL[name] for name in ("require", "sha", "wire"))
DIGESTS = ("source_sha256", "native_sha256", "projection_sha256", "checkpoint_sha256", "status_sha256")
MAX_REVIEW = 4096
MAX_MEMBER = 65536


def verify(args):
    """Read the exact file; never recreate a source projection or advance time."""
    read = READER["regular_input"]
    pinned = READER["digest"]
    require(pinned(args.review_sha256) and pinned(args.native_sha256))
    raw, receipt_id = read(args.review, "pinned household review", limit=MAX_REVIEW)
    require(hmac.compare_digest(sha(raw), args.review_sha256))
    report = READER["parse_save"](raw)
    selected_rate = {"playback_rate_f64_be"} if "playback_rate_f64_be" in report else set()
    selected_pause = {"saved_paused"} if "saved_paused" in report else set()
    require(set(report) == set(DIGESTS) | selected_rate | selected_pause | {
        "schema", "bytes", "residents", "household_projection_only", "full_world_import"
    } and all(pinned(report[key]) for key in DIGESTS) and wire(report) == raw)
    require(report["schema"] in (SOCIAL["PROFILE"], SOCIAL["DIRECT_PROFILE"], SOCIAL["HOME_PROFILE"],
                                  SOCIAL["REST_PROFILE"], SOCIAL["MIXED_PROFILE"], SOCIAL["ROUTED_PROFILE"],
                                  SOCIAL["ROUTED_HOME_PROFILE"], SOCIAL["CLOSED_HOME_PROFILE"],
                                  SOCIAL["BASE_HOME_PROFILE"], SOCIAL["BASE_CLOSED_HOME_PROFILE"])
            and report["household_projection_only"] is True and report["full_world_import"] is False
            and hmac.compare_digest(report["native_sha256"], args.native_sha256))
    SOCIAL["integer"](report["bytes"], 1, MAX_MEMBER)
    SOCIAL["integer"](report["residents"], 2, 32)
    raw_member, member_id = read(args.checkpoint, "published household member", limit=MAX_MEMBER)
    require(len(raw_member) == report["bytes"]
            and hmac.compare_digest(sha(raw_member), report["checkpoint_sha256"]))

    # Process only the verified bytes in private scratch. Recheck both
    # original paths after the native read; never give Rust a caller path.
    with tempfile.TemporaryDirectory(prefix="simumonde-social-readback-") as directory, \
            NATIVE["verified_linux_runner"](args.native_bin, args.native_sha256) as run:
        candidate = Path(directory) / "expected-member"
        with candidate.open("xb") as file:
            file.write(raw_member)
        base = report["schema"] in (SOCIAL["BASE_HOME_PROFILE"], SOCIAL["BASE_CLOSED_HOME_PROFILE"])
        if selected_rate:
            SOCIAL["verify_saved_rate"](run, candidate, report["playback_rate_f64_be"], base=base)
        if selected_pause:
            SOCIAL["verify_saved_pause"](run, candidate, report["saved_paused"], base=base)
        read_command = "base-status" if base else "status"
        status = SOCIAL["status"](run(read_command, candidate), report["residents"])
        require(hmac.compare_digest(sha(status), report["status_sha256"]))
        require(candidate.read_bytes() == raw_member)
    require(read(args.checkpoint, "published household member", limit=MAX_MEMBER)
            == (raw_member, member_id))
    require(read(args.review, "pinned household review", limit=MAX_REVIEW) == (raw, receipt_id))
    return {
        "schema": "simumonde-existing-household-review-v1",
        "profile": report["schema"],
        "review_sha256": args.review_sha256,
        "checkpoint_sha256": report["checkpoint_sha256"],
        "status_sha256": report["status_sha256"],
        "verified_existing": True,
        "replayed": False,
        "published": False,
        "confirms_directory_durability": False,
        "full_world_import": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkpoint", type=Path)
    parser.add_argument("--review", type=Path, required=True)
    parser.add_argument("--review-sha256", required=True)
    parser.add_argument("--native-bin", type=Path, required=True)
    parser.add_argument("--native-sha256", required=True)
    args = parser.parse_args()
    try:
        receipt = verify(args)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, struct.error,
            subprocess.SubprocessError):
        print("Existing household checkpoint could not be verified.", file=sys.stderr)
        return 2
    sys.stdout.buffer.write(wire(receipt))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
