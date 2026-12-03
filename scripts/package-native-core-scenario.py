#!/usr/bin/env python3
"""Package only the dependency-free native scenario runner and its public plan."""
import argparse
from pathlib import Path
import re
import runpy
import tarfile

HERE = Path(__file__).resolve().parent
NAME = "simumonde-scenario"
PROFILE = "core-scenario"


def executable_name(target):
    return NAME + (".exe" if "windows" in target.split("-") else "")


def package(bin_dir, output_dir, target):
    if not re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,62}", target):
        raise ValueError("invalid target label")
    name = executable_name(target)
    files = [
        (f"bin/{name}", bin_dir / name, 0o755),
        ("QUICKSTART.md", HERE.parent / "docs/native-core-scenario-bundle.md", 0o644),
        ("plans/smoke.plan", HERE.parent / "fixtures/core-scenario-smoke.plan", 0o644),
    ]
    write_archive = runpy.run_path(str(HERE / "package-native-clock.py"))["write_archive"]
    return write_archive(files, output_dir, PROFILE, target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        archive = package(args.bin_dir, args.output_dir, args.target)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"cannot package native core scenario: {error}\n")
    print(archive)


if __name__ == "__main__":
    main()
