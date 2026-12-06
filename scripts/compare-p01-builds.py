#!/usr/bin/env python3
"""Compare two independently pinned P01 builds on the same native target."""
import argparse
import json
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


def compare(left, left_pin, right, right_pin, revision):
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
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("left", type=Path)
    parser.add_argument("right", type=Path)
    parser.add_argument("--left-sha256", required=True)
    parser.add_argument("--right-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    args = parser.parse_args()
    try:
        record = compare(args.left, args.left_sha256, args.right, args.right_sha256, args.expect_revision)
    except (OSError, ValueError, RecursionError, tarfile.TarError) as error:
        parser.exit(1, f"P01 build comparison refused: {error}\n")
    sys.stdout.write(json.dumps(record, sort_keys=True, separators=(",", ":"), allow_nan=False) + "\n")


if __name__ == "__main__":
    main()
