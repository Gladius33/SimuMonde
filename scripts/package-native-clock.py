#!/usr/bin/env python3
"""Package already built native-clock executables in a deterministic USTAR."""
import argparse
import hashlib
import io
from pathlib import Path
import re
import tarfile


BINARIES = ("simumonde-clock", "simumonde-clock-client", "simumonde-clock-http")


def member(name, size, mode):
    info = tarfile.TarInfo(name)
    info.size = size
    info.mode = mode
    info.uid = info.gid = info.mtime = 0
    info.uname = info.gname = ""
    return info


class HashedReader:
    def __init__(self, source):
        self.source = source
        self.digest = hashlib.sha256()

    def read(self, length):
        data = self.source.read(length)
        self.digest.update(data)
        return data


def package(bin_dir, output_dir, target):
    if not re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,62}", target):
        raise ValueError("invalid target label")
    extension = ".exe" if "windows" in target.split("-") else ""
    files = sorted((name + extension, bin_dir / (name + extension)) for name in BINARIES)
    for _, path in files:
        if not path.is_file() or path.stat().st_size == 0:
            raise ValueError(f"missing or empty executable: {path}")

    output_dir.mkdir(parents=True, exist_ok=True)
    archive_path = output_dir / f"simumonde-native-clock-{target}.tar"
    sidecar_path = archive_path.with_suffix(".tar.sha256")
    created = []
    try:
        # Exclusive outputs avoid overwriting an earlier release bundle.
        with archive_path.open("xb") as archive_file:
            created.append(archive_path)
            with tarfile.open(fileobj=archive_file, mode="w", format=tarfile.USTAR_FORMAT) as archive:
                sums = []
                for name, path in files:
                    with path.open("rb") as source:
                        logical = f"bin/{name}"
                        reader = HashedReader(source)
                        archive.addfile(member(logical, path.stat().st_size, 0o755), reader)
                        if source.read(1):
                            raise ValueError(f"executable grew during packaging: {path}")
                        sums.append(f"{reader.digest.hexdigest()}  {logical}\n")
                manifest = "".join(sums).encode("ascii")
                archive.addfile(member("SHA256SUMS", len(manifest), 0o644), io.BytesIO(manifest))
        outer = hashlib.sha256()
        with archive_path.open("rb") as source:
            for chunk in iter(lambda: source.read(1024 * 1024), b""):
                outer.update(chunk)
        with sidecar_path.open("xb") as sidecar:
            created.append(sidecar_path)
            sidecar.write(f"{outer.hexdigest()}  {archive_path.name}\n".encode("ascii"))
    except BaseException:
        for path in reversed(created):
            path.unlink(missing_ok=True)
        raise
    return archive_path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    parser.add_argument("--target", required=True, help="compiler target label, e.g. x86_64-unknown-linux-gnu")
    args = parser.parse_args()
    try:
        result = package(args.bin_dir, args.output_dir, args.target)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"cannot package native clock: {error}\n")
    print(result)


if __name__ == "__main__":
    main()
