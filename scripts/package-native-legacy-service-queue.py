#!/usr/bin/env python3
"""Package the optional historical game queue command, without an exporter or domain."""
import argparse
from pathlib import Path
import re
import runpy
import tarfile

HERE = Path(__file__).resolve().parent
NAME = "simumonde-legacy-service-queue"
SAMPLE = "legacy-gameplay-service-demo.tsv"


def package(bin_dir, output_dir, target):
    if not re.fullmatch(r"[a-z0-9_]+-unknown-linux-(?:gnu|musl)", target) or len(target) > 63:
        raise ValueError("use the actual Linux compiler target")
    root = HERE.parent
    files = [
        (f"bin/{NAME}", bin_dir / NAME, 0o755),
        ("QUICKSTART.md", root / "docs/native-legacy-service-queue-bundle.md", 0o644),
        (f"samples/{SAMPLE}", root / "fixtures" / SAMPLE, 0o644),
    ]
    write_archive = runpy.run_path(str(HERE / "package-native-clock.py"))["write_archive"]
    return write_archive(files, output_dir, "legacy-service-queue", target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        archive = package(args.bin_dir, args.output_dir, args.target)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"cannot package standalone legacy service queue: {error}\n")
    print(archive)


if __name__ == "__main__":
    main()
