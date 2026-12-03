#!/usr/bin/env python3
"""Build a trusted local Linux runtime/SDK candidate offline into one fresh directory."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
REPO = HERE.parent


def build(revision, target, prefix):
    if sys.platform != "linux" or not re.fullmatch(r"[a-z0-9_]+-unknown-linux-(?:gnu|musl)", target):
        raise ValueError("use a supported native Linux target")
    if not re.fullmatch(r"(?:[a-f0-9]{40}|[a-f0-9]{64})", revision):
        raise ValueError("supply the complete trusted Git revision")
    if not prefix.name or prefix.name in {".", ".."}:
        raise ValueError("choose a new named output directory")
    destination = prefix.parent.resolve(strict=True) / prefix.name
    if os.path.lexists(destination):
        raise FileExistsError("choose a new output directory")
    if not destination.parent.is_dir():
        raise ValueError("output parent must be an existing directory")
    tools = runpy.run_path(str(HERE / "package-native-core-sdk.py"))
    env = os.environ | {
        "CARGO_NET_OFFLINE": "true", "RUSTUP_TOOLCHAIN": tools["TOOLCHAIN"],
        "GIT_NO_REPLACE_OBJECTS": "1", "GIT_NO_LAZY_FETCH": "1", "GIT_OPTIONAL_LOCKS": "0",
        "GIT_TERMINAL_PROMPT": "0", "RUSTUP_AUTO_INSTALL": "0",
    }

    def invoke(*values):
        result = subprocess.run(values, cwd=REPO, env=env, capture_output=True, timeout=360)
        if result.returncode:
            reason = result.stderr.decode("utf-8", errors="replace").strip()
            raise ValueError(reason or f"{Path(values[0]).name} exited with {result.returncode}")
        return result.stdout

    def execute(script, *values):
        return json.loads(invoke(sys.executable, HERE / script, *values))

    def checked_head():
        head = invoke("git", "rev-parse", "--verify", "HEAD^{commit}").decode("ascii").strip()
        if head != revision:
            raise ValueError("trusted revision does not match local checkout HEAD")
        if invoke("git", "status", "--porcelain=v1", "--untracked-files=no", "--ignore-submodules=none"):
            raise ValueError("build requires a clean tracked checkout at the trusted revision")

    checked_head()
    native = invoke("rustc", "-vV").decode("ascii").splitlines()
    if f"host: {target}" not in native or f"release: {tools['TOOLCHAIN']}" not in native:
        raise ValueError("requested target/toolchain is not the installed pinned native Rust host")
    rename = runpy.run_path(str(HERE / "install-native-headless.py"))["rename_noreplace"]

    with tempfile.TemporaryDirectory(prefix=".simumonde-core-build-", dir=destination.parent) as temp:
        staging = Path(temp)
        image = staging / "candidate"
        image.mkdir()
        runtime = execute("export-native-headless.py", "core", "--expect-revision", revision,
                          "--output-dir", image / "runtime")
        sdk = execute("package-native-core-sdk.py", "export", "--expect-revision", revision,
                      "--output-dir", image / "source-sdk")
        native_archive = Path(runtime["archive"])
        native_report = Path(runtime["provenance"])
        sdk_archive = Path(sdk["archive"])
        manifest = image / "candidate.json"

        def digest(path):
            with path.open("rb") as stream:
                return hashlib.file_digest(stream, "sha256").hexdigest()

        runtime_sha, provenance_sha, sdk_sha = map(digest, (native_archive, native_report, sdk_archive))
        checked = execute("prepare-native-core-candidate.py",
                          "--runtime", native_archive, "--runtime-sha256", runtime_sha,
                          "--runtime-provenance-sha256", provenance_sha,
                          "--sdk", sdk_archive, "--sdk-sha256", sdk_sha,
                          "--expect-revision", revision, "--expect-target", target, "--output", manifest)
        if checked != json.loads(manifest.read_bytes()):
            raise ValueError("pairing preflight stdout and retained manifest differ")
        checked_head()
        for directory in (image / "runtime", image / "source-sdk", image):
            for file in directory.iterdir():
                if file.is_file():
                    with file.open("rb") as stream:
                        os.fsync(stream.fileno())
            fd = os.open(directory, os.O_RDONLY | os.O_DIRECTORY)
            try:
                os.fsync(fd)
            finally:
                os.close(fd)
        src_fd = os.open(staging, os.O_RDONLY | os.O_DIRECTORY)
        try:
            dst_fd = os.open(destination.parent, os.O_RDONLY | os.O_DIRECTORY)
            try:
                rename(src_fd, image.name, dst_fd, destination.name)
            finally:
                os.close(dst_fd)
        finally:
            os.close(src_fd)
    return {
        "output": str(destination), "manifest": manifest.name, "revision": revision, "target": target,
        "runtime": f"runtime/{native_archive.name}", "runtime_sha256": runtime_sha,
        "runtime_provenance_sha256": provenance_sha, "sdk": f"source-sdk/{sdk_archive.name}",
        "sdk_sha256": sdk_sha,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expect-revision", required=True, help="already trusted complete local HEAD")
    parser.add_argument("--expect-target", required=True, help="pinned native Linux Rust target")
    parser.add_argument("--output", required=True, type=Path, help="fresh local output directory")
    args = parser.parse_args()
    try:
        report = build(args.expect_revision, args.expect_target, args.output)
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        parser.exit(1, f"core candidate build refused: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
