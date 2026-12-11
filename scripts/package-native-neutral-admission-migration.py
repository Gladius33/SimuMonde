#!/usr/bin/env python3
"""Build a deterministic Linux kit for a pinned neutral admission migration."""

import argparse
import io
import json
from pathlib import Path
import re
import runpy
import sys
import tarfile

HERE = Path(__file__).resolve().parent
PROFILE = "simumonde-native-neutral-admission-migration"
BINARY = "bin/simumonde-admission-venue"
MAP_BINARY = "bin/simumonde-admission-map"
MAP_PROFILE = "simumonde-native-neutral-admission-map-migration"
SCRIPTS = (
    "audit-legacy-capture.py",
    "export-legacy-neutral-admission.py",
    "legacy-journal-pins.py",
    "legacy-source-reader.py",
    "migrate-pinned-legacy-neutral-admission.py",
    "pinned-native-publication.py",
    "replay-legacy-v3-journal.mjs",
)
LAYOUT = {"QUICKSTART.md": (0o644, 32 * 1024), BINARY: (0o755, 64 * 1024**2)}
LAYOUT.update({f"scripts/{name}": (0o644, 128 * 1024) for name in SCRIPTS})
MAP_CONTINUATION = "scripts/fork-pinned-neutral-admission-bundle.py"
MAX_ARCHIVE_BYTES = 66 * 1024**2
_SHARED = runpy.run_path(str(HERE / "package-native-legacy-service-migration.py"))
require, digest, read_regular, check_native = (
    _SHARED[key] for key in ("require", "digest", "read_regular", "check_native")
)


def layout_for(admission_map):
    if not admission_map:
        return LAYOUT
    return {path: mode for path, mode in LAYOUT.items() if path != BINARY} | {MAP_BINARY: LAYOUT[BINARY], MAP_CONTINUATION: (0o644, 128 * 1024)}


def canonical_archive(files, admission_map=False):
    layout = layout_for(admission_map)
    require(set(files) == set(layout), "unexpected neutral admission kit member set")
    manifest = "".join(f"{digest(files[name])}  {name}\n" for name in sorted(files)).encode("ascii")
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for name, raw in sorted((files | {"SHA256SUMS": manifest}).items()):
            mode, bound = layout.get(name, (0o644, 4096))
            require(0 < len(raw) <= bound, "member outside size bounds")
            member = tarfile.TarInfo(name)
            member.size = len(raw)
            member.mode = mode
            member.mtime = 0
            archive.addfile(member, io.BytesIO(raw))
    result = buffer.getvalue()
    require(len(result) <= MAX_ARCHIVE_BYTES, "neutral admission archive outside size bound")
    return result


def package(native_bin, native_sha256, target, output_dir, admission_map=False):
    layout = layout_for(admission_map)
    logical_bin = MAP_BINARY if admission_map else BINARY
    profile = MAP_PROFILE if admission_map else PROFILE
    require(sys.platform.startswith("linux"), "the neutral admission kit requires Linux")
    require(re.fullmatch(r"[a-f0-9]{64}", native_sha256) is not None, "expected a lowercase native SHA-256")
    binary = read_regular(Path(native_bin), layout[logical_bin][1])
    require(digest(binary) == native_sha256, "native executable SHA-256 mismatch")
    check_native(binary, target)
    files = {logical_bin: binary}
    for name in SCRIPTS:
        logical = f"scripts/{name}"
        files[logical] = read_regular(HERE / name, layout[logical][1])
    if admission_map:
        files[MAP_CONTINUATION] = read_regular(HERE / Path(MAP_CONTINUATION).name, layout[MAP_CONTINUATION][1])
    files["QUICKSTART.md"] = read_regular(
        HERE.parent / "docs/native-neutral-admission-migration-bundle.md", layout["QUICKSTART.md"][1],
    )
    raw = canonical_archive(files, admission_map)
    output_dir = Path(output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    name = f"{profile}-{target}.tar"
    pin = digest(raw)
    outputs = {output_dir / name: raw,
               output_dir / (name + ".sha256"): f"{pin}  {name}\n".encode("ascii")}
    created = []
    try:
        for path, payload in outputs.items():
            with path.open("xb") as file:
                created.append(path)
                file.write(payload)
    except BaseException:
        for path in reversed(created):
            path.unlink(missing_ok=True)
        raise
    return {"archive": name, "sha256": pin, "native_sha256": native_sha256, "target": target}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    _SHARED["add_arguments"](parser)
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--admission-map", action="store_true")
    args = parser.parse_args()
    try:
        result = package(args.native_bin, args.native_sha256, args.target, args.output_dir, args.admission_map)
    except (OSError, ValueError, tarfile.TarError):
        parser.exit(2, "neutral admission migration packaging refused\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
