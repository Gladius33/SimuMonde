#!/usr/bin/env python3
"""Build, verify and export one supported native headless archive for this Linux host."""
import argparse
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
TIMEOUT = 180


@dataclass(frozen=True)
class Selection:
    crate: str
    executable: str
    archive_profile: str
    features: tuple[str, ...]
    allowed_crates: tuple[str, ...]
    packager: str
    verifier: str
    sample: str


SELECTIONS = {
    "core": Selection(
        "simumonde-core", "simumonde-scenario", "core-scenario", (), ("simumonde-core",),
        "package-native-core-scenario.py", "verify-native-core-scenario-bundle.py", "plans/smoke.plan",
    ),
    "gameplay": Selection(
        "simumonde-legacy-needs", "simumonde-gameplay-needs", "gameplay-needs", (),
        ("simumonde-legacy-needs",), "package-native-gameplay-needs.py",
        "verify-native-gameplay-needs-bundle.py", "samples/archived.steps",
    ),
    "social": Selection(
        "simumonde-agents", "simumonde-social", "social", ("navigation", "behavior", "social"),
        ("simumonde-agents", "simumonde-core"), "package-native-social.py",
        "verify-native-social-bundle.py", "samples/ordered-social-contact-v0.4.126.tsv",
    ),
}


def run(argv, *, env=None):
    return subprocess.check_output(argv, cwd=REPO, env=env, text=True, timeout=TIMEOUT)


def host_target():
    output = run(["rustc", "-vV"])
    match = re.search(r"^host: ([a-z0-9_]+-unknown-linux-(?:gnu|musl))$", output, re.MULTILINE)
    if not match:
        raise ValueError("the verified selector needs a native Linux Rust target")
    return match[1]


def verify_tree(selection, cargo_flags, env):
    tree = run(["cargo", "tree", *cargo_flags, "--prefix", "none", "--format", "{p}"], env=env)
    crates = {line.split()[0] for line in tree.splitlines() if line.strip()}
    if crates != set(selection.allowed_crates):
        raise ValueError(f"unexpected dependency tree: {sorted(crates)}")
    return sorted(crates)


def selected_binary(selection, cargo_flags, env, target_dir, target):
    output = run(["cargo", "build", *cargo_flags, "--release", "--bin", selection.executable,
                  "--message-format=json-render-diagnostics"], env=env)
    bins = []
    for line in output.splitlines():
        message = json.loads(line)
        if message.get("reason") == "compiler-message":
            diagnostic = message["message"].get("rendered")
            if diagnostic:
                sys.stderr.write(diagnostic)
        if message.get("reason") == "compiler-artifact" and "bin" in message["target"]["kind"]:
            bins.append(message)
    expected = target_dir / target / "release" / selection.executable
    if len(bins) != 1 or (
        bins[0]["target"]["name"] != selection.executable
        or Path(bins[0]["executable"] or "") != expected
        or set(bins[0]["features"]) != set(selection.features)
    ):
        raise ValueError("Cargo produced an unexpected executable or feature set")
    if not expected.is_file() or expected.is_symlink():
        raise ValueError("the chosen Cargo executable is missing or not a regular file")
    return expected


def sha256(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def check_products(selection, package_dir, target, report):
    name = f"simumonde-native-{selection.archive_profile}-{target}.tar"
    archive = package_dir / name
    checksum = archive.with_suffix(".tar.sha256")
    if set(package_dir.iterdir()) != {archive, checksum} or any(
        not path.is_file() or path.is_symlink() for path in (archive, checksum)
    ):
        raise ValueError("packager wrote unexpected output")
    sha = sha256(archive)
    if checksum.read_text(encoding="ascii") != f"{sha}  {name}\n" or (
        report.get("archive"), report.get("sha256")
    ) != (name, sha):
        raise ValueError("packaged bytes differ from the verifier result")
    expected = {"QUICKSTART.md", "SHA256SUMS", selection.sample, f"bin/{selection.executable}"}
    with tarfile.open(archive, "r:") as stream:
        entries = stream.getmembers()
        if len(entries) != len(expected) or {item.name for item in entries} != expected or not all(
            item.isfile() for item in entries
        ):
            raise ValueError("archive includes missing or unexpected members")
    return archive, checksum


def publish_new(directory, files):
    # Exclusive directory ownership keeps file links from replacing existing
    # paths. Staging and publication live on the same filesystem.
    directory.mkdir()
    created = []
    try:
        for path in files:
            destination = directory / path.name
            os.link(path, destination)
            created.append(destination)
    except BaseException:
        for path in reversed(created):
            path.unlink()
        directory.rmdir()
        raise


def export(choice, output):
    if sys.version_info < (3, 12):
        raise ValueError("Python 3.12 or newer is required for native bundle verification")
    destination = output.parent.resolve(strict=True) / output.name
    if os.path.lexists(destination):
        raise FileExistsError(f"choose a new output directory: {destination}")
    if not destination.parent.is_dir():
        raise ValueError("output parent must be an existing directory")
    selection = SELECTIONS[choice]
    target = host_target()
    with tempfile.TemporaryDirectory(prefix=".simumonde-headless-", dir=destination.parent) as temp:
        stage = Path(temp)
        target_dir = stage / "target"
        env = os.environ | {"CARGO_TARGET_DIR": str(target_dir)}
        flags = ["--locked", "-p", selection.crate, "--no-default-features", "--target", target]
        if selection.features:
            flags.extend(["--features", ",".join(selection.features)])
        crates = verify_tree(selection, flags, env)
        executable = selected_binary(selection, flags, env, target_dir, target)
        inputs = stage / "verified-inputs"
        inputs.mkdir()
        shutil.copy2(executable, inputs / selection.executable)
        options = ["--bin-dir", inputs, "--target", target]
        report = json.loads(run([sys.executable, HERE / selection.verifier, *options]))
        products = stage / "products"
        run([sys.executable, HERE / selection.packager, *options, "--output-dir", products])
        archive, checksum = check_products(selection, products, target, report)
        publish_new(destination, [archive, checksum])
        return {
            "selection": choice, "target": target, "executable": selection.executable,
            "features": list(selection.features), "crates": crates,
            "archive": str(destination / archive.name), "sha256": report["sha256"],
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("selection", choices=SELECTIONS)
    parser.add_argument("--output-dir", required=True, type=Path, help="new directory under an existing parent")
    args = parser.parse_args()
    try:
        report = export(args.selection, args.output_dir)
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"headless export failed: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
