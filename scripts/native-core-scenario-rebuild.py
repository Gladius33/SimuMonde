"""Private builder for a native neutral runtime and its pinned library-only SDK.

Trust boundaries: the revision, build scripts, host toolchain, and empty
working directory are supplied by the caller. No built binary is executed,
no output is published, and an archive hash is not a signature.
"""

import os
from pathlib import Path
import runpy
import subprocess

HERE = Path(__file__).resolve().parent
SCENARIO = "crates/simumonde-core/src/bin/simumonde-scenario.rs"
SUPPORT = "crates/simumonde-core/src/bin/support/scenario_causal.rs"
WINDOW_META = "crates/simumonde-core/src/bin/support/scenario_causal_window_meta.rs"
REVIEWED = "crates/simumonde-core/src/bin/support/scenario_reviewed.rs"
OBSERVATION = "crates/simumonde-core/src/bin/support/scenario_observation.rs"
QUICKSTART = "docs/native-core-scenario-bundle.md"
PLAN = "fixtures/core-scenario-smoke.plan"
# This is an exact Git roster, not a walk over the caller's checkout.
ROSTER = (SCENARIO, SUPPORT, WINDOW_META, REVIEWED, OBSERVATION, QUICKSTART, PLAN)


def _pinned_files(revision, sdk):
    git, blob, require = (sdk[name] for name in ("git", "blob", "require"))
    tree = git("ls-tree", "-z", "--full-tree", revision, "--", *ROSTER)
    require(0 < len(tree) <= 8192 and tree.endswith(b"\0"), "invalid runtime source tree")
    files = {}
    for entry in tree.decode("ascii").split("\0")[:-1]:
        fields, name = entry.split("\t", 1)
        mode, kind, oid = fields.split()
        require(mode == "100644" and kind == "blob" and name in ROSTER and name not in files,
                "unexpected runtime source path or type")
        files[name] = blob(oid)
    require(set(files) == set(ROSTER), "missing runtime source input")
    return files


def _write_new(path, data):
    with path.open("xb") as stream:
        stream.write(data)


def build_pair(revision: str, target: str, rustc: Path, work: Path) -> dict:
    """Build one pair from a pinned Git revision in an existing empty workspace."""
    sdk = runpy.run_path(str(HERE / "package-native-core-sdk.py"))
    platform = runpy.run_path(str(HERE / "verify-native-core-scenario-bundle.py"))
    package = runpy.run_path(str(HERE / "package-native-core-scenario.py"))
    clock = runpy.run_path(str(HERE / "package-native-clock.py"))
    require = sdk["require"]
    platform["native_target"](target)
    require(not work.is_symlink() and work.is_dir()
            and not getattr(work.lstat(), "st_file_attributes", 0) & 0x400
            and not any(work.iterdir()), "build requires an existing empty owned directory")
    work = work.resolve(strict=True)
    # Keep rustup-style executable basenames intact when called via a shim.
    rustc = rustc.absolute()
    env = os.environ | {"SOURCE_DATE_EPOCH": "0"}
    compiler = subprocess.check_output((rustc, "-Vv"), cwd=work, env=env, timeout=15)
    compiler = compiler.decode("ascii").splitlines()
    require(bool(compiler) and compiler[0].startswith("rustc ")
            and [line for line in compiler if line.startswith("host: ")] == [f"host: {target}"],
            "compiler host does not exactly match the requested native target")

    version, files = sdk["collect"](revision, work)
    pinned = _pinned_files(revision, sdk)
    inputs = work / "runtime-inputs"
    sdk["write_staged"](inputs, pinned)
    output = work / "native"
    output.mkdir()
    flags = ("--edition", "2024", "--target", target, "-C", "opt-level=3",
             "-C", "codegen-units=1", "-C", "debuginfo=0",
             f"--remap-path-prefix={work}=/simumonde-core-native-build")
    library = output / "libsimumonde_core.rlib"
    subprocess.check_output(
        (rustc, work / "lock-input" / "src" / "lib.rs", "--crate-name", "simumonde_core",
         "--crate-type", "rlib", *flags, "-C", f"metadata={revision}-simumonde-core",
         "-o", library), cwd=work, env=env, timeout=160,
    )
    name = package["executable_name"](target)
    binary = output / name
    linker = ("-C", "link-arg=/Brepro") if target.endswith("-windows-msvc") else ()
    subprocess.check_output(
        (rustc, inputs / SCENARIO, "--crate-name", "simumonde_scenario", "--crate-type", "bin",
         *flags, "-C", f"metadata={revision}-simumonde-scenario", *linker,
         "--extern", f"simumonde_core={library}", "-L", f"dependency={output}", "-o", binary),
        cwd=work, env=env, timeout=160,
    )
    platform["executable_header"](binary, target)
    require(0 < binary.stat().st_size <= 24 * 1024 * 1024,
            "native runtime binary exceeds build bound")
    binary_sha256 = platform["digest"](binary)

    runtime = clock["write_archive"]([
        (f"bin/{name}", binary, 0o755),
        ("QUICKSTART.md", inputs / QUICKSTART, 0o644),
        ("plans/smoke.plan", inputs / PLAN, 0o644),
    ], output, package["PROFILE"], target)
    sdk_raw, _ = sdk["canonical_archive"](files)
    sdk_path = output / f"simumonde-core-sdk-{version}.tar"
    sdk_sha256 = sdk["digest"](sdk_raw)
    _write_new(sdk_path, sdk_raw)
    _write_new(sdk_path.with_suffix(".tar.sha256"),
               f"{sdk_sha256}  {sdk_path.name}\n".encode("ascii"))
    return {
        "runtime": runtime,
        "sdk": sdk_path,
        "compiler": compiler[0],
        "runtime_sha256": platform["digest"](runtime),
        "sdk_sha256": sdk_sha256,
        "binary_sha256": binary_sha256,
        "target": target,
    }
