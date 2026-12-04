#!/usr/bin/env python3
"""Exclusive Linux publication through a known, exact native consumer."""
import hashlib
import os
from pathlib import Path
import runpy
import stat
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
MAX_NATIVE_BYTES = 64 * 1024 * 1024
_PROFILES = {
    "legacy-gameplay-service-queue": "migrate-wait",
    "neutral-admission-venue": "seed",
    "neutral-admission-map": "seed",
    "legacy-base-navigation-cut": "seed",
    "legacy-east-navigation-cut": "seed",
}


def publish_projection(projection, native_bin, native_sha, destination, *, profile, clock_ttl=None):
    if not sys.platform.startswith("linux") or profile not in _PROFILES:
        raise ValueError("the verified native publication expects a supported Linux profile")
    if clock_ttl is not None and (profile != "neutral-admission-map"
                                  or type(clock_ttl) is not int or not 0 <= clock_ttl <= 86_400):
        raise ValueError("the clock continuation requires a supported admission map and integer TTL")
    seed_command = _PROFILES[profile]
    scope_line = f"scope\t{profile}\n".encode("ascii")
    importer = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    if not importer["digest"](native_sha):
        raise ValueError("invalid native SHA-256 pin")
    raw, identity = importer["regular_input"](
        native_bin, "trusted native executable", limit=MAX_NATIVE_BYTES,
    )
    if (importer["file_identity"](native_bin.lstat()) != identity or not raw.startswith(b"\x7fELF")
            or hashlib.sha256(raw).hexdigest() != native_sha):
        raise ValueError("native executable did not match trusted pin")

    destination = Path(os.path.abspath(destination))
    if destination.name.lower().startswith(".simumonde-stage-"):
        raise ValueError("reserved publication path")
    # Candidate and destination are on the same filesystem so publication
    # is exclusive. A timeout/rejection has at most a private temporary file.
    with tempfile.TemporaryDirectory(prefix="simumonde-verified-runner-") as runner_tmp, \
         tempfile.TemporaryDirectory(prefix=".simumonde-handoff-", dir=destination.parent) as stage_tmp:
        runner = Path(runner_tmp) / "verified-native-runner"
        with runner.open("xb") as file:
            file.write(raw)
        runner.chmod(0o700)
        stage = Path(stage_tmp) / "candidate.bin"

        def run(*options, input_bytes=None):
            return subprocess.run([runner, *options], cwd=stage_tmp, env={"PATH": ""},
                                  input=input_bytes, capture_output=True, check=False, timeout=30)

        migrated = run(seed_command, stage, input_bytes=projection)
        if migrated.returncode != 0 or migrated.stderr or not stat.S_ISREG(stage.lstat().st_mode):
            raise ValueError("staged migration refused")
        inspected = run("status", stage)
        if (inspected.returncode != 0 or inspected.stderr or inspected.stdout != migrated.stdout
                or not inspected.stdout.startswith(scope_line)):
            raise ValueError("staged checkpoint failed readback")
        published, readback = stage, inspected.stdout
        if clock_ttl is not None:
            timed = Path(stage_tmp) / "clocked-candidate.bin"
            created = run("clock-seed", stage, timed, str(clock_ttl))
            if created.returncode != 0 or created.stderr or not stat.S_ISREG(timed.lstat().st_mode):
                raise ValueError("the staged map could not enter a clocked publication")
            checkout = run("clock-status", timed)
            expected = (b"scope\tneutral-clocked-admission-map\n"
                        + f"clock\t0\t0\t0\t{clock_ttl}\n".encode("ascii") + inspected.stdout)
            if (checkout.returncode != 0 or checkout.stderr or checkout.stdout != created.stdout
                    or checkout.stdout != expected):
                raise ValueError("staged clock and exact map could not be verified together")
            published, readback = timed, checkout.stdout
        published.chmod(0o600)
        os.link(published, destination, follow_symlinks=False)
        return readback

