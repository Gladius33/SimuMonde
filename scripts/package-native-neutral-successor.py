#!/usr/bin/env python3
"""Build a deterministic Linux recipient kit for a bounded neutral successor."""
import argparse
import json
from pathlib import Path
import runpy
import sys
import tarfile

HERE = Path(__file__).resolve().parent
INSTALL = runpy.run_path(str(HERE / "install-native-neutral-successor.py"))
require, digest, read_regular, check_native = (
    INSTALL[key] for key in ("require", "digest", "read_regular", "check_native")
)
MAX, BINARIES, SCRIPTS, LAYOUT, canonical_archive = (
    INSTALL[key] for key in ("MAX", "BINARIES", "SCRIPTS", "LAYOUT", "canonical_archive")
)


def build(target, binaries, pins):
    require(set(binaries) == set(pins) == set(BINARIES), "missing exact executable")
    files = {}
    for role, name in BINARIES.items():
        raw = read_regular(Path(binaries[role]), LAYOUT[name][1])
        require(digest(raw) == pins[role], "executable pin mismatch")
        check_native(raw, target)
        files[name] = raw
    require(len(set(pins.values())) == 3, "the native kit needs three distinct operators")
    files.update({f"scripts/{name}": read_regular(HERE / name, LAYOUT[f"scripts/{name}"][1])
                  for name in SCRIPTS})
    files["QUICKSTART.md"] = read_regular(
        HERE.parent / "docs/native-neutral-successor-kit.md", LAYOUT["QUICKSTART.md"][1]
    )
    return canonical_archive(files)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True)
    parser.add_argument("--out", required=True, type=Path)
    for role in BINARIES:
        parser.add_argument(f"--{role}-bin", type=Path, required=True)
        parser.add_argument(f"--{role}-sha256", required=True)
    args = parser.parse_args()
    binaries = {role: getattr(args, f"{role}_bin") for role in BINARIES}
    pins = {role: getattr(args, f"{role}_sha256") for role in BINARIES}
    try:
        raw = build(args.target, binaries, pins)
        with args.out.open("xb") as file:
            try:
                file.write(raw)
                file.flush()
            except BaseException:
                args.out.unlink(missing_ok=True)
                raise
    except (OSError, ValueError, tarfile.TarError):
        parser.exit(2, "neutral successor packaging refused\n")
    print(json.dumps({"sha256": digest(raw), "operators": pins, "contains_reference_data": False},
                     sort_keys=True))


if __name__ == "__main__":
    main()
