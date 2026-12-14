#!/usr/bin/env python3
"""Verify the standalone legacy service package through its actual extracted executable."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def verify(args, root):
    tools = runpy.run_path(str(HERE / "package-native-legacy-service-queue.py"))
    package = tools["package"]
    binary_name, sample = tools["NAME"], tools["SAMPLE"]
    first = package(args.bin_dir, root / "first", args.target)
    second = package(args.bin_dir, root / "second", args.target)
    raw = first.read_bytes()
    checksum = hashlib.sha256(raw).hexdigest()
    pin = f"{checksum}  {first.name}\n".encode("ascii")
    require(raw == second.read_bytes()
            and first.with_suffix(".tar.sha256").read_bytes() == second.with_suffix(".tar.sha256").read_bytes() == pin,
            "non-reproducible service archive")
    try:
        package(args.bin_dir, first.parent, args.target)
    except FileExistsError:
        pass
    else:
        raise ValueError("service packager clobbered an existing archive")
    require(first.read_bytes() == raw, "refused archive replacement still changed its bytes")
    extracted = root / "extracted"
    layout = {f"bin/{binary_name}", f"samples/{sample}", "QUICKSTART.md"}
    with tarfile.open(first, "r:") as archive:
        members = archive.getmembers()
        require(len(members) == len(layout) + 1 and
                {item.name for item in members} == layout | {"SHA256SUMS"} and all(item.isfile() for item in members),
                "service archive has unexpected entries")
        archive.extractall(extracted, filter="data")
    manifest = (extracted / "SHA256SUMS").read_text(encoding="ascii").splitlines()
    expected = [f"{hashlib.sha256((extracted / name).read_bytes()).hexdigest()}  {name}" for name in sorted(layout)]
    require(manifest == expected, "extracted service archive does not match manifest")
    binary = extracted / "bin" / binary_name
    require(binary.read_bytes().startswith(b"\x7fELF"), "not a native Linux executable")
    script = (extracted / "samples" / sample).read_bytes()
    work = root / "isolated"
    work.mkdir()

    def run(*values, data=b"", expect_success=True):
        result = subprocess.run([binary, *values], cwd=work, env={"PATH": ""}, input=data,
                                capture_output=True, check=False, timeout=15)
        if expect_success:
            require(result.returncode == 0 and not result.stderr, "extracted native program did not run cleanly")
        else:
            require(result.returncode != 0 and not result.stdout, "invalid extracted script did not fail silently")
        return result.stdout.decode("ascii").splitlines()

    checkpoint = work / "fresh state.bin"
    run("init", checkpoint, "3", "28800", "0")
    original = checkpoint.read_bytes()
    late = script + b"frame\t28802\t2\t1\ncandidate\t1\t40\ncandidate\t1\t40\n"
    run("run-script", checkpoint, data=late, expect_success=False)
    require(checkpoint.read_bytes() == original, "invalid last frame modified the publication")
    preview = run("preview-script", checkpoint, data=script)
    require(checkpoint.read_bytes() == original, "preview modified the source publication")
    branch = work / "separate branch.bin"
    run("fork-script", checkpoint, branch, data=late, expect_success=False)
    require(not branch.exists(), "an invalid script created a branch")
    forked = run("fork-script", checkpoint, branch, data=script)
    require(checkpoint.read_bytes() == original, "fork modified the source publication")
    committed_branch = branch.read_bytes()
    run("fork-script", checkpoint, branch, data=script, expect_success=False)
    require(branch.read_bytes() == committed_branch, "existing branch changed on refused fork")
    out = run("run-script", checkpoint, data=script)
    require(preview == ["publication\tpreview-only", *out]
            and forked == ["publication\tnew-checkpoint", *out]
            and committed_branch == checkpoint.read_bytes(),
            "preview or fork did not reproduce the authoritative results")
    require(out == [
        "frame-result\t0\t0\t0\t0\t0\t0", "frame-result\t1\t0\t1\t1\t1\t1",
        "frame-served\t1\t1", "scope\tlegacy-gameplay-service-queue", "frontier\t28801\t1\t3",
    ], "extracted program did not reproduce the service and abandonment")
    committed = checkpoint.read_bytes()
    require(run("status", checkpoint) == out[-2:] and checkpoint.read_bytes() == committed,
            "extracted program did not read the committed publication exactly")
    return {"archive": first.name, "sha256": checksum, "native_game_queue_bundle": True,
            "native_script_refuses_late_bad_frame": True, "native_preview_and_fork_exact": True,
            "committed_frames": 2}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="native-legacy-service-queue-") as directory:
            result = verify(args, Path(directory))
    except (OSError, ValueError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"service bundle verification failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
