#!/usr/bin/env python3
"""Build a native P01 runtime from an exact, trusted Git commit; no publication.

Reproducibility is evaluated on the same host target and toolchain. This is
not a cross-compiler, installer, signing tool or clinical qualification.
Verification rebuilds the executable before extracting or running it.
"""

import argparse
import importlib.util
import io
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import tarfile
import tempfile

sys.dont_write_bytecode = True
_sdk_spec = importlib.util.spec_from_file_location(
    "_p01_source_sdk", Path(__file__).with_name("package-native-medical-sdk.py")
)
SDK = importlib.util.module_from_spec(_sdk_spec)
_sdk_spec.loader.exec_module(SDK)

def linux_build_inputs(cargo, rustc, expected=None):
    spec = importlib.util.spec_from_file_location(
        "_p01_linux_build_inputs", Path(__file__).with_name("p01-linux-build-inputs.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.observe(cargo, rustc, expected)


BIN = "simumonde-medical"
LIMIT = 32 * 1024 * 1024
HOST_OS = {
    "Linux": r"(x86_64|aarch64)-unknown-linux-gnu",
    "Darwin": r"(x86_64|aarch64)-apple-darwin",
    "Windows": r"(x86_64|aarch64)-pc-windows-msvc",
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def write_sources(directory, files):
    directory.mkdir()
    for name, raw in files.items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as sink:
            sink.write(raw)


def compile_trusted(revision, work, cargo, rustc):
    files, _ = SDK.package_files(revision)
    source = work / "sdk"
    write_sources(source, files)
    cargo, rustc = (path.absolute().resolve(strict=True) for path in (cargo, rustc))
    env = {
        key: value for key, value in os.environ.items()
        if not key.upper().startswith(("CARGO", "RUST", "RUSTUP", "CC", "CXX", "CFLAGS", "LDFLAGS"))
    }
    target = work / "target"
    env |= {
        "CARGO_HOME": str(work / "cargo-home"),
        "CARGO_TARGET_DIR": str(target),
        "CARGO_NET_OFFLINE": "true",
        "CARGO_INCREMENTAL": "0",
        "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "1",
        "CARGO_PROFILE_RELEASE_DEBUG": "0",
        "RUSTC": str(rustc),
        "SOURCE_DATE_EPOCH": "0",
    }

    def run(*command):
        return subprocess.check_output(command, cwd=source, env=env, timeout=180)

    compiler = run(rustc, "-Vv").decode("ascii").splitlines()
    native = next((line[6:] for line in compiler if line.startswith("host: ")), "")
    host_pattern = HOST_OS.get(platform.system())
    machine = "aarch64" if platform.machine().lower() in {"aarch64", "arm64"} else platform.machine().lower()
    if machine == "amd64":
        machine = "x86_64"
    require(host_pattern and re.fullmatch(host_pattern, native) and native.split("-")[0] == machine,
            "unsupported or non-native compiler host (Linux GNU, macOS or Windows MSVC)")
    require(re.fullmatch(r"rustc [0-9]+\.[0-9]+\.[0-9]+ \([a-f0-9]+ [0-9-]+\)", compiler[0]),
            "verification requires a released trusted Rust compiler")
    flags = [f"--remap-path-prefix={work.resolve()}=/p01-build"]
    if native.endswith("-windows-msvc"):
        flags += ["-C", "link-arg=/Brepro"]
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    lock = (source / "Cargo.lock").read_bytes()
    metadata = json.loads(run(cargo, "metadata", "--locked", "--offline", "--format-version", "1"))
    packages = metadata["packages"]
    nodes = metadata["resolve"]["nodes"]
    require(len(packages) == len(nodes) == 1 and not nodes[0]["dependencies"]
            and packages[0]["name"] == BIN and packages[0]["source"] is None
            and Path(metadata["workspace_root"]).resolve() == source.resolve(),
            "runtime build must be the standalone dependency-free crate")
    run(cargo, "build", "--release", "--locked", "--offline", "--target", native, "--bin", BIN)
    require((source / "Cargo.lock").read_bytes() == lock, "offline build rewrote the lockfile")
    program = BIN + (".exe" if os.name == "nt" else "")
    binary = SDK.read_regular(target / native / "release" / program, LIMIT)
    return native, compiler[0], program, binary


def runtime_archive(revision, work, cargo, rustc):
    native, compiler, program, binary = compile_trusted(revision, work, cargo, rustc)
    manifest = {
        "schema": 1,
        "package": "simumonde-p01-runtime",
        "revision": revision,
        "target": native,
        "compiler": compiler,
        "profile": "release",
        "executable": program,
        "executable_size": len(binary),
        "executable_sha256": SDK.sha256(binary),
        "intended_use": "fictional-simulation",
    }
    files = {
        "RUNTIME.json": (json.dumps(manifest, sort_keys=True, separators=(",", ":")) + "\n").encode("ascii"),
        "README.txt": (
            "Standalone SimuMonde P01 fictional simulation runtime. Not a clinical model.\n"
            f"Run {program} calculated-scenario or {program} passive-scenario.\n"
            f"Save: {program} passive-save 1 checkpoint.bin\n"
            f"Resume: {program} passive-resume checkpoint.bin\n"
            "Run on the indicated native target; OS/runtime compatibility is not guaranteed.\n"
        ).encode("ascii"),
        program: binary,
    }
    files["SHA256SUMS"] = "".join(
        f"{SDK.sha256(data)}  {name}\n" for name, data in sorted(files.items())
    ).encode("ascii")
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for name, data in sorted(files.items()):
            member = tarfile.TarInfo(name)
            member.size = len(data)
            member.mode = 0o755 if name == program else 0o644
            member.mtime = member.uid = member.gid = 0
            tar.addfile(member, io.BytesIO(data))
    raw = stream.getvalue()
    require(len(raw) <= LIMIT, "runtime archive exceeds its size bound")
    name = f"p01-runtime-{native}.tar"
    return name, raw, files, manifest


def smoke(raw, expected, manifest, directory):
    # Caller already compared the entire archive with trusted rebuilt bytes.
    directory.mkdir()
    seen = set()
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as tar:
        for member in tar:
            name = member.name
            require(name in expected and name not in seen and member.isfile(),
                    "unexpected runtime archive member")
            check = tar.extractfile(member)
            require(check is not None, "missing runtime member body")
            with check:
                raw_member = check.read(member.size + 1)
            require(raw_member == expected[name], "runtime extraction did not reproduce bytes")
            path = directory / name
            with path.open("xb") as output:
                output.write(raw_member)
            if name == manifest["executable"] and os.name != "nt":
                path.chmod(0o755)
            seen.add(name)
    require(seen == set(expected), "missing runtime archive members")
    binary = directory / manifest["executable"]

    def run(*args):
        return subprocess.check_output([binary, *args], cwd=directory, timeout=15)

    calculated = run("calculated-scenario").decode("ascii").splitlines()
    require(len(calculated) == 8 and calculated[1] == "fixture=calculated-scenario",
            "wrong calculated runtime trace")
    rows = [line.split("\t") for line in calculated[5:]]
    require([row[7:9] for row in rows] == [["none", "0"], ["air-to-fluid", "4"], ["fluid-to-air", "4"]]
            and [row[-1] for row in rows] == ["100"] * 3,
            "runtime did not conserve the calculated fixture")
    full = run("passive-scenario").splitlines(keepends=True)
    require(len(full) == 8 and full[1].strip() == b"fixture=passive-scenario",
            "wrong standalone passive trace")
    for steps in (1, 2):
        save = directory / f"split-{steps}.bin"
        run("passive-save", str(steps), save)
        before = SDK.read_regular(save, 4096)
        require(run("passive-resume", save) == b"".join(full[:5] + full[5 + steps:])
                and SDK.read_regular(save, 4096) == before,
                "native save/reopen did not preserve the exact scenario suffix")
    return {"calculated_transfer_nmol": [0, 4, -4], "exact_restart_suffix_steps": [1, 2]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="operation", required=True)
    export = modes.add_parser("export")
    export.add_argument("--output-dir", required=True, type=Path)
    verify = modes.add_parser("verify")
    verify.add_argument("archive", type=Path)
    inspect = modes.add_parser("inspect-linux-build-inputs")
    for mode in (export, verify, inspect):
        if mode is not inspect:
            mode.add_argument("--expect-revision", required=True)
        mode.add_argument("--expect-linux-build-inputs-sha256",
                          help="refuse differing observed GNU build inputs before any build")
        mode.add_argument("--cargo", required=True, type=Path, help="trusted installed cargo executable")
        mode.add_argument("--rustc", required=True, type=Path, help="trusted installed rustc executable")
    args = parser.parse_args()
    try:
        if args.operation == "inspect-linux-build-inputs":
            print(json.dumps(linux_build_inputs(args.cargo, args.rustc, args.expect_linux_build_inputs_sha256),
                             sort_keys=True))
            return
        expected = args.expect_linux_build_inputs_sha256
        if expected is not None:
            linux_build_inputs(args.cargo, args.rustc, expected)
        if args.operation == "export" and os.path.lexists(args.output_dir):
            raise FileExistsError("choose a fresh runtime output directory")
        with tempfile.TemporaryDirectory(prefix="simumonde-p01-runtime-") as directory:
            work = Path(directory)
            name, raw, files, manifest = runtime_archive(args.expect_revision, work, args.cargo, args.rustc)
            report = {"archive": name, "bytes": len(raw), "sha256": SDK.sha256(raw), **manifest}
            if expected is not None:
                report["linux_build_inputs"] = linux_build_inputs(args.cargo, args.rustc, expected)
            if args.operation == "export":
                SDK.publish_new(args.output_dir, {name: raw, name + ".sha256": SDK.sidecar(raw, name)})
            else:
                provided = SDK.read_regular(args.archive, LIMIT)
                require(args.archive.name == name and SDK.read_regular(
                    args.archive.with_name(name + ".sha256"), 192
                ) == SDK.sidecar(provided, name), "runtime name or sidecar checksum mismatch")
                require(provided == raw, "runtime differs from a fresh trusted native build")
                report.update(verified=True, evidence=smoke(provided, files, manifest, work / "extracted"))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, tarfile.TarError) as error:
        parser.exit(1, f"P01 runtime {args.operation} failed: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
