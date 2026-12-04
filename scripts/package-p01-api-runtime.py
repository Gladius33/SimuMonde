#!/usr/bin/env python3
"""Build a Linux x86-64 GNU local synthetic API candidate, without vendor assets."""
import argparse
import importlib.util
import io
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import subprocess
import sys
import tarfile
import tempfile

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location(
    "_p01_runtime_format", Path(__file__).with_name("install-p01-runtime.py")
)
FORMAT = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(FORMAT)

SOURCE = "tools/pulse-evaluation/api/"
PROGRAM = "simumonde-pulse-api-probe"
TARGET = "x86_64-unknown-linux-gnu"
PACKAGE = "simumonde-p01-local-api-linux-x86_64-gnu.tar"
SCHEMA = "simumonde-p01-local-api-runtime-v1"
INTENDED = "local-fictional-simulation"
MAX_SOURCE = 2 * 1024 * 1024
README = b"""SimuMonde P01 local API adapter, technical candidate for fictional input.
Rust adapter only; no Pulse, BioGears, patient data or vendor assets included.
Use the declared native target. A matching GNU libc is necessary, not sufficient.
Use request-stdin check or the opt-in loopback serve-local in the source guide.
Native execution requires a separately supplied trusted provider installation.
Do not expose remotely or use for clinical decisions. No publication authorization.
"""


def require(ok, message):
    if not ok:
        raise ValueError(message)


def canonical(record):
    return (json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")


def validate_revision(revision):
    require(re.fullmatch(r"[a-f0-9]{40}|[a-f0-9]{64}", revision), "expected full lowercase Git revision")


def trusted_sources(repo, revision, dest):
    validate_revision(revision)
    resolved = subprocess.check_output(
        ["git", "-C", repo, "rev-parse", "--verify", revision + "^{commit}"], timeout=20
    ).decode("ascii").strip()
    require(resolved == revision, "revision must identify the exact source commit")
    raw = subprocess.check_output(
        ["git", "-C", repo, "archive", "--format=tar", revision, SOURCE[:-1]], timeout=20
    )
    require(0 < len(raw) <= MAX_SOURCE, "unexpected size for standalone API sources")
    dest.mkdir()
    seen = set()
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as archive:
        for member in archive:
            if member.isdir():
                continue
            require(member.isfile() and member.name.startswith(SOURCE), "unexpected source member")
            relative = member.name[len(SOURCE):]
            path = PurePosixPath(relative)
            require(
                path.as_posix() == relative and not path.is_absolute()
                and all(part not in {".", ".."} and re.fullmatch(r"[A-Za-z0-9_.-]+", part) for part in path.parts)
                and relative not in seen and member.size <= MAX_SOURCE,
                "unexpected source path",
            )
            output = dest / path
            output.parent.mkdir(parents=True, exist_ok=True)
            data = archive.extractfile(member)
            require(data is not None, "source member body is absent")
            with data, output.open("xb") as file:
                file.write(data.read(MAX_SOURCE + 1))
            seen.add(relative)
    require({"Cargo.toml", "Cargo.lock", "src/main.rs", "src/lib.rs"} <= seen, "incomplete standalone API sources")


def compile_exact(repo, revision, work, rustc, cargo):
    src = work / "source"
    trusted_sources(repo, revision, src)
    target = work / "target"
    rustc, cargo = (path.absolute().resolve(strict=True) for path in (rustc, cargo))
    env = {
        "PATH": os.defpath, "LC_ALL": "C", "HOME": str(work),
        "RUSTC": str(rustc), "CARGO_HOME": str(work / "cargo"),
        "CARGO_TARGET_DIR": str(target), "CARGO_NET_OFFLINE": "true", "SOURCE_DATE_EPOCH": "0",
        "CARGO_INCREMENTAL": "0", "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "1",
        "CARGO_PROFILE_RELEASE_DEBUG": "0",
        "CARGO_ENCODED_RUSTFLAGS": f"--remap-path-prefix={work.resolve()}=/p01-api-build",
    }

    def run(*command):
        return subprocess.check_output(command, cwd=src, env=env, timeout=180)

    compiler = run(rustc, "-Vv").decode("ascii").splitlines()
    require(f"host: {TARGET}" in compiler and FORMAT.native()[0] == TARGET,
            "this runtime candidate targets native Linux x86-64 GNU only")
    identity = compiler[0]
    require(re.fullmatch(r"rustc [0-9]+\.[0-9]+\.[0-9]+ \([a-f0-9]+ [0-9-]+\)", identity),
            "expected a released Rust compiler")
    lock = (src / "Cargo.lock").read_bytes()
    metadata = json.loads(run(cargo, "metadata", "--frozen", "--offline", "--format-version", "1"))
    packages, nodes = metadata["packages"], metadata["resolve"]["nodes"]
    require(len(packages) == len(nodes) == 1 and not nodes[0]["dependencies"]
            and packages[0]["name"] == PROGRAM and packages[0]["source"] is None
            and Path(metadata["workspace_root"]).resolve() == src.resolve(),
            "candidate must build the standalone dependency-free adapter")
    run(cargo, "build", "--frozen", "--offline", "--release", "--target", TARGET, "--bin", PROGRAM)
    require((src / "Cargo.lock").read_bytes() == lock, "offline build rewrote Cargo.lock")
    executable = target / TARGET / "release" / PROGRAM
    binary = FORMAT.read_regular(executable, FORMAT.LIMIT)
    elf = run("readelf", "--version-info", "--wide", executable).decode("ascii")
    versions = re.findall(r"Name: GLIBC_([0-9]+(?:\.[0-9]+)+)\b", elf)
    require(versions, "native GNU ABI baseline could not be established")
    floor = max(versions, key=lambda version: tuple(int(n) for n in version.split(".")))
    return identity, floor, binary


def runtime_files(revision, compiler, floor, binary):
    result = {
        "schema": SCHEMA, "revision": revision, "target": TARGET, "compiler": compiler,
        "gnu_libc_symbol_floor": floor, "executable": PROGRAM,
        "executable_size": len(binary), "executable_sha256": FORMAT.sha256(binary),
        "intended_use": INTENDED, "vendor_assets_included": False,
    }
    files = {PROGRAM: binary, "README.txt": README, "RUNTIME.json": canonical(result)}
    files["SHA256SUMS"] = "".join(
        f"{FORMAT.sha256(raw)}  {key}\n" for key, raw in sorted(files.items())
    ).encode("ascii")
    return result, files


def build(repo, revision, rustc, cargo):
    with tempfile.TemporaryDirectory(prefix="simumonde-api-build-") as directory:
        identity, floor, binary = compile_exact(repo, revision, Path(directory), rustc, cargo)
    manifest, files = runtime_files(revision, identity, floor, binary)
    return manifest, FORMAT.canonical_archive(files, PROGRAM)


def destination_path(directory):
    require(stat.S_ISDIR(directory.lstat().st_mode),
            "output directory must be pre-existing, real and caller-controlled")
    path = directory / PACKAGE
    # lstat rejects an existing path even if it is a dangling symlink.
    try:
        path.lstat()
    except FileNotFoundError:
        return path
    raise FileExistsError("candidate archive already exists; choose a fresh directory")


def write_archive_new(destination, raw):
    # The named destination only becomes visible once a complete file exists.
    # Final hard-link creation is no-clobber even if another producer races us.
    # No guarantee of directory durability after physical power loss is made.
    with tempfile.NamedTemporaryFile(dir=destination.parent,
                                     prefix=".simumonde-api-", delete=False) as draft:
        path = Path(draft.name)
        try:
            draft.write(raw)
            draft.flush()
            os.fsync(draft.fileno())
            os.link(path, destination)
        finally:
            path.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--rustc", required=True, type=Path)
    parser.add_argument("--cargo", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    args = parser.parse_args()
    try:
        destination = destination_path(args.output_dir)
        manifest, raw = build(args.repo, args.expect_revision, args.rustc, args.cargo)
        write_archive_new(destination, raw)
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"local API package refused: {error}\n")
    print(json.dumps(manifest | {"archive": PACKAGE, "archive_sha256": FORMAT.sha256(raw),
                                 "publication_authorized": False}, sort_keys=True))


if __name__ == "__main__":
    main()
