#!/usr/bin/env python3
"""Package the independently runnable historical gameplay meter for Linux."""
import argparse
from pathlib import Path
import re
import runpy
import tarfile

HERE = Path(__file__).resolve().parent
NAME = "simumonde-gameplay-needs"


def package(bin_dir, output_dir, target):
    if not re.fullmatch(r"[a-z0-9_]+-unknown-linux-(?:gnu|musl)", target) or len(target) > 63:
        raise ValueError("use the actual Linux target, for example x86_64-unknown-linux-gnu")
    files = [
        (f"bin/{NAME}", bin_dir / NAME, 0o755),
        ("QUICKSTART.md", HERE.parent / "docs/native-gameplay-needs-bundle.md", 0o644),
        ("samples/archived.steps", HERE.parent / "fixtures/gameplay-needs-v0.4.126.steps", 0o644),
    ]
    write_archive = runpy.run_path(str(HERE / "package-native-clock.py"))["write_archive"]
    return write_archive(files, output_dir, "gameplay-needs", target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        archive = package(args.bin_dir, args.output_dir, args.target)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"cannot package historical gameplay meters: {error}\n")
    print(archive)


if __name__ == "__main__":
    main()
