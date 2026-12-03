#!/usr/bin/env python3
"""Export a native headless product or inspect a previously exported archive."""
import argparse
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import tomllib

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
    guide_source: str
    sample_source: str
    binary_marker: bytes


SELECTIONS = {
    "core": Selection(
        "simumonde-core", "simumonde-scenario", "core-scenario", (), ("simumonde-core",),
        "package-native-core-scenario.py", "verify-native-core-scenario-bundle.py", "plans/smoke.plan",
        "docs/native-core-scenario-bundle.md", "fixtures/core-scenario-smoke.plan",
        b"simumonde-scenario export-causal",
    ),
    "gameplay": Selection(
        "simumonde-legacy-needs", "simumonde-gameplay-needs", "gameplay-needs", (),
        ("simumonde-legacy-needs",), "package-native-gameplay-needs.py",
        "verify-native-gameplay-needs-bundle.py", "samples/archived.steps",
        "docs/native-gameplay-needs-bundle.md", "fixtures/gameplay-needs-v0.4.126.steps",
        b"simumonde-gameplay-needs step",
    ),
    "social": Selection(
        "simumonde-agents", "simumonde-social", "social", ("navigation", "behavior", "social"),
        ("simumonde-agents", "simumonde-core"), "package-native-social.py",
        "verify-native-social-bundle.py", "samples/ordered-social-contact-v0.4.126.tsv",
        "docs/native-social-bundle.md", "fixtures/ordered-social-contact-v0.4.126.tsv",
        b"simumonde-social: reduced off-duty household demo",
    ),
    "paired": Selection(
        "simumonde-agents", "simumonde-paired-market", "paired-market",
        ("economy", "navigation", "behavior", "social"),
        ("simumonde-agents", "simumonde-core"), "package-native-paired-market.py",
        "verify-native-paired-market-bundle.py", "samples/paired-market-lifecycle-v0.4.126.tsv",
        "docs/native-paired-market-bundle.md", "fixtures/paired-market-lifecycle-v0.4.126.tsv",
        b"simumonde-paired-market demo <file>",
    ),
}


def run(argv, *, env=None):
    return subprocess.check_output(argv, cwd=REPO, env=env, text=True, timeout=TIMEOUT)


def rust_toolchain():
    output = run(["rustc", "-vV"])
    match = re.search(r"^host: ([a-z0-9_]+(?:-[a-z0-9_]+){2,3})$", output, re.MULTILINE)
    if not match:
        raise ValueError("cannot identify the native Rust target")
    release = re.search(r"^release: (\S+)$", output, re.MULTILINE)
    commit = re.search(r"^commit-hash: ([a-f0-9]{40})$", output, re.MULTILINE)
    cargo = re.match(r"^cargo (\S+)", run(["cargo", "--version"]))
    if not release or not commit or not cargo:
        raise ValueError("cannot identify the native Rust toolchain")
    toolchain = {"rustc": release[1], "rustc_commit": commit[1], "cargo": cargo[1]}
    check_toolchain(toolchain)
    return match[1], toolchain


def build_toolchain():
    target, toolchain = rust_toolchain()
    if not re.fullmatch(r"[a-z0-9_]+-unknown-linux-(?:gnu|musl)", target):
        raise ValueError("the verified selector needs a native Linux Rust target")
    return target, toolchain


def verify_tree(selection, cargo_flags, env):
    tree = run(["cargo", "tree", *cargo_flags, "--prefix", "none", "--format", "{p}"], env=env)
    crates = {line.split()[0] for line in tree.splitlines() if line.strip()}
    if crates != set(selection.allowed_crates):
        raise ValueError(f"unexpected dependency tree: {sorted(crates)}")
    return sorted(crates)


def assert_isolated_core_artifacts(artifacts, package_id):
    """Match the actual outputs of a clean core-only Cargo invocation."""
    expected = {("lib", "simumonde_core"), ("bin", "simumonde-scenario")}
    seen = set()
    for entry in artifacts:
        kind = entry["target"]["kind"]
        shape = (kind[0], entry["target"]["name"]) if len(kind) == 1 else None
        if (
            entry["package_id"] != package_id
            or shape not in expected
            or shape in seen
            or entry["features"] != []
            or entry["fresh"] is not False
            or entry["profile"]["test"] is not False
        ):
            raise ValueError("unexpected package, feature or non-clean artifact in the core-only build")
        seen.add(shape)
    if seen != expected:
        raise ValueError("core-only build must compile exactly its library and scenario executable")


def selected_binary(selection, cargo_flags, env, target_dir, target):
    output = run(["cargo", "build", *cargo_flags, "--release", "--bin", selection.executable,
                  "--message-format=json-render-diagnostics"], env=env)
    bins = []
    artifacts = []
    for line in output.splitlines():
        message = json.loads(line)
        if message.get("reason") == "compiler-message":
            diagnostic = message["message"].get("rendered")
            if diagnostic:
                sys.stderr.write(diagnostic)
        if message.get("reason") == "compiler-artifact":
            artifacts.append(message)
            if "bin" in message["target"]["kind"]:
                bins.append(message)
    suffix = ".exe" if target.endswith("-pc-windows-msvc") else ""
    expected = target_dir / target / "release" / (selection.executable + suffix)
    if len(bins) != 1 or (
        bins[0]["target"]["name"] != selection.executable
        or Path(bins[0]["executable"] or "") != expected
        or set(bins[0]["features"]) != set(selection.features)
    ):
        raise ValueError("Cargo produced an unexpected executable or feature set")
    if selection.archive_profile == "core-scenario":
        assert_isolated_core_artifacts(artifacts, bins[0]["package_id"])
    if not expected.is_file() or expected.is_symlink():
        raise ValueError("the chosen Cargo executable is missing or not a regular file")
    return expected, bins[0]["package_id"], bins[0]["target"]["kind"]


ARCHIVE_LIMIT = 32 * 1024 * 1024
COMPANION_LIMIT = 256 * 1024
MANIFEST_LIMIT = 1024
ELF_TARGETS = {
    # ELF class, byte order, e_machine
    "x86_64": (2, 1, 62),
    "aarch64": (2, 1, 183),
    "riscv64gc": (2, 1, 243),
    "loongarch64": (2, 1, 258),
    "powerpc64le": (2, 1, 21),
    "s390x": (2, 2, 22),
}
TARGET_NAME = r"([a-z0-9_]+-unknown-linux-(?:gnu|musl))"


def identification(filename):
    for name, selection in SELECTIONS.items():
        pattern = rf"simumonde-native-{re.escape(selection.archive_profile)}-{TARGET_NAME}\.tar"
        match = re.fullmatch(pattern, filename)
        if match:
            return name, selection, match[1]
    raise ValueError("archive filename does not identify a supported headless profile")


def regular_read(path, limit):
    # Never follow links or block opening a pipe/device. Verify the opened
    # descriptor, rather than trusting a separate pathname stat.
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    source = os.fdopen(fd, "rb")
    try:
        info = os.fstat(source.fileno())
        if not stat.S_ISREG(info.st_mode) or not 1 <= info.st_size <= limit:
            raise ValueError(f"not a bounded regular file: {path.name}")
        return source, info.st_size
    except BaseException:
        source.close()
        raise


def binary_shape(data, target, marker):
    if len(data) < 64 or data[:4] != b"\x7fELF" or data[6] != 1:
        raise ValueError("packaged executable is not a supported ELF")
    elf_class, endian = data[4:6]
    order = "little" if endian == 1 else "big"
    kind, machine = (
        int.from_bytes(data[offset:offset + 2], order) for offset in (16, 18)
    )
    if ELF_TARGETS.get(target.split("-", 1)[0]) != (elf_class, endian, machine) or kind not in (2, 3):
        raise ValueError("packaged executable does not match the declared Linux target")
    if marker not in data:
        raise ValueError("packaged executable does not match the selected module marker")


def inspect(archive, expected_profile=None):
    if sys.platform != "linux":
        raise ValueError("the headless archive inspector is currently supported on Linux")
    profile, selection, target = identification(archive.name)
    if expected_profile is not None and profile != expected_profile:
        raise ValueError(f"expected profile {expected_profile}, found {profile}")
    sidecar_path = archive.with_suffix(".tar.sha256")
    sidecar, sidecar_size = regular_read(sidecar_path, 192)
    with sidecar:
        advertised = sidecar.read(193)
    if len(advertised) != sidecar_size or not re.fullmatch(
        rb"[0-9a-f]{64}  " + re.escape(archive.name.encode("ascii")) + rb"\n", advertised
    ):
        raise ValueError("invalid exact archive checksum sidecar")

    binary = f"bin/{selection.executable}"
    sources = {
        "QUICKSTART.md": REPO / selection.guide_source,
        selection.sample: REPO / selection.sample_source,
    }
    names = [*sorted((*sources, binary)), "SHA256SUMS"]
    canonical_member = runpy.run_path(str(HERE / "package-native-clock.py"))["member"]
    sum_manifest = bytearray()
    headers = []
    digest = hashlib.sha256()
    consumed = 0

    source, size = regular_read(archive, ARCHIVE_LIMIT)
    with source:
        def read(length):
            nonlocal consumed
            if length > size - consumed:
                raise ValueError("truncated archive")
            data = source.read(length)
            if len(data) != length:
                raise ValueError("truncated archive")
            consumed += length
            digest.update(data)
            return data

        for name in names:
            header = read(tarfile.BLOCKSIZE)
            info = tarfile.TarInfo.frombuf(header, "ascii", "strict")
            mode = 0o755 if name == binary else 0o644
            limit = ARCHIVE_LIMIT if name == binary else (
                MANIFEST_LIMIT if name == "SHA256SUMS" else COMPANION_LIMIT
            )
            if info.name != name or not 1 <= info.size <= limit or (
                header != canonical_member(name, info.size, mode).tobuf(tarfile.USTAR_FORMAT)
            ):
                raise ValueError(f"noncanonical or unexpected archive member: expected {name}")
            data = read(info.size)
            padding = (-info.size) % tarfile.BLOCKSIZE
            if read(padding) != bytes(padding):
                raise ValueError("nonzero tar member padding")
            if name == binary:
                binary_shape(data, target, selection.binary_marker)
            elif name == "SHA256SUMS":
                if data != sum_manifest:
                    raise ValueError("archive member checksum manifest differs")
            elif data != sources[name].read_bytes():
                raise ValueError(f"unsupported companion revision: {name}")
            sha = hashlib.sha256(data).hexdigest()
            if name != "SHA256SUMS":
                sum_manifest.extend(f"{sha}  {name}\n".encode("ascii"))
            headers.append({"name": name, "bytes": info.size, "sha256": sha})

        end_size = 2 * tarfile.BLOCKSIZE
        end_size += (-(consumed + end_size)) % tarfile.RECORDSIZE
        if size - consumed != end_size or read(end_size) != bytes(end_size) or source.read(1):
            raise ValueError("archive has trailing content or noncanonical terminator")
    sha = digest.hexdigest()
    if advertised != f"{sha}  {archive.name}\n".encode("ascii"):
        raise ValueError("outer archive checksum differs")
    return {
        "format": "simumonde-headless-ustar-v1", "profile": profile, "target": target,
        "archive": str(archive), "sha256": sha, "executable": selection.executable,
        "members": headers,
    }


def check_products(selection, package_dir, target, report):
    name = f"simumonde-native-{selection.archive_profile}-{target}.tar"
    archive = package_dir / name
    checksum = archive.with_suffix(".tar.sha256")
    if set(package_dir.iterdir()) != {archive, checksum}:
        raise ValueError("packager wrote unexpected output")
    profile, _, _ = identification(name)
    inspected = inspect(archive, profile)
    if (report.get("archive"), report.get("sha256")) != (name, inspected["sha256"]):
        raise ValueError("packaged bytes differ from the verifier result")
    return archive, checksum


PROVENANCE_SCHEMA = "simumonde-headless-provenance-v1"
REPORT_LIMIT = 64 * 1024
VERSION = r"[0-9]+\.[0-9]+\.[0-9]+(?:[-+][a-zA-Z0-9.-]+)?"


def check_toolchain(toolchain):
    if not isinstance(toolchain, dict) or set(toolchain) != {"rustc", "rustc_commit", "cargo"}:
        raise ValueError("invalid provenance toolchain fields")
    if any(not isinstance(toolchain[key], str) or not re.fullmatch(pattern, toolchain[key])
           for key, pattern in [("rustc", VERSION), ("cargo", VERSION), ("rustc_commit", r"[a-f0-9]{40}")]):
        raise ValueError("invalid provenance toolchain version")


def audit_inventory(selection):
    # The read-only consumer checks profile and workspace versions without
    # Cargo. The exporter separately gets the actual graph from Cargo.
    workspace = tomllib.loads((REPO / "Cargo.toml").read_text(encoding="utf-8"))
    rows = []
    for name in sorted(selection.allowed_crates):
        manifest = tomllib.loads((REPO / "crates" / name / "Cargo.toml").read_text(encoding="utf-8"))
        package = manifest["package"]
        version = package["version"]
        if version == {"workspace": True}:
            version = workspace["workspace"]["package"]["version"]
        if package["name"] != name or not isinstance(version, str) or not re.fullmatch(VERSION, version):
            raise ValueError("unrecognized workspace package inventory")
        dependencies = sorted(set(manifest.get("dependencies", {})) & set(selection.allowed_crates))
        rows.append({
            "name": name, "version": version, "origin": "workspace",
            "features": sorted(selection.features) if name == selection.crate else [],
            "dependencies": dependencies,
        })
    return rows


def cargo_inventory(selection, target, env, package_id, kinds):
    flags = ["cargo", "metadata", "--locked", "--format-version", "1",
             "--filter-platform", target, "--no-default-features",
             "--manifest-path", REPO / "crates" / selection.crate / "Cargo.toml"]
    if selection.features:
        flags.extend(["--features", ",".join(selection.features)])
    raw = run(flags, env=env)
    if len(raw.encode("utf-8")) > 2 * 1024 * 1024:
        raise ValueError("Cargo metadata exceeds the audit input bound")
    metadata = json.loads(raw)
    resolved = metadata["resolve"]
    if kinds != ["bin"] or resolved["root"] != package_id:
        raise ValueError("Cargo artifact and metadata roots do not agree")
    packages = {row["id"]: row for row in metadata["packages"]}
    nodes = {row["id"]: row for row in resolved["nodes"]}
    queue = [package_id]
    visited = set()
    rows = []
    while queue:
        identity = queue.pop()
        if identity in visited:
            continue
        visited.add(identity)
        package, node = packages[identity], nodes[identity]
        if package["name"] not in selection.allowed_crates or package["source"] is not None:
            raise ValueError("Cargo resolved an out-of-scope package")
        children = [dep["pkg"] for dep in node["deps"]]
        queue.extend(children)
        rows.append({
            "name": package["name"], "version": package["version"], "origin": "workspace",
            "features": sorted(node["features"]),
            "dependencies": sorted(packages[child]["name"] for child in children),
        })
    rows.sort(key=lambda row: row["name"])
    if rows != audit_inventory(selection) or not any(
        item["name"] == selection.executable and "bin" in item["kind"]
        for item in packages[package_id]["targets"]
    ):
        raise ValueError("Cargo metadata graph or executable differs from the supported profile")
    return rows


def provenance_path(archive):
    return archive.with_suffix(".tar.provenance.json")


SOURCE_SCHEMA = "simumonde-headless-source-v1"
SOURCE_FILE_LIMIT = 4 * 1024 * 1024
SOURCE_TOTAL_LIMIT = 32 * 1024 * 1024
REVISION = r"(?:[a-f0-9]{40}|[a-f0-9]{64})"


def check_source_record(record):
    if (not isinstance(record, dict)
        or set(record) != {"schema", "revision", "input_sha256", "files"}
        or record["schema"] != SOURCE_SCHEMA
        or not isinstance(record["revision"], str)
        or not re.fullmatch(REVISION, record["revision"])
        or not isinstance(record["input_sha256"], str)
        or not re.fullmatch(r"[a-f0-9]{64}", record["input_sha256"])
        or type(record["files"]) is not int or not 1 <= record["files"] <= 4096):
        raise ValueError("invalid source fingerprint record")


def stage_revision(selection, revision, stage):
    # Build exactly the bytes checked against Git, not the live checkout after
    # a status check. Do not copy ignored/untracked assets, Git configuration,
    # credentials, or any repository outside the declared build-input scope.
    if not re.fullmatch(REVISION, revision):
        raise ValueError("expected a full lowercase Git commit ID")
    git_env = os.environ | {"GIT_NO_REPLACE_OBJECTS": "1"}
    def git(*args):
        return run(["git", *args], env=git_env)

    if Path(git("rev-parse", "--show-toplevel").strip()) != REPO:
        raise ValueError("revision checking needs the selector's Git checkout")
    if git("rev-parse", "--verify", "HEAD^{commit}").strip() != revision:
        raise ValueError("expected revision does not match local HEAD")
    required = [
        "Cargo.toml", "Cargo.lock", "scripts/export-native-headless.py",
        "scripts/package-native-clock.py", f"scripts/{selection.packager}",
        f"scripts/{selection.verifier}", selection.guide_source, selection.sample_source,
    ]
    if selection.crate == "simumonde-legacy-needs":
        required.append("fixtures/needs-v0.4.126.tsv")
    scopes = [*required, "crates", ".cargo", "rust-toolchain", "rust-toolchain.toml"]
    if git("ls-files", "--others", "-z", "--", *scopes):
        raise ValueError("untracked build inputs in the checked source scope")
    rows = git("ls-tree", "-r", "-z", revision, "--", *scopes).split("\0")[:-1]
    if not 1 <= len(rows) <= 4096:
        raise ValueError("unsupported source input count")
    entries = []
    total = 0
    stage.mkdir()
    for row in rows:
        meta, name = row.split("\t", 1)
        mode, kind, expected = meta.split()
        rel = Path(name)
        if (kind != "blob" or mode not in {"100644", "100755"}
            or rel.is_absolute() or ".." in rel.parts or not rel.parts):
            raise ValueError("unsupported source path or Git input type")
        path = REPO / rel
        if path.resolve(strict=True) != path:
            raise ValueError("symbolic link in source scope")
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        with os.fdopen(fd, "rb") as source:
            info = os.fstat(source.fileno())
            if not stat.S_ISREG(info.st_mode):
                raise ValueError("source input is not a regular file")
            data = source.read(SOURCE_FILE_LIMIT + 1)
        total += len(data)
        if len(data) > SOURCE_FILE_LIMIT or total > SOURCE_TOTAL_LIMIT:
            raise ValueError("checked source exceeds its size bound")
        object_header = f"blob {len(data)}\0".encode("ascii")
        algorithm = "sha1" if len(expected) == 40 else "sha256"
        git_digest = hashlib.new(algorithm, object_header + data).hexdigest()
        if git_digest != expected or bool(info.st_mode & stat.S_IXUSR) != (mode == "100755"):
            raise ValueError(f"dirty checked build input: {name}")
        out = stage / rel
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(data)
        out.chmod(0o755 if mode == "100755" else 0o644)
        entries.append([name, mode, hashlib.sha256(data).hexdigest()])
    if not set(required).issubset({name for name, _, _ in entries}):
        raise ValueError("revision lacks required build inputs")
    fingerprint = hashlib.sha256(encode_provenance(sorted(entries))).hexdigest()
    return {"schema": SOURCE_SCHEMA, "revision": revision, "input_sha256": fingerprint,
            "files": len(entries)}


def make_provenance(selection, inspected, toolchain, inventory, source=None):
    report = {
        "schema": PROVENANCE_SCHEMA,
        "profile": inspected["profile"],
        "scope": "resolved Rust workspace crates and packaged files; not OS runtime libraries",
        "target": inspected["target"],
        "build": {"locked": True, "default_features": False, "profile": "release",
                  "crate": selection.crate, "executable": selection.executable,
                  "kind": ["bin"], "features": sorted(selection.features)},
        "toolchain": toolchain,
        "components": inventory,
        "archive": {
            "name": Path(inspected["archive"]).name, "format": inspected["format"],
            "sha256": inspected["sha256"], "members": inspected["members"],
        },
    }
    if source is not None:
        check_source_record(source)
        report["source"] = source
    return report


def encode_provenance(report):
    return (json.dumps(report, ensure_ascii=True, indent=2, sort_keys=True) + "\n").encode("ascii")


def verify_provenance(archive, inspected):
    # Strict canonical encoding rules out duplicate JSON fields and unknown
    # metadata from a report claiming to be generated by this selector.
    path = provenance_path(archive)
    with regular_read(path, REPORT_LIMIT)[0] as source:
        raw = source.read(REPORT_LIMIT + 1)
    if len(raw) > REPORT_LIMIT:
        raise ValueError("provenance report exceeds its storage bound")
    actual = json.loads(raw)
    if not isinstance(actual, dict):
        raise ValueError("invalid provenance report")
    toolchain = actual.get("toolchain")
    check_toolchain(toolchain)
    selection = SELECTIONS[inspected["profile"]]
    expected = make_provenance(selection, inspected, toolchain, audit_inventory(selection), actual.get("source"))
    if raw != encode_provenance(expected):
        raise ValueError("provenance does not match the archive or selected profile")
    return expected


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
    target, toolchain = build_toolchain()
    with tempfile.TemporaryDirectory(prefix=".simumonde-headless-", dir=destination.parent) as temp:
        stage = Path(temp)
        target_dir = stage / "target"
        env = os.environ | {"CARGO_TARGET_DIR": str(target_dir)}
        flags = ["--locked", "-p", selection.crate, "--no-default-features", "--target", target]
        if selection.features:
            flags.extend(["--features", ",".join(selection.features)])
        crates = verify_tree(selection, flags, env)
        executable, package_id, kinds = selected_binary(selection, flags, env, target_dir, target)
        inventory = cargo_inventory(selection, target, env, package_id, kinds)
        inputs = stage / "verified-inputs"
        inputs.mkdir()
        shutil.copy2(executable, inputs / selection.executable)
        options = ["--bin-dir", inputs, "--target", target]
        report = json.loads(run([sys.executable, HERE / selection.verifier, *options]))
        products = stage / "products"
        run([sys.executable, HERE / selection.packager, *options, "--output-dir", products])
        archive, checksum = check_products(selection, products, target, report)
        report_path = provenance_path(archive)
        inspected = inspect(archive, choice)
        report_path.write_bytes(encode_provenance(make_provenance(selection, inspected, toolchain, inventory)))
        verify_provenance(archive, inspected)
        publish_new(destination, [archive, checksum, report_path])
        return {
            "selection": choice, "target": target, "executable": selection.executable,
            "features": list(selection.features), "crates": crates,
            "archive": str(destination / archive.name), "sha256": report["sha256"],
            "provenance": str(destination / report_path.name),
        }


def checked_export(choice, output, revision):
    destination = output.parent.resolve(strict=True) / output.name
    if os.path.lexists(destination):
        raise FileExistsError("choose a new output directory")
    with tempfile.TemporaryDirectory(prefix=".simumonde-revision-", dir=destination.parent) as temp:
        stage = Path(temp)
        source = stage_revision(SELECTIONS[choice], revision, stage / "source")
        report = json.loads(run([sys.executable, stage / "source/scripts/export-native-headless.py",
                                 choice, "--output-dir", stage / "result"]))
        archive = Path(report["archive"])
        checksum = archive.with_suffix(".tar.sha256")
        record_path = provenance_path(archive)
        inspected = inspect(archive, choice)
        record = verify_provenance(archive, inspected)
        record["source"] = source
        record_path.write_bytes(encode_provenance(record))
        verify_provenance(archive, inspected)
        publish_new(destination, [archive, checksum, record_path])
        report.update(archive=str(destination / archive.name),
                      provenance=str(destination / record_path.name), source=source)
        return report


def rebuild(archive, expected_profile, revision):
    inspected = inspect(archive, expected_profile)
    provenance = verify_provenance(archive, inspected)
    if provenance.get("source", {}).get("revision") != revision:
        raise ValueError("archive has no checked source for the expected revision")
    with tempfile.TemporaryDirectory(prefix="simumonde-rebuild-") as temp:
        rebuilt = checked_export(inspected["profile"], Path(temp) / "product", revision)
        new_archive = Path(rebuilt["archive"])
        new_record = verify_provenance(new_archive, inspect(new_archive, expected_profile))
        # Verified canonical sidecars and collision-resistant whole-archive
        # digests suffice; no output is written beside the supplied archive.
        if new_record != provenance:
            raise ValueError("rebuild artifact or provenance differs from the original")
    return {"profile": inspected["profile"], "sha256": inspected["sha256"],
            "source": provenance["source"], "matched": True}


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "rebuild-check":
        parser = argparse.ArgumentParser(description="Rebuild one checked headless archive locally")
        parser.add_argument("archive", type=Path)
        parser.add_argument("--expect", choices=SELECTIONS, required=True)
        parser.add_argument("--expect-revision", required=True, help="full locally checked Git commit ID")
        args = parser.parse_args(sys.argv[2:])
        try:
            report = rebuild(args.archive, args.expect, args.expect_revision)
        except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError) as error:
            parser.exit(1, f"headless rebuild failed: {error}\n")
        print(json.dumps(report, sort_keys=True))
        return
    if len(sys.argv) > 1 and sys.argv[1] == "inspect":
        parser = argparse.ArgumentParser(description="Inspect one headless archive without extracting or running it")
        parser.add_argument("archive", type=Path)
        parser.add_argument("--expect", choices=SELECTIONS)
        parser.add_argument("--with-provenance", action="store_true", help="verify the adjacent build inventory")
        args = parser.parse_args(sys.argv[2:])
        try:
            report = inspect(args.archive, args.expect)
            if args.with_provenance:
                report["provenance"] = verify_provenance(args.archive, report)
        except (OSError, ValueError, tarfile.TarError) as error:
            parser.exit(1, f"headless inspection failed: {error}\n")
        print(json.dumps(report, sort_keys=True))
        return
    parser = argparse.ArgumentParser(description=__doc__, epilog="Read-only: %(prog)s inspect <archive> [--expect core|gameplay|social|paired]")
    parser.add_argument("selection", choices=SELECTIONS)
    parser.add_argument("--output-dir", required=True, type=Path, help="new directory under an existing parent")
    parser.add_argument("--expect-revision", help="check full local Git HEAD and build from its verified bytes")
    args = parser.parse_args()
    try:
        report = (checked_export(args.selection, args.output_dir, args.expect_revision)
                  if args.expect_revision else export(args.selection, args.output_dir))
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"headless export failed: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
