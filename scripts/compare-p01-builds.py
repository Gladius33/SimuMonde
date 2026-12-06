#!/usr/bin/env python3
"""Compare two independently pinned P01 builds on the same native target."""
import argparse
import json
import re
from pathlib import Path
import runpy
import sys
import tarfile


HERE = Path(__file__).resolve().parent
UNPACK = runpy.run_path(str(HERE / "unpack-p01-recipient-kit.py"))
INSTALL = runpy.run_path(str(HERE / "install-p01-runtime.py"))


def inspect(path, pin, revision):
    kit, outer = UNPACK["verify_kit"](path, pin, revision)
    target = kit["target"]
    program = "simumonde-medical" + (".exe" if target.endswith("-windows-msvc") else "")
    raw = outer["runtime.tar"]
    inner = INSTALL["archive_members"](raw, program)
    runtime = INSTALL["validate"](inner, revision, target, program)
    UNPACK["require"](raw == INSTALL["canonical_archive"](inner, program),
                      "inner runtime archive is not canonical")
    identity = {"kit_sha256": pin, "runtime_sha256": kit["runtime_sha256"],
                "binary_sha256": runtime["executable_sha256"], "compiler": runtime["compiler"]}
    return target, program, identity, outer, inner


def bound_receipt(path, pin, revision, target, identity):
    UNPACK["require"](re.fullmatch(r"[a-f0-9]{64}", pin), "receipt digest must be lowercase hex")
    raw = INSTALL["read_regular"](Path(path), 16 * 1024)
    UNPACK["require"](UNPACK["digest"](raw) == pin, "recipient receipt digest mismatch")
    data = json.loads(raw.decode("ascii"))
    signed, splits = [0, 4, -4], [1, 2]
    UNPACK["require"](isinstance(data, dict)
                      and data.get("schema") == "simumonde-p01-recipient-receipt-v1"
                      and data.get("scope") == "fictional-runtime-qualification"
                      and data.get("accepted") is True and data.get("installed") is True
                      and data.get("revision") == revision and data.get("target") == target
                      and all(data.get(field) == identity[field] for field in
                              ("kit_sha256", "runtime_sha256", "binary_sha256"))
                      and data.get("calculated_signed_nmol") == signed
                      and data.get("exact_restart_suffix_steps") == splits
                      and all(type(n) is int for n in data["calculated_signed_nmol"] + data["exact_restart_suffix_steps"]),
                      "recipient receipt does not bind this exact kit and its fictional acceptance")
    return {"recipient_receipt_sha256": pin, "calculated_signed_nmol": signed,
            "exact_restart_suffix_steps": splits}


def compare(left, left_pin, right, right_pin, revision, receipts=None):
    tl, pl, il, ol, al = inspect(left, left_pin, revision)
    tr, pr, ir, ro, ar = inspect(right, right_pin, revision)
    UNPACK["require"]((tl, pl) == (tr, pr), "builds must have the same native target")
    result = {"schema": "simumonde-p01-build-comparison-v1", "revision": revision, "target": tl,
            "left": il, "right": ir, "kit_byte_identical": left_pin == right_pin,
            "executable_byte_identical": al[pl] == ar[pr],
            "compiler_label_equal": il["compiler"] == ir["compiler"],
            "changed_kit_members": sorted(key for key in ol if ol[key] != ro[key]),
            "changed_runtime_members": sorted(key for key in al if al[key] != ar[key]),
            "executables_run": False, "build_environment_attributed": False,
            "clinical_validation": False}
    if tl.endswith("-unknown-linux-gnu"):
        left_floor = INSTALL["gnu_libc_floor"](al[pl], tl)
        right_floor = INSTALL["gnu_libc_floor"](ar[pr], tr)
        result["linux_abi"] = {"scope": "gnu-libc-version-requirements-only",
                               "left_floor": left_floor, "right_floor": right_floor,
                               "same_floor": INSTALL["libc_version_key"](left_floor)
                               == INSTALL["libc_version_key"](right_floor)}
    if receipts is not None:
        (lp, ld), (rp, rd) = receipts
        result["prior_recipient_receipts"] = {
            "left": bound_receipt(lp, ld, revision, tl, il),
            "right": bound_receipt(rp, rd, revision, tr, ir),
            "both_show_same_bounded_fictional_acceptance": True,
        }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("left", type=Path)
    parser.add_argument("right", type=Path)
    parser.add_argument("--left-sha256", required=True)
    parser.add_argument("--right-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--left-receipt", nargs=2, metavar=("PATH", "SHA256"))
    parser.add_argument("--right-receipt", nargs=2, metavar=("PATH", "SHA256"))
    args = parser.parse_args()
    if bool(args.left_receipt) != bool(args.right_receipt):
        parser.error("supply independently pinned receipts for both builds, or neither")
    receipts = (args.left_receipt, args.right_receipt) if args.left_receipt else None
    try:
        record = compare(args.left, args.left_sha256, args.right, args.right_sha256, args.expect_revision, receipts)
    except (OSError, ValueError, RecursionError, tarfile.TarError) as error:
        parser.exit(1, f"P01 build comparison refused: {error}\n")
    sys.stdout.write(json.dumps(record, sort_keys=True, separators=(",", ":"), allow_nan=False) + "\n")


if __name__ == "__main__":
    main()
