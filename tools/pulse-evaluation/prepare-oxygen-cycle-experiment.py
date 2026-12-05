#!/usr/bin/env python3
"""Stage an isolated source experiment; never switch the configured Pulse provider."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile

REVISION = "5e29e5b13710a08cec90874be7d36ecb192ebcda"
PATCH_SHA = "ae3227f921d04e53c8ef681b711b51d4b5f0d2f33e6da10b79600611a243505f"
PATCH = Path(__file__).with_name("experiments") / "pulse-4.4.0-oxygen-cycle.patch"
ARCHIVE_LIMIT = 192 * 1024 * 1024


def git(cwd, *args, **kwargs):
    return subprocess.run(["git", "-c", "core.autocrlf=false", "-C", str(cwd), *args], check=True, timeout=120, **kwargs)


def checked_patch(patch):
    raw = patch.read_bytes()
    if not raw or len(raw) > 16384 or hashlib.sha256(raw).hexdigest() != PATCH_SHA:
        raise ValueError("unexpected oxygen-cycle patch digest")
    return raw


def extract_checked(archive, target):
    total = 0
    with tarfile.open(fileobj=archive, mode="r:") as files:
        for index, member in enumerate(files):
            total += member.size
            if index >= 12000 or total > ARCHIVE_LIMIT or not (member.isdir() or member.isfile()):
                raise ValueError("unexpected archive member, size or count")
            files.extract(member, target, filter="data")


def prepare(official, work):
    official = official.resolve(strict=True)
    raw = checked_patch(PATCH)
    actual = git(official, "rev-parse", "--verify", "HEAD^{commit}", capture_output=True).stdout.strip()
    if actual != REVISION.encode("ascii"):
        raise ValueError("Pulse checkout is not the pinned upstream revision")
    out = work.absolute()
    parent = out.parent.resolve(strict=True)
    if parent == official or official in parent.parents:
        raise ValueError("experiment must live outside the upstream checkout")
    out = parent / out.name
    out.mkdir()  # No clobber, even if an existing directory is empty.
    target = out / "source"
    target.mkdir()
    with tempfile.TemporaryFile() as archive:
        git(official, "archive", "--format=tar", REVISION, stdout=archive)
        if archive.tell() > ARCHIVE_LIMIT:
            raise ValueError("unexpected archive size")
        archive.seek(0)
        extract_checked(archive, target)
    git(target, "apply", "--check", "-", input=raw)
    git(target, "apply", "-", input=raw)
    receipt = {"source_revision":REVISION, "patch_sha256":PATCH_SHA,
               "layout":"source", "scope":"local-unreleased-software-experiment",
               "release_provider_modified":False, "validation_performed":False}
    with (out / "source-receipt.json").open("x", encoding="utf-8") as file:
        json.dump(receipt,file,sort_keys=True)
        file.write("\n")
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--official-checkout", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(prepare(args.official_checkout, args.work_dir),sort_keys=True))
    except (OSError, ValueError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(2, f"source experiment refused: {error}\n")


if __name__ == "__main__":
    main()
