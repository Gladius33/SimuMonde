#!/usr/bin/env python3
"""Verify, smoke-test, then install a trusted native P01 recipient kit offline.

Requires Python and the companion unpack-p01-recipient-kit.py, not a checkout,
Rust, Cargo or Git. This command deliberately runs the authenticated kit's
installer and a disposable copy of its fictional simulation executable.
Obtain the expected digest and revision from a separately trusted channel.
A successful receipt is not a signature, publication or clinical qualification.
"""

import argparse
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile


def require(condition, message):
    if not condition:
        raise ValueError(message)


def load_unpacker():
    spec = importlib.util.spec_from_file_location(
        "_p01_recipient_kit", Path(__file__).with_name("unpack-p01-recipient-kit.py")
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def ensure_absent(path):
    try:
        path.lstat()
    except FileNotFoundError:
        return
    raise FileExistsError("output must be a new directory")


def receive(archive, directory, digest, revision):
    # Keep path lookup, execution and output in order. Never execute embedded
    # bytes until the complete outer archive and all member digests pass.
    directory = directory.absolute()
    ensure_absent(directory)
    kit = load_unpacker()
    manifest, files = kit.verify_kit(archive, digest, revision)
    runtime_digest = manifest["runtime_sha256"]
    trust = ("--expect-sha256", runtime_digest, "--expect-revision", revision)

    with tempfile.TemporaryDirectory(prefix="simumonde-p01-receive-") as root:
        work = Path(root)
        contents = work / "kit"
        kit.write_members(contents, files)
        installer = contents / "install-p01-runtime.py"
        runtime = contents / "runtime.tar"
        trial = work / "trial"

        def run(*args):
            result = subprocess.run(
                [sys.executable, "-I", installer, *args], cwd=work,
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60, check=False,
            )
            if result.returncode:
                error = result.stderr.decode("utf-8", errors="replace").strip()
                raise ValueError(error or "the trusted native installer failed")
            row = json.loads(result.stdout)
            require(isinstance(row, dict), "expected an installer receipt")
            require(
                row.get("revision") == revision
                and row.get("archive_sha256") == runtime_digest
                and row.get("target") == manifest["target"]
                and row.get("intended_use") == "fictional-simulation",
                "installer receipt disagrees with the verified kit",
            )
            return row

        staged = run("install", runtime, "--install-dir", trial, *trust)
        require(staged.get("installed") is True and staged.get("executed") is False,
                "disposable installation did not complete as expected")
        proof = run("smoke", "--install-dir", trial, *trust)
        require(
            proof.get("executed") is True
            and proof.get("executable_sha256") == staged.get("executable_sha256")
            and proof.get("calculated_signed_nmol") == [0, 4, -4]
            and proof.get("exact_restart_suffix_steps") == [1, 2],
            "disposable runtime did not pass the fictional simulation and exact restarts",
        )

        # The user-chosen destination is not touched until the smoke check
        # passes. The installer enforces exclusive creation again.
        final = run("install", runtime, "--install-dir", directory, *trust)

    require(final == staged, "final installation disagrees with the smoke-tested payload")
    return {
        "schema": "simumonde-p01-recipient-receipt-v1",
        "revision": revision,
        "target": manifest["target"],
        "kit_sha256": digest,
        "runtime_sha256": runtime_digest,
        "binary_sha256": final["executable_sha256"],
        "accepted": True,
        "installed": True,
        "calculated_signed_nmol": proof["calculated_signed_nmol"],
        "exact_restart_suffix_steps": proof["exact_restart_suffix_steps"],
        "scope": "fictional-runtime-qualification",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--install-dir", type=Path, required=True)
    parser.add_argument("--expect-sha256", required=True)
    parser.add_argument("--expect-revision", required=True)
    args = parser.parse_args()
    try:
        result = receive(args.archive, args.install_dir, args.expect_sha256, args.expect_revision)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        parser.exit(1, f"P01 recipient acceptance failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    sys.dont_write_bytecode = True
    main()
