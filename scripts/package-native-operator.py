#!/usr/bin/env python3
"""Package the pre-V1 Linux native operator tool from already built executables."""
import argparse
from pathlib import Path
import re
import runpy
import tarfile

HERE = Path(__file__).resolve().parent
BINARIES = (
    "simumonde-legacy-economy-import",
    "simumonde-mobility",
    "simumonde-navigation-http",
    "simumonde-navigation-market",
    "simumonde-regional-fiscal",
    "simumonde-regional-town",
    "simumonde-town",
)


def package(bin_dir, output_dir, target):
    if not re.fullmatch(r"[a-z0-9_]+-unknown-linux-(?:gnu|musl)", target) or len(target) > 63:
        raise ValueError("use the actual Linux target label, for example x86_64-unknown-linux-gnu")
    files = [(f"bin/{name}", bin_dir / name, 0o755) for name in BINARIES]
    files.extend([
        ("launch-operator", HERE / "launch-native-operator.sh", 0o755),
        ("QUICKSTART.md", HERE.parent / "docs/native-operator-bundle.md", 0o644),
        ("REGIONAL-FISCAL.md", HERE.parent / "docs/native-regional-fiscal.md", 0o644),
        ("REGIONAL-TOWN.md", HERE.parent / "docs/native-regional-town.md", 0o644),
        ("import-legacy-economy.py", HERE / "import-legacy-economy.py", 0o644),
        ("legacy-source-reader.py", HERE / "legacy-source-reader.py", 0o644),
        ("replay-legacy-v3-journal.mjs", HERE / "replay-legacy-v3-journal.mjs", 0o644),
        ("legacy-journal-pins.py", HERE / "legacy-journal-pins.py", 0o644),
        ("inspect-legacy-world-clock.py", HERE / "inspect-legacy-world-clock.py", 0o644),
        ("samples/legacy-economy-v3-observation.json",
         HERE.parent / "fixtures/legacy-economy-v3-observation.json", 0o644),
        ("TOWN.md", HERE.parent / "docs/native-household-town.md", 0o644),
    ])
    write_archive = runpy.run_path(str(HERE / "package-native-clock.py"))["write_archive"]
    return write_archive(files, output_dir, "operator", target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        archive = package(args.bin_dir, args.output_dir, args.target)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"cannot package native operator: {error}\n")
    print(archive)


if __name__ == "__main__":
    main()
