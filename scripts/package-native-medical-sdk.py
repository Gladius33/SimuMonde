#!/usr/bin/env python3
"""Build a deterministic source SDK for the standalone fictional P01 demo.

Accepts only an explicitly trusted Git commit and exports only reviewed
source paths. The artifact has no other SimuMonde modules, embedded tools,
clinical claims or license grant. Verification rebuilds the exact trusted
archive and runs its own CLI offline in a fresh directory.
"""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import tarfile
import tempfile
import tomllib

REPO = Path(__file__).resolve().parents[1]
PACKAGE = "simumonde-medical"
PREFIX = f"crates/{PACKAGE}"
CONSUMER = "medical-sdk-consumer"
FILE_LIMIT = 256 * 1024
ARCHIVE_LIMIT = 2 * 1024 * 1024
SOURCE_FILES = (
    "arterial_ramp_program.rs",
    "arterial_rcr.rs",
    "arterial_rcr_fixture.rs",
    "arterial_rcr_periodic.rs",
    "arterial_reservoir.rs",
    "authored_adjustment.rs",
    "authored_adjustment_audit.rs",
    "authored_adjustment_fixture.rs",
    "authored_checkpoint.rs",
    "authored_inert_refinement.rs",
    "authored_inert_refined_program.rs",
    "authored_inert_refined_restart.rs",
    "authored_inert_retune.rs",
    "authored_inert_retune_restart.rs",
    "authored_inert_reference_terminal.rs",
    "authored_inert_subdivision.rs",
    "authored_observe.rs",
    "authored_program.rs",
    "authored_restart.rs",
    "authored_reciprocal_checkpoint.rs",
    "authored_reciprocal_inert.rs",
    "authored_reciprocal_inert_compare.rs",
    "authored_reciprocal_inert_observation.rs",
    "authored_reciprocal_inert_restart.rs",
    "authored_reciprocal_prefix.rs",
    "authored_reciprocal_program.rs",
    "authored_reciprocal_refined.rs",
    "authored_reciprocal_regulated.rs",
    "authored_reciprocal_regulated_checkpoint.rs",
    "authored_reciprocal_regulated_restart.rs",
    "authored_reciprocal_restart.rs",
    "authored_reciprocal_runner.rs",
    "authored_runner.rs",
    "authored_shared_pressure.rs",
    "authored_shared_pressure_run.rs",
    "authored_wall_energy.rs",
    "authored_joint_passive.rs",
    "authored_joint_setup.rs",
    "authored_joint_checkpoint.rs",
    "authored_joint_comparison.rs",
    "authored_trace_compare.rs",
    "authored_trigger_checkpoint.rs",
    "authored_trigger_fixture.rs",
    "authored_trigger_restart.rs",
    "authored_trigger_select.rs",
    "calculated_scenario.rs",
    "checkpoint_file.rs",
    "circulation_demo.rs",
    "chest_wall_closed_fixture.rs",
    "chest_wall_closed_return.rs",
    "chest_wall_closed_return_fixture.rs",
    "chest_wall_closed_system.rs",
    "chest_wall_energy.rs",
    "chest_wall_mechanics.rs",
    "chest_wall_phase_refinement.rs",
    "chest_wall_reference.rs",
    "chest_wall_reciprocal_checkpoint.rs",
    "chest_wall_reciprocal_pair.rs",
    "chest_wall_reciprocal_fixture.rs",
    "chest_wall_resolution_fixture.rs",
    "closed_compliant_pair.rs",
    "closed_hydraulic_loop.rs",
    "closed_passive_work.rs",
    "closed_shared_pressure.rs",
    "closed_shared_pressure_cycle.rs",
    "closed_shared_pressure_fixture.rs",
    "directional_advective_tracer.rs",
    "directional_advective_tracer_fixture.rs",
    "closed_loop_timeline.rs",
    "coupled_feedback.rs",
    "coupled_passive.rs",
    "exchange_contract.rs",
    "feedback_fixture.rs",
    "fictional_compartments.rs",
    "fixture_state.rs",
    "lib.rs",
    "linear_reservoir_kernel.rs",
    "loop_exchange_assembly.rs",
    "loop_exchange_checkpoint.rs",
    "joint_passive_reference.rs",
    "joint_passive_work.rs",
    "joint_fork_alignment.rs",
    "main.rs",
    "model_capabilities.rs",
    "named_exchange_fixture.rs",
    "named_exchange_restart.rs",
    "named_exchange_timeline.rs",
    "parallel_respiration.rs",
    "parallel_respiration_fixture.rs",
    "parallel_respiration_periodic.rs",
    "passive_bench.rs",
    "passive_checkpoint.rs",
    "passive_scenario.rs",
    "passive_three_store.rs",
    "passive_transfer.rs",
    "physical_demo.rs",
    "reciprocal_benchmark_compare.rs",
    "reciprocal_benchmark_reference.rs",
    "reciprocal_inert_fixture.rs",
    "reciprocal_inert_checkpoint.rs",
    "reciprocal_inert_trial.rs",
    "reciprocal_phase_refinement.rs",
    "reciprocal_regulated_fixture.rs",
    "reciprocal_volume_gate.rs",
    "regulated_reciprocal_observation.rs",
    "regulated_reciprocal_sampling.rs",
    "respiratory_flow_balance.rs",
    "respiratory_mechanics.rs",
    "shared_gauge_pressure.rs",
    "shared_pressure_system.rs",
    "pressure_driven_liquid.rs",
    "scenario_restart.rs",
    "steady_circulating_tracer.rs",
    "steady_circulating_tracer_fixture.rs",
    "steady_inert_circulation.rs",
    "subject.rs",
    "synthetic_air_liquid_coupling.rs",
    "synthetic_cardiorespiratory.rs",
    "synthetic_cardiorespiratory_fixture.rs",
    "synthetic_joint_checkpoint.rs",
    "synthetic_joint_ledger.rs",
    "synthetic_joint_program.rs",
    "synthetic_feedback.rs",
    "synthetic_feedback_score.rs",
    "synthetic_observation.rs",
    "synthetic_sampling.rs",
    "transfer_audit.rs",
    "transient_advective_tracer.rs",
    "transient_advective_tracer_fixture.rs",
    "units.rs",
    "ventilation_demo.rs",
)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def git(*args):
    return subprocess.check_output(
        ["git", "-C", REPO, *args], timeout=30,
        env=os.environ | {"GIT_NO_REPLACE_OBJECTS": "1"},
    )


def read_blob(oid):
    require(re.fullmatch(r"[a-f0-9]{40}|[a-f0-9]{64}", oid), "invalid Git blob identity")
    size = int(git("cat-file", "-s", oid))
    require(0 < size <= FILE_LIMIT, "Git source exceeds the file bound or is empty")
    data = git("cat-file", "blob", oid)
    require(len(data) == size, "Git blob size changed")
    return data


def pinned_inputs(revision):
    require(re.fullmatch(r"[a-f0-9]{40}|[a-f0-9]{64}", revision),
            "supply an exact trusted lowercase Git commit ID")
    require(git("rev-parse", "--verify", f"{revision}^{{commit}}").decode().strip() == revision,
            "revision is not the selected commit object")
    required = {"Cargo.toml", f"{PREFIX}/Cargo.toml",
                *(f"{PREFIX}/src/{name}" for name in SOURCE_FILES)}
    tree = git("ls-tree", "-r", "-z", "--full-tree", revision, "--",
               "Cargo.toml", f"{PREFIX}/Cargo.toml", f"{PREFIX}/src",
               f"{PREFIX}/build.rs", f"{PREFIX}/.cargo")
    require(0 < len(tree) <= FILE_LIMIT and tree.endswith(b"\0"), "unsupported source tree")
    files = {}
    for entry in tree.decode("utf-8").split("\0")[:-1]:
        info, name = entry.split("\t", 1)
        mode, kind, oid = info.split()
        require(name in required and name not in files and mode == "100644" and kind == "blob",
                "source tree contains a path or file type outside the reviewed SDK set")
        files[name] = read_blob(oid)
    require(set(files) == required, "revision is missing one or more reviewed SDK sources")
    require(sum(map(len, files.values())) <= ARCHIVE_LIMIT, "SDK source payload exceeds bound")
    return files


def package_files(revision):
    sources = pinned_inputs(revision)
    upstream = tomllib.loads(sources.pop(f"{PREFIX}/Cargo.toml").decode())
    inherited = tomllib.loads(sources.pop("Cargo.toml").decode())["workspace"]["package"]
    expected = {"name": PACKAGE, "version": {"workspace": True},
                "edition": {"workspace": True}, "rust-version": {"workspace": True},
                "description": "Standalone SimuMonde engine for fictional physiology simulation"}
    require(set(upstream) == {"package"} and upstream["package"] == expected,
            "the upstream P01 manifest no longer matches the reviewed dependency-free schema")
    version, edition, rust = [inherited[field] for field in ("version", "edition", "rust-version")]
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version) and edition == "2024"
            and re.fullmatch(r"[0-9]+\.[0-9]+(?:\.[0-9]+)?", rust),
            "unsupported workspace package metadata")
    manifest = f'''[package]
name = "{PACKAGE}"
version = "{version}"
edition = "{edition}"
rust-version = "{rust}"
publish = false
build = false
autobins = false
autoexamples = false
autotests = false
autobenches = false

[workspace]
resolver = "3"

[lib]
path = "src/lib.rs"

[[bin]]
name = "{PACKAGE}"
path = "src/main.rs"

[dependencies]
'''
    lock = f'''# This file is automatically @generated by Cargo.
# It is not intended for manual editing.
version = 4

[[package]]
name = "{PACKAGE}"
version = "{version}"
'''
    provenance = {
        "kind": "simumonde-medical-source-sdk-v1",
        "revision": revision,
        "package": PACKAGE,
        "version": version,
        "intended_use": "fictional-simulation",
    }
    files = {path.removeprefix(f"{PREFIX}/"): data for path, data in sources.items()}
    files |= {
        "Cargo.toml": manifest.encode("ascii"),
        "Cargo.lock": lock.encode("ascii"),
        "SDK-SOURCE.json": (json.dumps(provenance, sort_keys=True, separators=(",", ":")) + "\n").encode("ascii"),
        "README.txt": (
            "SimuMonde P01 fictional simulation SDK. This source snapshot is not a clinical model.\n"
            "Build: cargo build --locked --offline --bin simumonde-medical\n"
            "Try: target/debug/simumonde-medical passive-scenario\n"
            "The original repository revision is recorded in SDK-SOURCE.json.\n"
            "Library use from a separate Cargo crate (replace ../sdk with your extracted path):\n"
            '  [dependencies]\n  simumonde-medical = { path = "../sdk" }\n'
            "  let result = simumonde_medical::calculated_scenario::calculated_scenario()?;\n"
            "No license is selected or granted by this packaging script.\n"
        ).encode("ascii"),
    }
    files["SHA256SUMS"] = "".join(
        f"{sha256(data)}  {name}\n" for name, data in sorted(files.items())
    ).encode("ascii")
    return files, f"{PACKAGE}-sdk-{version}.tar"


def canonical_archive(files):
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for name, data in sorted(files.items()):
            info = tarfile.TarInfo(name)
            info.size = len(data)
            info.mode = 0o644
            info.mtime = info.uid = info.gid = 0
            tar.addfile(info, io.BytesIO(data))
    raw = stream.getvalue()
    require(len(raw) <= ARCHIVE_LIMIT, "archive exceeds the bound")
    return raw


def sidecar(data, name):
    return f"{sha256(data)}  {name}\n".encode("ascii")


def publish_new(directory, files):
    directory = directory.parent.resolve(strict=True) / directory.name
    with tempfile.TemporaryDirectory(prefix=".medical-sdk-", dir=directory.parent) as temp:
        stage = Path(temp)
        for name, data in files.items():
            (stage / name).write_bytes(data)
        directory.mkdir()  # rejects existing directory, file, or symlink
        links = []
        try:
            for name in files:
                published = directory / name
                os.link(stage / name, published)
                links.append(published)
        except BaseException:
            for path in reversed(links):
                path.unlink()
            try:
                directory.rmdir()
            except OSError:
                pass  # do not delete someone else's entry
            raise


def export(revision, output):
    files, name = package_files(revision)
    raw = canonical_archive(files)
    publish_new(output, {name: raw, name + ".sha256": sidecar(raw, name)})
    return {"archive": name, "bytes": len(raw), "revision": revision, "sha256": sha256(raw)}


def read_regular(path, limit):
    initial = path.lstat()
    require(stat.S_ISREG(initial.st_mode), "SDK input must be a regular file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    flags |= getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as source:
        actual = os.fstat(source.fileno())
        require(stat.S_ISREG(actual.st_mode) and 0 < actual.st_size <= limit,
                "SDK input is not a bounded regular file")
        data = source.read(limit + 1)
    require(len(data) == actual.st_size, "SDK input size changed while reading")
    return data


def extract_exact(raw, expected, target):
    target.mkdir()
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as tar:
        for entry in tar:
            source = tar.extractfile(entry)
            require(entry.name in expected and entry.isfile() and source is not None,
                    "unexpected canonical archive member")
            with source:
                data = source.read(entry.size + 1)
            require(data == expected[entry.name], "extracted member differs from the trusted input")
            path = target / entry.name
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as output:
                output.write(data)


def build_and_run(sdk, temp, cargo, rustc):
    # Explicit trusted compiler paths. Do not select workspace/registry
    # state or compiler wrappers inherited from the invoking environment.
    cargo = cargo.resolve(strict=True)
    rustc = rustc.resolve(strict=True)
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith(("CARGO", "RUST"))}
    target = temp / "target"
    env |= {"CARGO_HOME": str(temp / "cargo-home"), "CARGO_TARGET_DIR": str(target),
            "CARGO_NET_OFFLINE": "true", "RUSTC": str(rustc)}

    def run(*command):
        return subprocess.check_output(command, cwd=sdk, env=env, timeout=120)

    compiler = run(rustc, "-Vv").decode().splitlines()
    host = next((line.removeprefix("host: ") for line in compiler if line.startswith("host: ")), "")
    require(re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,62}", host), "unsupported compiler host label")
    lock = (sdk / "Cargo.lock").read_bytes()
    package_cfg = tomllib.loads((sdk / "Cargo.toml").read_text(encoding="ascii"))
    lock_cfg = tomllib.loads(lock.decode("ascii"))
    require(package_cfg["dependencies"] == {} and lock_cfg == {
        "version": 4,
        "package": [{"name": PACKAGE, "version": package_cfg["package"]["version"]}],
    }, "extracted Cargo manifest and lock do not describe the single crate")
    cargo_args = (cargo, "metadata", "--locked", "--offline", "--format-version", "1")
    metadata = json.loads(run(*cargo_args))
    packages = metadata["packages"]
    nodes = metadata["resolve"]["nodes"]
    require(len(packages) == len(nodes) == 1 and not nodes[0]["dependencies"]
            and packages[0]["name"] == PACKAGE and packages[0]["source"] is None
            and Path(metadata["workspace_root"]).resolve() == sdk.resolve()
            and Path(packages[0]["manifest_path"]).resolve() == (sdk / "Cargo.toml").resolve()
            and not packages[0]["dependencies"]
            and {(item["name"], tuple(item["kind"])) for item in packages[0]["targets"]}
            == {(PACKAGE, ("bin",)), ("simumonde_medical", ("lib",))},
            "extracted SDK is not an isolated dependency-free library and CLI")
    run(cargo, "build", "--locked", "--offline", "--target", host, "--lib", "--bin", PACKAGE)
    require((sdk / "Cargo.lock").read_bytes() == lock, "offline build rewrote its lock file")
    binary = target / host / "debug" / (PACKAGE + (".exe" if os.name == "nt" else ""))
    full = run(binary, "passive-scenario").splitlines(keepends=True)
    require(len(full) == 8 and full[1] == b"fixture=passive-scenario\n",
            "extracted demonstration did not produce the real scenario")
    for steps in (1, 2):
        checkpoint = temp / f"split-{steps}.bin"
        run(binary, "passive-save", str(steps), checkpoint)
        original = checkpoint.read_bytes()
        require(run(binary, "passive-resume", checkpoint) == b"".join(full[:5] + full[5 + steps:])
                and checkpoint.read_bytes() == original,
                "extracted CLI did not resume the exact recorded suffix")

    trace = run(binary, "calculated-scenario").decode("ascii").splitlines()
    directions = [row.split("\t")[7:9] for row in trace[5:]]
    require(directions == [["none", "0"], ["air-to-fluid", "4"], ["fluid-to-air", "4"]],
            "extracted CLI did not run the calculated transfer fixture")
    consumer = temp / "consumer"
    (consumer / "src").mkdir(parents=True)
    (consumer / "Cargo.toml").write_text(f'''[package]
name = "{CONSUMER}"
version = "0.1.0"
edition = "2024"

[workspace]
resolver = "3"

[dependencies]
{PACKAGE} = {{ path = "../sdk" }}
''', encoding="ascii", newline="\n")
    (consumer / "src/main.rs").write_text("""
use simumonde_medical::calculated_scenario::calculated_scenario;

fn main() {
    let run = calculated_scenario().expect("fixed fictional scenario");
    for row in run.observations {
        print!("{} ", row.step.committed.exchange.total_nanomoles());
    }
}
""".lstrip(), encoding="ascii", newline="\n")
    consumer_target = temp / "consumer-target"
    consumer_env = env | {"CARGO_TARGET_DIR": str(consumer_target)}
    def consumer_run(*command):
        return subprocess.check_output(command, cwd=consumer, env=consumer_env, timeout=120)

    consumer_run(cargo, "generate-lockfile", "--offline")
    manifest = json.loads(consumer_run(
        cargo, "metadata", "--locked", "--offline", "--format-version", "1",
    ))
    ids = {item["id"]: item["name"] for item in manifest["packages"]}
    edges = {ids[node["id"]]: sorted(ids[item] for item in node["dependencies"])
             for node in manifest["resolve"]["nodes"]}
    require(len(ids) == 2 and edges == {CONSUMER: [PACKAGE], PACKAGE: []}
            and all(item["source"] is None for item in manifest["packages"])
            and Path(manifest["workspace_root"]).resolve() == consumer.resolve(),
            "library import did not link solely to the extracted SDK")
    consumer_run(cargo, "build", "--locked", "--offline", "--target", host)
    example = consumer_target / host / "debug" / (CONSUMER + (".exe" if os.name == "nt" else ""))
    require(consumer_run(example) == b"100 100 100 ", "path-only fixture import failed")
    return {"offline": True, "packages": [PACKAGE], "compiler": compiler[0],
            "host": host, "exact_restart_suffix_steps": [1, 2], "calculated_transfer_nmol": [0, 4, -4],
            "consumer_packages": sorted([PACKAGE, CONSUMER]), "consumer_total_nmol": [100, 100, 100]}


def verify(revision, archive, cargo, rustc):
    files, name = package_files(revision)
    raw = read_regular(archive, ARCHIVE_LIMIT)
    require(archive.name == name and read_regular(archive.with_name(name + ".sha256"), 192)
            == sidecar(raw, name), "archive filename or sidecar checksum mismatch")
    require(raw == canonical_archive(files), "archive is not the exact trusted revision")
    with tempfile.TemporaryDirectory(prefix="simumonde-medical-sdk-verify-") as directory:
        temp = Path(directory)
        sdk = temp / "sdk"
        extract_exact(raw, files, sdk)
        evidence = build_and_run(sdk, temp, cargo, rustc)
    return {"archive": name, "bytes": len(raw), "revision": revision, "sha256": sha256(raw),
            "verified": True, "evidence": evidence}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="operation", required=True)
    pack = modes.add_parser("export")
    pack.add_argument("--output-dir", required=True, type=Path)
    accept = modes.add_parser("verify")
    accept.add_argument("archive", type=Path)
    accept.add_argument("--cargo", required=True, type=Path, help="trusted installed cargo executable")
    accept.add_argument("--rustc", required=True, type=Path, help="trusted installed rustc executable")
    for mode in (pack, accept):
        mode.add_argument("--expect-revision", required=True)
    args = parser.parse_args()
    try:
        if args.operation == "export":
            report = export(args.expect_revision, args.output_dir)
        else:
            report = verify(args.expect_revision, args.archive, args.cargo, args.rustc)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, tarfile.TarError) as error:
        parser.exit(1, f"medical SDK {args.operation} failed: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
