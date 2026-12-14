#!/usr/bin/env python3
"""Build a Linux x86-64 candidate kit with a self-authored gameplay sample."""
import argparse
import hashlib
from pathlib import Path
import runpy
import tempfile

HERE = Path(__file__).resolve().parent
NAME = "simumonde-historical-game-receive"
TARGET = "x86_64-unknown-linux-gnu"


def bounded(path, limit):
    if not path.is_file() or path.is_symlink():
        raise ValueError("kit input must be an existing regular file")
    with path.open("rb") as stream:
        raw = stream.read(limit + 1)
    if not 0 < len(raw) <= limit:
        raise ValueError("kit input out of bounds")
    return raw


def package(native, binary_sha256, sample_dir, output):
    binary = bounded(native, 32 * 1024 * 1024)
    if (hashlib.sha256(binary).hexdigest() != binary_sha256
            or binary[:6] != b"\x7fELF\x02\x01" or binary[18:20] != b"\x3e\x00"):
        raise ValueError("incorrect native ELF or binary digest")
    project = HERE.parent
    authored = project / "fixtures/historical-game-kit"
    write = runpy.run_path(str(HERE / "package-native-clock.py"))["write_archive"]
    with tempfile.TemporaryDirectory(prefix="simumonde-kit-input-") as directory:
        stage = Path(directory)
        items = []
        for name, raw, mode in [
            (f"bin/{NAME}", binary, 0o755),
            ("QUICKSTART.md", bounded(project / "docs/native-historical-game-kit.md", 16384), 0o644),
            ("samples/layout.txt", bounded(authored / "layout.txt", 8192), 0o644),
            ("samples/decisions.txt", bounded(authored / "decisions.txt", 8192), 0o644),
            ("samples/source.bin", bounded(sample_dir / "source.bin", 1024 * 1024), 0o644),
            ("samples/reference.bin", bounded(sample_dir / "reference.bin", 1024 * 1024), 0o644),
        ]:
            path = stage / Path(name).name
            path.write_bytes(raw)
            items.append((name, path, mode))
        return write(items, output, "historical-game-kit", TARGET)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native", required=True, type=Path)
    parser.add_argument("--binary-sha256", required=True)
    parser.add_argument("--sample-dir", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    args = parser.parse_args()
    try:
        archive = package(args.native, args.binary_sha256, args.sample_dir, args.output_dir)
    except (OSError, ValueError) as error:
        parser.exit(1, f"cannot build local candidate: {error}\n")
    print(archive)


if __name__ == "__main__":
    main()
