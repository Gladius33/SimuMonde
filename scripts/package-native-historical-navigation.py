#!/usr/bin/env python3
"""Build a deterministic Linux kit for a pinned historical navigation cut."""
import argparse
import json
from pathlib import Path
import re
import runpy
import sys
import tarfile

HERE = Path(__file__).resolve().parent
PROFILE = "simumonde-native-historical-navigation"
BINARY = "bin/simumonde-historical-navigation"
SCRIPTS = (
    "audit-legacy-capture.py",
    "export-legacy-neutral-admission.py",
    "legacy-journal-pins.py",
    "legacy-source-reader.py",
    "migrate-pinned-legacy-navigation.py",
    "pinned-native-publication.py",
    "replay-legacy-v3-journal.mjs",
)
LAYOUT = {"QUICKSTART.md": (0o644, 32 * 1024), BINARY: (0o755, 64 * 1024**2)}
LAYOUT.update({f"scripts/{name}": (0o644, 128 * 1024) for name in SCRIPTS})
SHARED = runpy.run_path(str(HERE / "package-native-legacy-service-migration.py"))
require, digest, read_regular, check_native = (
    SHARED[key] for key in ("require", "digest", "read_regular", "check_native")
)


def canonical_archive(files):
    return SHARED["canonical_archive_for"](files, LAYOUT)


def package(native_bin, native_sha256, target, output_dir):
    require(sys.platform.startswith("linux") and re.fullmatch(r"[a-f0-9]{64}", native_sha256),
            "expected Linux and a trusted executable SHA-256")
    binary = read_regular(Path(native_bin), LAYOUT[BINARY][1])
    require(digest(binary) == native_sha256, "wrong executable pin")
    check_native(binary, target)
    files = {BINARY: binary}
    for name in SCRIPTS:
        logical = f"scripts/{name}"
        files[logical] = read_regular(HERE / name, LAYOUT[logical][1])
    files["QUICKSTART.md"] = read_regular(
        HERE.parent / "docs/native-historical-navigation-kit.md", LAYOUT["QUICKSTART.md"][1],
    )
    raw = canonical_archive(files)
    output_dir = Path(output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    name = f"{PROFILE}-{target}.tar"
    pin = digest(raw)
    outputs = {output_dir / name: raw,
               output_dir / (name + ".sha256"): f"{pin}  {name}\n".encode("ascii")}
    created = []
    try:
        for path, data in outputs.items():
            with path.open("xb") as file:
                created.append(path)
                file.write(data)
    except BaseException:
        for path in reversed(created):
            path.unlink(missing_ok=True)
        raise
    return {"archive": name, "sha256": pin, "native_sha256": native_sha256, "target": target}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    SHARED["add_arguments"](parser)
    parser.add_argument("--output-dir", type=Path, required=True)
    args = parser.parse_args()
    try:
        result = package(args.native_bin, args.native_sha256, args.target, args.output_dir)
    except (OSError, ValueError, tarfile.TarError):
        parser.exit(2, "historical navigation kit packaging refused\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
