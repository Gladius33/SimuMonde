#!/usr/bin/env python3
"""Verify and accept a freshly built clock-only archive, offline."""
import argparse
import hashlib
from pathlib import Path
import tarfile
import tempfile


NAMES = ("simumonde-clock", "simumonde-clock-http", "simumonde-clock-client")
ARCHIVE_LIMIT = 128 * 1024 * 1024


def require(condition, message):
    if not condition:
        raise ValueError(message)


def stage(archive, expected_sha, scratch, extension):
    """Check against an independently supplied digest, then stage fixed members."""
    paths = {f"bin/{name}{extension}" for name in NAMES}
    with archive.open("rb") as source:
        payload = source.read(ARCHIVE_LIMIT + 1)
    require(len(payload) <= ARCHIVE_LIMIT, "clock archive exceeds size limit")
    require(hashlib.sha256(payload).hexdigest() == expected_sha, "archive digest mismatch")
    # Parse the same immutable bytes we just verified, not a second file read.
    import io

    with tarfile.open(fileobj=io.BytesIO(payload), mode="r:") as package:
        members = {}
        for member in package:
            require(member.name in paths | {"SHA256SUMS"} and member.name not in members
                    and member.isfile(), "unexpected clock archive member")
            require(member.size > 0, "empty clock archive member")
            members[member.name] = member
        require(members.keys() == paths | {"SHA256SUMS"}, "missing clock archive member")
        manifest = members["SHA256SUMS"]
        require(manifest.size <= 1024, "oversize clock manifest")
        expected = {}
        for line in package.extractfile(manifest).read().decode("ascii").splitlines():
            digest, name = line.split("  ", 1)
            require(name in paths and name not in expected, "unexpected manifest row")
            expected[name] = digest
        require(expected.keys() == paths, "incomplete clock manifest")
        data = {name: package.extractfile(members[name]).read() for name in sorted(paths)}
        for name, blob in data.items():
            require(hashlib.sha256(blob).hexdigest() == expected[name],
                    f"member digest mismatch: {name}")
    (scratch / "bin").mkdir()
    for name, blob in data.items():
        path = scratch / name
        with path.open("xb") as f:
            f.write(blob)
        path.chmod(0o700)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--expected-sha256", required=True)
    args = parser.parse_args()
    import os

    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-clock-") as directory:
            stage(args.archive, args.expected_sha256, Path(directory),
                  ".exe" if os.name == "nt" else "")
    except (OSError, EOFError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"clock package verification failed: {error}\n")
    print("Clock-only package staged with exactly three verified executables.")


if __name__ == "__main__":
    main()
