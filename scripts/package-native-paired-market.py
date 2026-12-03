#!/usr/bin/env python3
"""Package the independently built offline paired-market scenario."""

import argparse
from pathlib import Path
import re
import runpy
import tarfile

HERE = Path(__file__).resolve().parent
NAME = "simumonde-paired-market"
REFERENCE = "paired-market-lifecycle-v0.4.126.tsv"


def package(bin_dir, output_dir, target):
    if not re.fullmatch(r"[a-z0-9_]+-unknown-linux-(?:gnu|musl)", target) or len(target) > 63:
        raise ValueError("use the actual Linux target, for example x86_64-unknown-linux-gnu")
    files = [
        (f"bin/{NAME}", bin_dir / NAME, 0o755),
        ("QUICKSTART.md", HERE.parent / "docs/native-paired-market-bundle.md", 0o644),
        (f"samples/{REFERENCE}", HERE.parent / "fixtures" / REFERENCE, 0o644),
    ]
    write_archive = runpy.run_path(str(HERE / "package-native-clock.py"))["write_archive"]
    return write_archive(files, output_dir, "paired-market", target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        archive = package(args.bin_dir, args.output_dir, args.target)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"cannot package native paired-market scenario: {error}\n")
    print(archive)


if __name__ == "__main__":
    main()
