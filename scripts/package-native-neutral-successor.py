#!/usr/bin/env python3
"""Build a deterministic Linux recipient kit for a bounded neutral successor."""
import argparse
import json
from pathlib import Path
import runpy
import sys
import tarfile

HERE = Path(__file__).resolve().parent
SHARED = runpy.run_path(str(HERE / "package-native-legacy-service-migration.py"))
require, digest, read_regular, check_native = (
    SHARED[key] for key in ("require", "digest", "read_regular", "check_native")
)
MAX = SHARED["MAX_ARCHIVE_BYTES"]
BINARIES = {
    "navigation": "bin/simumonde-historical-navigation",
    "admission": "bin/simumonde-admission-map",
    "scenario": "bin/simumonde-scenario",
}
SCRIPTS = (
    "continue-neutral-rng-cut.py",
    "continue-neutral-world-cut.py",
    "export-legacy-neutral-admission.py",
    "export-legacy-rng-state.py",
    "extend-neutral-cut-rng.py",
    "legacy-journal-pins.py",
    "legacy-source-reader.py",
    "migrate-pinned-legacy-navigation.py",
    "pinned-native-publication.py",
    "receive-neutral-rng-successor.py",
    "receive-neutral-world-cut.py",
    "replay-legacy-v3-journal.mjs",
    "review-neutral-world-cut.py",
    "seed-scenario-from-legacy-rng.py",
)
LAYOUT = {name: (0o755, 24 * 1024**2) for name in BINARIES.values()}
LAYOUT.update({f"scripts/{name}": (0o644, 128 * 1024) for name in SCRIPTS})
LAYOUT["QUICKSTART.md"] = (0o644, 32 * 1024)


def canonical_archive(files):
    return SHARED["canonical_archive_for"](files, LAYOUT)


def binary_pins(files):
    return {role: digest(files[name]) for role, name in BINARIES.items()}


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
