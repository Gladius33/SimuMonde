#!/usr/bin/env python3
"""Build a pinned, independently checked native Linux navigation kit offline."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PIN = "1.100.1"
BINARY = "simumonde-historical-navigation"
TARGET = "x86_64-unknown-linux-gnu"
MAX_SOURCE_BYTES = 64 * 1024**2


def invoke(*args, cwd, env):
    return subprocess.run(args, cwd=cwd, env=env, check=True, capture_output=True,
                          timeout=300).stdout


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def source_from_git(revision, stage, env):
    archive = stage / "source.tar"
    with archive.open("xb") as stream:
        subprocess.run(["git", "archive", "--format=tar", revision], cwd=ROOT, env=env,
                       stdout=stream, stderr=subprocess.PIPE, check=True, timeout=60)
    if not 0 < archive.stat().st_size <= MAX_SOURCE_BYTES:
        raise ValueError("pinned source archive outside size bound")
    source = stage / "source"
    source.mkdir(mode=0o700)
    with tarfile.open(archive, "r:") as tar:
        seen = set()
        for member in tar.getmembers():
            path = Path(member.name)
            if (not (member.isfile() or member.isdir()) or path.is_absolute()
                    or ".." in path.parts or path in seen):
                raise ValueError("nonregular or duplicate pinned source entry")
            seen.add(path)
        tar.extractall(source, filter="data")
    return source


def build(revision, target, requested):
    if not sys.platform.startswith("linux") or target != TARGET:
        raise ValueError("this candidate supports Linux x86_64 GNU only")
    if not re.fullmatch(r"[a-f0-9]{40}", revision):
        raise ValueError("supply the full trusted Git SHA")
    if requested.name in {"", ".", ".."}:
        raise ValueError("require a new named output directory")
    destination = requested.parent.resolve(strict=True) / requested.name
    if os.path.lexists(destination):
        raise FileExistsError("output must not exist")
    env = {k: v for k, v in os.environ.items()
           if not k.startswith(("CARGO_PROFILE_", "CARGO_TARGET_", "RUSTC_"))
           and k not in {"CARGO_ENCODED_RUSTFLAGS", "RUSTC", "RUSTFLAGS", "RUSTDOCFLAGS"}}
    env.update(GIT_OPTIONAL_LOCKS="0", GIT_NO_REPLACE_OBJECTS="1", GIT_NO_LAZY_FETCH="1",
               CARGO_NET_OFFLINE="true", CARGO_INCREMENTAL="0", CARGO_BUILD_JOBS="4",
               RUSTUP_TOOLCHAIN=PIN, RUSTUP_AUTO_INSTALL="0", SOURCE_DATE_EPOCH="0")

    def git(*args):
        return invoke("git", *args, cwd=ROOT, env=env)

    def verify_head():
        if git("rev-parse", "--verify", "HEAD^{commit}").decode("ascii").strip() != revision:
            raise ValueError("trusted revision does not match local checkout")
        if git("status", "--porcelain=v1", "--untracked-files=no", "--ignore-submodules=none"):
            raise ValueError("tracked checkout is dirty")

    verify_head()
    native = invoke("rustc", "-vV", cwd=ROOT, env=env).decode("ascii").splitlines()
    if f"host: {target}" not in native or f"release: {PIN}" not in native:
        raise ValueError("installed native compiler does not match the pinned target")
    rename = runpy.run_path(str(ROOT / "scripts/install-native-headless.py"))["rename_noreplace"]
    with tempfile.TemporaryDirectory(prefix=".nav-candidate-", dir=destination.parent) as tmp:
        stage = Path(tmp)
        source = source_from_git(revision, stage, env)
        image = stage / "candidate"
        image.mkdir()
        target_dir = stage / "target"
        cargo = env | {
            "CARGO_TARGET_DIR": str(target_dir),
            "CARGO_ENCODED_RUSTFLAGS": f"--remap-path-prefix={stage}=/simumonde-navigation-candidate",
        }
        profile = ("--offline", "--locked", "-p", "simumonde-agents", "--no-default-features",
                   "--features", "navigation", "--target", target)
        graph = invoke("cargo", "tree", *profile, "--prefix", "none", "--format", "{p}",
                       "--edges", "normal", cwd=source, env=cargo).decode("utf-8").splitlines()
        packages = {line.split()[0] for line in graph if line.strip()}
        if packages != {"simumonde-agents", "simumonde-core"}:
            raise ValueError("navigation-only dependency graph contains unexpected packages")
        invoke("cargo", "build", *profile, "--release", "--bin", BINARY, cwd=source, env=cargo)
        binary = target_dir / target / "release" / BINARY
        pin = digest(binary)
        args = ("--native-bin", binary, "--native-sha256", pin, "--target", target)

        def run(script, *arguments):
            return json.loads(invoke(sys.executable, source / "scripts" / script, *arguments,
                                     cwd=source, env=env))

        packed = run("package-native-historical-navigation.py", *args, "--output-dir", image)
        proof = run("verify-native-historical-navigation-kit.py", *args)
        if (proof["sha256"] != packed["sha256"] or digest(image / packed["archive"]) != packed["sha256"]
                or proof["native_sha256"] != pin or proof["exact_pair_continuation"] is not True
                or proof["verified_pinned_read_only_install"] is not True):
            raise ValueError("packaged bytes differ from the locally verified kit")
        manifest = {"schema": "simumonde-historical-navigation-candidate-v1", "revision": revision,
                    "target": target, "toolchain": PIN, "packages": sorted(packages), "kit": packed,
                    "local_verification": proof, "full_world_import": False,
                    "distribution_signed": False}
        (image / "candidate.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n",
                                              encoding="utf-8")
        verify_head()
        for file in image.iterdir():
            with file.open("rb") as stream:
                os.fsync(stream.fileno())
        for directory in (image, stage, destination.parent):
            fd = os.open(directory, os.O_RDONLY | os.O_DIRECTORY)
            try:
                os.fsync(fd)
            finally:
                os.close(fd)
        src = os.open(stage, os.O_RDONLY | os.O_DIRECTORY)
        try:
            dst = os.open(destination.parent, os.O_RDONLY | os.O_DIRECTORY)
            try:
                rename(src, image.name, dst, destination.name)
            finally:
                os.close(dst)
        finally:
            os.close(src)
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--expect-target", default=TARGET)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    try:
        report = build(args.expect_revision, args.expect_target, args.output)
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(2, f"navigation candidate refused: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
