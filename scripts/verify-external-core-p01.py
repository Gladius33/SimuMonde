#!/usr/bin/env python3
"""Verify the composition of two exact isolated SDKs by a fictional native host."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile
import zipfile

SCRIPTS = Path(__file__).resolve().parent
REPO = SCRIPTS.parent
FIXTURE = "fixtures/external-core-p01"
HOST_FILES = ("Cargo.toml", "Cargo.lock", "src/main.rs", "src/adapter.rs",
              "src/program_adapter.rs", "src/program_host.rs")
NAMES = ("external-p01-demo", "simumonde-core", "simumonde-medical")

AUTHORED_EXAMPLE = (
        b"p01-reciprocal-program-v1\n"
        b"duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n"
        b"1000\t0\t0\t0\t1\n1000\t1\t0\t0\t0\n1000\t0.4\t0\t0\t0.3\n"
        b"1000\t0\t0\t0\t0\n1000\t0.24\t0\t0\t0\n1000\t0.4\t0\t0\t0.15\n"
    )

def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def stage(work, revision):
    sdk_dir = work / "sdk"
    sdk_dir.mkdir()
    core = runpy.run_path(str(SCRIPTS / "package-native-core-sdk.py"))
    core_consumer = runpy.run_path(str(SCRIPTS / "verify-external-core-consumer.py"))
    med = runpy.run_path(str(SCRIPTS / "package-native-medical-sdk.py"))
    core_meta = core["export"](revision, work / "published-core")
    core_archive = Path(core_meta["archive"])
    core_data = core["regular"](core_archive, core["LIMIT"])
    with tempfile.TemporaryDirectory(dir=work) as intermediate:
        _, source = core["collect"](revision, Path(intermediate))
    canonical, core_files = core["canonical_archive"](source)
    require(core_data == canonical and core_meta["revision"] == revision
            and core_meta["sha256"] == hashlib.sha256(core_data).hexdigest(),
            "core SDK bytes differ from the requested tree")
    core["write_staged"](sdk_dir / "core", core_consumer["verified_sdk_files"](
        core_data, {"sha256": core_meta["sha256"], "bytes": len(core_data),
                    "members": sorted(core_files)}, core["PORTABLE_SOURCE"]))
    med_meta = med["export"](revision, work / "published-medical")
    med_archive = work / "published-medical" / med_meta["archive"]
    med_data = med["read_regular"](med_archive, med["ARCHIVE_LIMIT"])
    medical_files, _ = med["package_files"](revision)
    require(med_data == med["canonical_archive"](medical_files)
            and med_meta["revision"] == revision
            and med_meta["sha256"] == hashlib.sha256(med_data).hexdigest(),
            "medical SDK bytes differ from the requested tree")
    med["extract_exact"](med_data, medical_files, sdk_dir / "medical")
    host = work / "external"
    for relative in HOST_FILES:
        committed_path = f"{FIXTURE}/{relative}"
        listing = subprocess.check_output(
            ("git", "ls-tree", revision, "--", committed_path), cwd=REPO, timeout=15)
        require(listing.startswith(b"100644 blob "), "fixture source is not a regular Git blob")
        data = subprocess.check_output(("git", "show", f"{revision}:{committed_path}"),
                                       cwd=REPO, timeout=15)
        require(0 < len(data) <= 64 * 1024, "fixture file is missing or oversized")
        target = host / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    return (core_meta["sha256"], med_meta["sha256"])


def verify_graph(metadata, work):
    packages = {p["name"]: p for p in metadata["packages"]}
    graph = metadata["resolve"]
    nodes = {n["id"]: n for n in graph["nodes"]}
    require(len(packages) == len(nodes) == len(metadata["packages"]) == 3
            and set(packages) == set(NAMES), "external build must have exactly three packages")
    ids = {name: package["id"] for name, package in packages.items()}
    demo, core, med = (ids[name] for name in NAMES)
    expected_manifests = (work / "external", work / "sdk" / "core", work / "sdk" / "medical")
    require(set(ids.values()) == set(nodes) and graph["root"] == demo
            and metadata["workspace_members"] == [demo], "wrong composed workspace")
    for name, library in zip(NAMES, expected_manifests):
        package, node = packages[name], nodes[ids[name]]
        require(package["source"] is None and not node["features"]
                and Path(package["manifest_path"]).resolve() == (library / "Cargo.toml").resolve(),
                "unexpected source path or feature in resolved composed workspace")
    require(set(nodes[demo]["dependencies"]) == {core, med}
            and len(nodes[demo]["deps"]) == 2, "host does not directly consume both SDKs")
    require(all(dep["dep_kinds"] == [{"kind": None, "target": None}] for dep in nodes[demo]["deps"]),
            "host dependencies must be direct, unconditional normal dependencies")
    for leaf in (core, med):
        require(not nodes[leaf]["dependencies"] and not nodes[leaf]["deps"],
                "the libraries must remain independent dependency-free leaves")


def run_cases(binary, directory):
    direct, split, late = (directory / f"{name} with spaces.bin" for name in ("direct", "split", "late"))
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith(("CARGO", "RUST"))}
    env["PATH"] = str(directory / "no-tools")

    def invoke(verb, path, *extra, rejection=None):
        result = subprocess.run((binary, verb, path, *map(str, extra)), cwd=directory,
                                env=env, capture_output=True, timeout=30, check=False)
        if rejection is not None:
            require(result.returncode != 0 and not result.stdout and rejection in result.stderr,
                    f"transaction did not reject for the expected reason: {result.stderr[:300]!r}")
            return None
        require(result.returncode == 0, f"{verb} failed: {result.stderr[:300]!r}")
        record = json.loads(result.stdout)
        require(record["schema"] == "p01-core-integration-v1"
                and record["model_ms"] == record["ticks"] * 1000
                and len(bytes.fromhex(record["checkpoint_hex"])) == 144,
                "model state is not bound to the committed core clock")
        return record

    a, b = invoke("init", direct), invoke("init", split)
    require(a["checkpoint_hex"] == b["checkpoint_hex"] and a["ticks"] == b["ticks"] == 0,
            "initial states differ")
    full = invoke("advance", direct, "p01-integration-full", 0, 4000)
    first = invoke("advance", split, "p01-integration-first", 0, 2000)
    saved = split.read_bytes()
    receipt = invoke("advance", split, "p01-integration-first", 0, 2000)
    require(receipt["replayed"] is True and first["replayed"] is False
            and receipt["checkpoint_hex"] == first["checkpoint_hex"] and split.read_bytes() == saved,
            "replayed receipt changed owner state")
    paused = invoke("pause", split, "p01-integration-paused", 1)
    require(paused["ticks"] == 2 and paused["checkpoint_hex"] == first["checkpoint_hex"],
            "pause advanced the module")
    second = invoke("advance", split, "p01-integration-second", 2, 2000)
    settled = split.read_bytes()
    check = invoke("status", split)
    require(check["checkpoint_hex"] == second["checkpoint_hex"] == full["checkpoint_hex"]
            and full["ticks"] == second["ticks"] == check["ticks"] == 4 and split.read_bytes() == settled,
            "reopen changed model state or differed from four continuous ticks")
    invoke("init", late)
    old = invoke("advance", late, "p01-integration-prime", 0, 3000)
    require(old["ticks"] == 3 and old["revision"] == 1, "late failure setup must reach the third tick")
    frozen = late.read_bytes()
    invoke("advance", late, "p01-integration-late-failure", 1, 2000,
           rejection=b"unsupported inert scheduler tick")
    after = invoke("status", late)
    require(after == (old | {"replayed": None}) and late.read_bytes() == frozen,
            "a rejected later tick left an earlier tick or a receipt committed")
    return {"ticks": [0, 2, 2, 4], "restart_exact": True, "receipt_replayed_without_mutation": True,
            "late_batch_rollback": True,
            "model_sha256": hashlib.sha256(bytes.fromhex(full["checkpoint_hex"])).hexdigest()}


def authored_cases(binary, directory):
    base = AUTHORED_EXAMPLE
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith(("CARGO", "RUST"))}
    env["PATH"] = str(directory / "no-tools")

    def invoke(verb, path, *extra, rejection=None):
        result = subprocess.run((binary, verb, path, *map(str, extra)), cwd=directory,
                                env=env, capture_output=True, timeout=30, check=False)
        if rejection is not None:
            require(result.returncode != 0 and not result.stdout and rejection in result.stderr,
                    f"authored request did not reject as expected: {result.stderr[:300]!r}")
            return None
        require(result.returncode == 0, f"{verb} failed: {result.stderr[:300]!r}")
        record = json.loads(result.stdout)
        require(record["schema"] == "p01-core-authored-integration-v1"
                and record["model_ms"] == record["ticks"] * 1000
                and record["phases"] == 6 and len(bytes.fromhex(record["checkpoint_hex"])) == 144,
                "authored model and core frontier disagree")
        return record

    source = directory / "authored input.tsv"
    whole, split, variant, late = (directory / f"authored {name}.bin"
                                    for name in ("whole", "split", "variant", "late"))
    source.write_bytes(base)
    starts = [invoke("authored-init", state, source) for state in (whole, split, late)]
    require(all(x["ticks"] == x["revision"] == 0 and x["replayed"] is None for x in starts)
            and all(base in state.read_bytes() for state in (whole, split, late)),
            "owner initialization did not bind the exact raw input")
    edited = base.replace(b"1000\t0.4\t0\t0\t0.3", b"1000\t0.8\t0\t0\t0.3")
    require(edited != base, "test scenario edit did not change any byte")
    source.write_bytes(edited)
    invoke("authored-init", variant, source)
    require(edited in variant.read_bytes() and edited not in split.read_bytes(),
            "a newly authored scenario replaced an existing owned program")
    source.unlink()

    a = invoke("authored-advance", whole, "p01-authored-full-first", 0, 4000)
    full = invoke("authored-advance", whole, "p01-authored-full-final", 1, 2000)
    first = invoke("authored-advance", split, "p01-authored-split-first", 0, 2000)
    first_other = invoke("authored-advance", variant, "p01-authored-variant-first", 0, 2000)
    require(first["checkpoint_hex"] == first_other["checkpoint_hex"],
            "a later authored input altered the committed prefix")
    frozen = split.read_bytes()
    receipt = invoke("authored-advance", split, "p01-authored-split-first", 0, 2000)
    require(receipt["replayed"] is True and split.read_bytes() == frozen,
            "authored duplicate receipt mutates state")
    paused = invoke("authored-pause", split, "p01-authored-split-pause", 1)
    jumped = invoke("authored-advance", split, "p01-authored-split-middle", 2, 2000)
    final = invoke("authored-advance", split, "p01-authored-split-final", 3, 2000)
    saved = split.read_bytes()
    reopened = invoke("authored-status", split)
    other = invoke("authored-advance", variant, "p01-authored-variant-final", 1, 4000)
    require([a["ticks"], first["ticks"], paused["ticks"], jumped["ticks"], final["ticks"]] == [4,2,2,4,6]
            and paused["checkpoint_hex"] == first["checkpoint_hex"]
            and jumped["checkpoint_hex"] == a["checkpoint_hex"]
            and final["checkpoint_hex"] == reopened["checkpoint_hex"] == full["checkpoint_hex"]
            and other["checkpoint_hex"] != full["checkpoint_hex"]
            and base in saved and split.read_bytes() == saved,
            "authored scenario did not resume exactly or apply the actual type-approved input")
    invoke("authored-advance", late, "p01-authored-prime-a", 0, 4000)
    before = invoke("authored-advance", late, "p01-authored-prime-b", 1, 1000)
    require(before["ticks"] == 5, "invalid late transaction setup")
    unchanged = late.read_bytes()
    invoke("authored-advance", late, "p01-authored-overrun", 2, 2000,
           rejection=b"authored scenario is complete")
    require(late.read_bytes() == unchanged and invoke("authored-status", late)["ticks"] == 5,
            "an overrun left its earlier valid tick committed")
    source.write_bytes(base.replace(b"1000\t", b"999\t", 1))
    refused = directory / "bad authored timeline.bin"
    result = subprocess.run((binary, "authored-init", refused, source), cwd=directory,
                            env=env, capture_output=True, timeout=30, check=False)
    require(result.returncode != 0 and not result.stdout and not refused.exists(),
            "a non-fixed-duration program reached publication")
    return {"phases": 6, "source_file_deleted_before_execution": True,
            "branch_prefix_equal": True, "branch_final_differs": True,
            "exact_restart": True, "late_overrun_atomic": True,
            "model_sha256": hashlib.sha256(bytes.fromhex(full["checkpoint_hex"])).hexdigest()}


def prepare_host_archive(executable, evidence):
    """Package verified bytes; this is neither a signature nor release approval."""
    executable_bytes = executable.read_bytes()
    require(0 < len(executable_bytes) <= 16 * 1024 * 1024, "host binary exceeds archive bound")
    evidence = {**evidence, "host_binary_sha256": hashlib.sha256(executable_bytes).hexdigest(),
                "publication_status": "not-authorized-by-this-record"}
    encoded = (json.dumps(evidence, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
               + "\n").encode("ascii")
    readme = (
        "Fictional P01 plus neutral core demonstration. Not a clinical model.\n"
        "No redistribution authorization is granted by this archive.\n"
        "Verify the ZIP SHA-256 from a separately trusted channel before running.\n"
        "From a new private directory on the stated target, run the matching executable.\n"
        "Use 'authored-init case.bin EXAMPLE.tsv' to own the six fictitious 1s phases.\n"
        "Use 'authored-advance case.bin p01-example-step-a 0 4000', then\n"
        "'authored-advance case.bin p01-example-step-b 1 2000'. 'authored-status case.bin'\n"
        "checks the committed clock and model. The authored input is then in the checkpoint.\n"
        "The host is separate from the standalone P01 runtime and never loads native plugins.\n"
    ).encode("ascii")
    members = {
        "EXAMPLE.tsv": (AUTHORED_EXAMPLE, 0o644),
        "HOST-EVIDENCE.json": (encoded, 0o644),
        "README.txt": (readme, 0o644),
        executable.name: (executable_bytes, 0o755),
    }
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", compression=zipfile.ZIP_STORED) as target:
        for name, (payload, mode) in sorted(members.items()):
            info = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            info.create_system = 3
            info.external_attr = (0o100000 | mode) << 16
            target.writestr(info, payload)
    result = buffer.getvalue()
    with zipfile.ZipFile(io.BytesIO(result)) as verified:
        require(verified.namelist() == sorted(members)
                and all(verified.read(name) == payload for name, (payload, _) in members.items()),
                "generated host archive did not round-trip exact member bytes")
    return result, evidence


def publish_new_archive(path, document):
    parent = path.parent.resolve(strict=True)
    require(path.name not in {"", ".", ".."}, "invalid host archive file name")
    destination = parent / path.name
    require(not os.path.lexists(destination), "expected absent host archive")
    with tempfile.TemporaryDirectory(prefix=".p01-external-host-", dir=parent) as working:
        pending = Path(working) / "pending.zip"
        with pending.open("xb") as file:
            file.write(document)
            file.flush()
            os.fsync(file.fileno())
        # Publish only a complete file and do not replace a competing entry.
        # The target directory must be private and support hard links.
        os.link(pending, destination)
    require(destination.read_bytes() == document, "host archive did not preserve verified bytes")


def build_native_host(work, revision, rustc, host, env):
    """Compile the exact verified three-node sources with stable native identities."""
    output = work / "native"
    output.mkdir()
    flags = ("--edition", "2024", "--target", host, "-C", "opt-level=3",
             "-C", "codegen-units=1", "-C", "debuginfo=0",
             f"--remap-path-prefix={work.resolve()}=/p01-composed-build")
    leaves = (("simumonde_core", work / "sdk" / "core"),
              ("simumonde_medical", work / "sdk" / "medical"))
    deps = []
    for name, source in leaves:
        library = output / f"lib{name}.rlib"
        subprocess.check_output((rustc, source / "src" / "lib.rs", "--crate-name", name,
                                 "--crate-type", "rlib", *flags, "-C", f"metadata={revision}-{name}",
                                 "-o", library), cwd=work, env=env, timeout=160)
        deps.extend(("--extern", f"{name}={library}"))
    suffix = ".exe" if os.name == "nt" else ""
    binary = output / (NAMES[0] + suffix)
    linker = ("-C", "link-arg=/Brepro") if host.endswith("-windows-msvc") else ()
    subprocess.check_output((rustc, work / "external" / "src" / "main.rs",
                             "--crate-name", "external_p01_demo", "--crate-type", "bin",
                             *flags, "-C", f"metadata={revision}-external-p01",
                             *linker, *deps, "-L", f"dependency={output}", "-o", binary),
                            cwd=work, env=env, timeout=160)
    return binary


def prove(revision, cargo, rustc, export_path=None):
    with tempfile.TemporaryDirectory(prefix="simumonde-p01-external-") as directory:
        work = Path(directory)
        hashes = stage(work, revision)
        target = work / "target"
        env = {k: v for k, v in os.environ.items()
               if not k.upper().startswith(("CARGO", "RUST", "CC", "CXX", "CFLAGS", "LDFLAGS"))}
        env |= {"CARGO_HOME": str(work / "cargo-home"), "CARGO_TARGET_DIR": str(target),
                "CARGO_NET_OFFLINE": "true", "CARGO_INCREMENTAL": "0",
                "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "1", "CARGO_PROFILE_RELEASE_DEBUG": "0",
                "RUSTC": str(rustc), "SOURCE_DATE_EPOCH": "0"}
        demo = work / "external"
        def execute(*args):
            return subprocess.check_output(args, cwd=demo, env=env, timeout=160)
        compiler = execute(rustc, "-Vv").decode("ascii").splitlines()
        host = next(line[6:] for line in compiler if line.startswith("host: "))
        lockfile = demo / "Cargo.lock"
        lock = lockfile.read_bytes()
        metadata = json.loads(execute(cargo, "metadata", "--locked", "--offline", "--format-version", "1"))
        verify_graph(metadata, work)
        execute(cargo, "test", "--locked", "--offline", "--target", host)
        require(lockfile.read_bytes() == lock, "offline build rewrote the frozen host lockfile")
        native = build_native_host(work, revision, rustc, host, env)
        runtime = work / "runtime"
        runtime.mkdir()
        executable = runtime / native.name
        shutil.copy2(native, executable)
        for directory in ("sdk", "external", "target", "native", "cargo-home", "published-core", "published-medical"):
            shutil.rmtree(work / directory)
        proof = run_cases(executable, runtime)
        authored = authored_cases(executable, runtime)
        evidence = {"schema": "simumonde-p01-external-integration-evidence-v1",
                    "scope": "fictional-runtime-qualification", "target": host, "revision": revision,
                    "compiler": compiler[0],
                    "core_sdk_sha256": hashes[0], "p01_sdk_sha256": hashes[1],
                    "independent_leaves": True, "authored": authored, **proof}
        archive, evidence = prepare_host_archive(executable, evidence)
        internal = work / "verified-host.zip"
        publish_new_archive(internal, archive)
        try:
            publish_new_archive(internal, b"different archive")
        except ValueError:
            require(internal.read_bytes() == archive, "no-clobber changed the original host archive")
        else:
            raise ValueError("the host archive overwrote an existing destination")
        if export_path is not None:
            publish_new_archive(export_path, archive)
        return {**evidence, "host_archive_sha256": hashlib.sha256(archive).hexdigest(),
                "host_archive_bytes": len(archive), "host_archive_exported": export_path is not None}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--revision", required=True, help="trusted full checkout SHA")
    parser.add_argument("--cargo", required=True, type=Path)
    parser.add_argument("--rustc", required=True, type=Path)
    parser.add_argument("--export-host", type=Path,
                        help="optional new local ZIP file for the exact accepted host bytes")
    args = parser.parse_args()
    cargo, rustc = (path.resolve(strict=True) for path in (args.cargo, args.rustc))
    if args.export_host is None:
        evidence = prove(args.revision, cargo, rustc)
    else:
        with tempfile.TemporaryDirectory(prefix="simumonde-p01-repeat-") as directory:
            first, second = (Path(directory) / name for name in ("first.zip", "second.zip"))
            original = prove(args.revision, cargo, rustc, first)
            repeated = prove(args.revision, cargo, rustc, second)
            document = first.read_bytes()
            require(original == repeated and second.read_bytes() == document,
                    "independent build did not reproduce the accepted host archive")
            publish_new_archive(args.export_host, document)
            evidence = {**original, "host_archive_rebuilt_byte_exact": True}
    print(json.dumps(evidence, sort_keys=True))


if __name__ == "__main__":
    main()
