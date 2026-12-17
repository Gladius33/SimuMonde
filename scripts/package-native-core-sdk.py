#!/usr/bin/env python3
"""Export a deterministic, dependency-free library-only SimuMonde SDK from trusted Git."""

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
PACKAGE = "simumonde-core"
SOURCE = f"crates/{PACKAGE}"
TOOLCHAIN = "1.100.1"
LIMIT = 2 * 1024 * 1024
FILE_LIMIT = 256 * 1024
FILE_COUNT = 128
PORTABLE_SOURCE = re.compile(r"src/(?:[A-Za-z0-9_]+/)*[A-Za-z0-9_]+\.rs")
WINDOWS_RESERVED = {"con", "prn", "aux", "nul", *[f"com{i}" for i in range(1, 10)],
                    *[f"lpt{i}" for i in range(1, 10)]}
SMOKE = "simumonde-sdk-example"
SMOKE_MAIN = r'''
use simumonde_core::extension_checkpoint::{
    ExtensionCheckpoint, ExtensionProcessor, ExtensionSchema, ExtensionSection, ExtensionSpec,
};
use std::path::Path;
use simumonde_core::causal_trace::CausalTrace;
use simumonde_core::{command_transaction::CommandOutcome, scheduler::Config, scheduler_checkpoint::PersistentClock};
fn clock(action: &str, path: &Path) {
    match action {
        "prepare" => {
            let cfg=Config { tick_ms: 100.0, ..Config::default() };
            let mut c=PersistentClock::create(path,cfg).unwrap();
            assert!(matches!(c.advance("recipient-first-interval-01",225.0),Ok(CommandOutcome::Applied(2))));
            let s=c.counters().unwrap();
            assert_eq!((s.ticks,s.debt_ms),(2,25.0));
            println!("PREPARED 2 ticks, 25 ms retained");
        }
        "retry" => {
            let before=std::fs::read(path).unwrap();
            let mut c=PersistentClock::open(path).unwrap();
            assert!(matches!(c.advance("recipient-first-interval-01",225.0),Ok(CommandOutcome::Replayed(2))));
            assert!(c.advance("recipient-first-interval-01",226.0).is_err());
            assert_eq!(std::fs::read(path).unwrap(),before);
            let s=c.counters().unwrap();
            assert_eq!((s.ticks,s.debt_ms),(2,25.0));
            println!("RESUMED same receipt, altered request refused, bytes unchanged");
        }
        "advance" => {
            let mut c=PersistentClock::open(path).unwrap();
            assert!(matches!(c.advance("recipient-second-interval-02",75.0),Ok(CommandOutcome::Applied(1))));
            let s=c.counters().unwrap();
            assert_eq!((s.ticks,s.debt_ms),(3,0.0));
            println!("CONTINUED 3 ticks, 0 ms retained");
        }
        _=>panic!("invalid fixture step"),
    }
}
const KEY: ExtensionSchema = ExtensionSchema { namespace: "sdk.counter", version: 1 };
fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [action, first, second] = args.as_slice() {
        assert_eq!(action, "causal-prefix");
        let first = CausalTrace::open_file(Path::new(first)).expect("pinned trace");
        let second = CausalTrace::open_file(Path::new(second)).expect("current trace");
        assert_eq!(first.tail().through, 2);
        let suffix: Vec<_> = second
            .replay_verified(&first, first.tail(), second.capabilities())
            .expect("exact exported prefix")
            .map(|event| (event.id, event.at.tick))
            .collect();
        assert_eq!(suffix, [(3, 3), (4, 4)]);
        println!("EXACT CAUSAL PREFIX 2, SUFFIX 3 4");
        return;
    }
    let [action, file] = args.as_slice() else { panic!("expected action and path") };
    let path = Path::new(file);
    let action_name = action.to_str().expect("expected an ASCII smoke action");
    if let Some(step) = action_name.strip_prefix("clock-") {
        clock(step, path);
        return;
    }
    let specs = [ExtensionSpec { schema: KEY, max_payload: 1,
        validate: |bytes| bytes.len() == 1 && (1..=4).contains(&bytes[0]) }];
    let mut store = if action == "init" {
        ExtensionCheckpoint::create(path, &specs, &[ExtensionSection { schema: KEY, payload: &[1] }])
    } else {
        ExtensionCheckpoint::open(path, &specs)
    }.unwrap();
    if action == "step" {
        store.process(&[ExtensionProcessor {
            schema: KEY,
            process: |snapshot, draft| {
                let previous = snapshot.get(KEY).unwrap()[0];
                draft.extend(&[previous + 1])
            },
        }]).unwrap();
    }
    println!("{}", store.get(KEY).unwrap()[0]);
}
'''


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(bytes_):
    return hashlib.sha256(bytes_).hexdigest()


def git(*args):
    return subprocess.check_output(
        ["git", "-C", REPO, *args], env=os.environ | {"GIT_NO_REPLACE_OBJECTS": "1"},
        timeout=30,
    )


def blob(identity):
    size = int(git("cat-file", "-s", identity))
    require(0 < size <= FILE_LIMIT, "Git SDK input is empty or over its file bound")
    data = git("cat-file", "blob", identity)
    require(len(data) == size, "Git SDK input size changed")
    return data


def inputs(revision):
    require(re.fullmatch(r"(?:[a-f0-9]{40}|[a-f0-9]{64})", revision) is not None,
            "supply an exact trusted lowercase Git commit ID")
    require(git("rev-parse", "--verify", f"{revision}^{{commit}}").decode().strip() == revision,
            "the SDK revision is not the selected commit object")
    scope = ["Cargo.toml", f"{SOURCE}/Cargo.toml", f"{SOURCE}/build.rs", f"{SOURCE}/src"]
    tree = git("ls-tree", "-r", "-z", "--full-tree", revision, "--", *scope)
    require(0 < len(tree) <= FILE_LIMIT and tree.endswith(b"\0"), "unsupported Git SDK tree")
    manifests = {}
    library = {}
    portable_names = set()
    for entry in tree.decode("utf-8").split("\0")[:-1]:
        info, name = entry.split("\t", 1)
        mode, kind, identity = info.split()
        if name.startswith(f"{SOURCE}/src/bin/"):
            continue  # runtime CLI files are intentionally outside the library SDK
        require(mode == "100644" and kind == "blob", "SDK requires ordinary tracked source files")
        if name in scope[:2]:
            manifests[name] = blob(identity)
            continue
        require(name.startswith(f"{SOURCE}/src/"), f"unexpected SDK build input: {name}")
        relative = name.removeprefix(f"{SOURCE}/")
        require(PORTABLE_SOURCE.fullmatch(relative) and len(relative.encode("ascii")) <= 100
                and all(part.split(".", 1)[0].lower() not in WINDOWS_RESERVED
                        for part in relative.split("/"))
                and relative.lower() not in portable_names and len(library) < FILE_COUNT,
                f"unsupported portable library path: {relative}")
        portable_names.add(relative.lower())
        library[relative] = blob(identity)
    require(set(manifests) == set(scope[:2]) and "src/lib.rs" in library
            and sum(map(len, library.values())) <= LIMIT,
            "SDK is missing its manifests/library or exceeds the size bound")
    return manifests, library


def package_manifest(manifests):
    inherited = tomllib.loads(manifests["Cargo.toml"].decode())["workspace"]["package"]
    upstream = tomllib.loads(manifests[f"{SOURCE}/Cargo.toml"].decode())
    minimum = upstream["package"]["rust-version"]
    require(minimum == {"workspace": True}
            or (isinstance(minimum, str) and re.fullmatch(r"[0-9]+\.[0-9]+", minimum)),
            "unsupported core Rust minimum")
    require(upstream == {
        "package": {
            "name": PACKAGE, "version": {"workspace": True}, "edition": {"workspace": True},
            "rust-version": minimum, "publish": False,
        },
        "features": {"default": []},
        "dependencies": {},
    }, "core manifest no longer matches the dependency-free library SDK")
    version, edition = inherited["version"], inherited["edition"]
    rust = inherited["rust-version"] if isinstance(minimum, dict) else minimum
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version) is not None
            and edition in ("2021", "2024") and re.fullmatch(r"[0-9]+\.[0-9]+", rust) is not None,
            "unsupported workspace package metadata")
    return version, library_manifest(version, edition, rust)


def library_manifest(version, edition, rust):
    """The one library-only contract, used by exporter and receiving checker."""
    require(isinstance(version, str) and re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version)
            and edition in ("2021", "2024") and isinstance(rust, str)
            and re.fullmatch(r"[0-9]+\.[0-9]+", rust),
            "unsupported SDK package metadata")
    contents = f'''[package]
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

[features]
default = []

[dependencies]
'''
    return contents.encode("ascii")


def cargo(directory, target, *args):
    return subprocess.check_output(
        ["rustup", "run", TOOLCHAIN, "cargo", *args], cwd=directory,
        env=os.environ | {"CARGO_NET_OFFLINE": "true", "CARGO_TARGET_DIR": str(target)},
        timeout=120,
    )


def write_staged(root, files):
    root.mkdir()
    for name, data in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as output:
            output.write(data)


def collect(revision, work):
    manifests, files = inputs(revision)
    version, files["Cargo.toml"] = package_manifest(manifests)
    files["SDK-SOURCE.json"] = (json.dumps({
        "kind": "simumonde-core-library-source-v1", "revision": revision,
        "package": PACKAGE, "version": version,
    }, sort_keys=True, separators=(",", ":")) + "\n").encode("ascii")
    stage = work / "lock-input"
    write_staged(stage, files)
    cargo(stage, work / "lock-target", "generate-lockfile", "--offline")
    lock = (stage / "Cargo.lock").read_bytes()
    require(tomllib.loads(lock.decode()) == {
        "version": 4,
        "package": [{"name": PACKAGE, "version": version}],
    }, "SDK lockfile resolved an unexpected package")
    files["Cargo.lock"] = lock
    return version, files


def canonical_archive(files):
    sums = "".join(f"{digest(data)}  {name}\n" for name, data in sorted(files.items()))
    full = files | {"SHA256SUMS": sums.encode("ascii")}
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for name, raw in sorted(full.items()):
            member = tarfile.TarInfo(name)
            member.size = len(raw)
            member.mode = 0o644
            member.mtime = member.uid = member.gid = 0
            archive.addfile(member, io.BytesIO(raw))
    result = stream.getvalue()
    require(len(result) <= LIMIT, "canonical SDK exceeds the archive size bound")
    return result, full


def publish_new(directory, paths):
    directory.mkdir()
    links = []
    try:
        for path in paths:
            published = directory / path.name
            os.link(path, published)  # refuses existing entries, including links
            links.append(published)
    except BaseException:
        for path in reversed(links):
            path.unlink()
        try:
            directory.rmdir()
        except OSError:
            pass  # do not remove an unexpected concurrent entry
        raise


def export(revision, output):
    output = output.parent.resolve(strict=True) / output.name
    if os.path.lexists(output):
        raise FileExistsError("choose a fresh SDK output directory")
    with tempfile.TemporaryDirectory(prefix=".simumonde-sdk-", dir=output.parent) as temp:
        work = Path(temp)
        version, files = collect(revision, work)
        raw, full = canonical_archive(files)
        name = f"{PACKAGE}-sdk-{version}.tar"
        archive = work / name
        checksum = work / (name + ".sha256")
        archive.write_bytes(raw)
        checksum.write_text(f"{digest(raw)}  {name}\n", encoding="ascii", newline="\n")
        publish_new(output, [archive, checksum])
    return {"archive": str(output / name), "sha256": digest(raw), "bytes": len(raw),
            "revision": revision, "members": sorted(full)}


def regular(path, limit):
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode), "SDK input must be a regular file, not a link")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    # O_BINARY is required for raw tar bytes on Windows.
    flags |= getattr(os, "O_BINARY", 0)
    fd = os.open(path, flags)
    with os.fdopen(fd, "rb") as source:
        actual = os.fstat(source.fileno())
        require(stat.S_ISREG(actual.st_mode) and 0 < actual.st_size <= limit,
                "SDK input is not a bounded regular file")
        data = source.read(limit + 1)
    require(len(data) == actual.st_size, "SDK input size changed while reading")
    return data


def graph(directory, sdk, target, root):
    data = json.loads(cargo(
        directory, target, "metadata", "--locked", "--offline", "--no-default-features",
        "--format-version", "1",
    ))
    expected_edges = {PACKAGE: []}
    expected_paths = {PACKAGE: sdk / "Cargo.toml"}
    if root == SMOKE:
        expected_edges[SMOKE] = [PACKAGE]
        expected_paths[SMOKE] = directory / "Cargo.toml"
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    root_id = data["resolve"]["root"]
    require(len(packages) == len(data["packages"]) == len(nodes) == len(expected_edges)
            and set(nodes) == set(packages)
            and {p["name"] for p in packages.values()} == expected_edges.keys()
            and all(p["source"] is None and Path(p["manifest_path"]).resolve()
                    == expected_paths[p["name"]].resolve() for p in packages.values())
            and Path(data["workspace_root"]).resolve() == directory.resolve()
            and data["workspace_members"] == [root_id]
            and packages[root_id]["name"] == root,
            "built SDK graph contains an unexpected package or borrowed workspace")
    for identity, node in nodes.items():
        package = packages[identity]
        expected = expected_edges[package["name"]]
        actual = sorted(packages[item]["name"] for item in node["dependencies"])
        kinds = [entry for dep in node["deps"] for entry in dep["dep_kinds"]]
        require(not node["features"] and expected == actual
                and kinds == [{"kind": None, "target": None}] * len(expected),
                "unexpected SDK features or dependencies")
        if package["name"] == PACKAGE:
            require([(t["name"], t["kind"]) for t in package["targets"]]
                    == [("simumonde_core", ["lib"])], "SDK exposed a non-library Cargo target")


def received_files(raw, name, revision):
    """Capture validated bytes; never follow archive paths onto the filesystem."""
    require(0 < len(raw) <= LIMIT, "received SDK exceeds its archive bound")
    required = {"Cargo.toml", "Cargo.lock", "SDK-SOURCE.json", "SHA256SUMS"}
    files = {}
    seen = set()
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as package:
        for entry in package:
            path = entry.name
            require((path in required or (PORTABLE_SOURCE.fullmatch(path)
                     and not path.startswith("src/bin/")))
                    and len(path.encode("ascii")) <= 100 and path.lower() not in seen
                    and all(part.split(".", 1)[0].lower() not in WINDOWS_RESERVED
                            for part in path.split("/"))
                    and len(files) < FILE_COUNT + len(required) and entry.isfile()
                    and 0 < entry.size <= FILE_LIMIT,
                    "invalid received SDK archive member")
            with package.extractfile(entry) as source:
                files[path] = source.read(entry.size + 1)
            require(len(files[path]) == entry.size, "truncated received SDK archive member")
            seen.add(path.lower())
    require(required | {"src/lib.rs"} <= files.keys(), "received SDK is missing required members")
    content = {path: data for path, data in files.items() if path != "SHA256SUMS"}
    canonical, _ = canonical_archive(content)
    require(canonical == raw, "received SDK archive or checksum manifest is not canonical")
    package = tomllib.loads(files["Cargo.toml"].decode("ascii"))["package"]
    version = package["version"]
    expected = library_manifest(version, package["edition"], package["rust-version"])
    require(files["Cargo.toml"] == expected
            and name == f"{PACKAGE}-sdk-{version}.tar",
            "received SDK manifest or filename differs from the library-only contract")
    require(tomllib.loads(files["Cargo.lock"].decode("ascii")) == {
        "version": 4, "package": [{"name": PACKAGE, "version": version}],
    }, "received SDK lockfile is not the dependency-free library")
    source = {"kind": "simumonde-core-library-source-v1", "revision": revision,
              "package": PACKAGE, "version": version}
    metadata = (json.dumps(source, sort_keys=True, separators=(",", ":")) + "\n").encode("ascii")
    require(files["SDK-SOURCE.json"] == metadata, "received SDK source identity differs")
    return files


def inspect_received(raw, name, revision):
    """Validate the portable contract without Git or Cargo."""
    return len(received_files(raw, name, revision))


def build_extracted(sdk, work, *, causal_pair=None):
    compiler = subprocess.check_output(
        ["rustup", "run", TOOLCHAIN, "rustc", "-Vv"], cwd=work, text=True, timeout=15,
    )
    host = next((line.removeprefix("host: ") for line in compiler.splitlines()
                 if line.startswith("host: ")), "")
    require(re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,62}", host), "unsupported Rust host label")
    flags = ("--locked", "--offline", "--no-default-features", "--target", host)
    target = work / "clean-sdk-target"
    original_lock = (sdk / "Cargo.lock").read_bytes()
    graph(sdk, sdk, target, PACKAGE)
    cargo(sdk, target, "build", *flags, "--lib")
    require((sdk / "Cargo.lock").read_bytes() == original_lock, "SDK offline build rewrote lockfile")

    consumer = work / "independent-consumer"
    manifest = f'''[package]
name = "{SMOKE}"
version = "0.1.0"
edition = "2024"

[workspace]
resolver = "3"

[dependencies]
{PACKAGE} = {{ path = "../sdk", default-features = false }}
'''.encode("ascii")
    write_staged(consumer, {"Cargo.toml": manifest, "src/main.rs": SMOKE_MAIN.encode("ascii")})
    consumer_target = work / "clean-example-target"
    cargo(consumer, consumer_target, "generate-lockfile", "--offline")
    graph(consumer, sdk, consumer_target, SMOKE)
    cargo(consumer, consumer_target, "build", *flags)
    executable = consumer_target / host / "debug" / (SMOKE + (".exe" if os.name == "nt" else ""))
    state = work / "neutral-extension.bin"

    def run(action):
        return subprocess.check_output([executable, action, state], cwd=work, timeout=10).strip()

    require(run("init") == b"1" and run("step") == b"2", "SDK consumer did not execute its extension")
    persisted = state.read_bytes()
    require(run("status") == b"2" and state.read_bytes() == persisted
            and run("step") == b"3", "SDK consumer did not reopen its native checkpoint")
    clock_state = work / "neutral-clock.bin"

    def run_clock(step):
        return subprocess.check_output(
            [executable, "clock-" + step, clock_state], cwd=work, timeout=10,
        ).strip()

    def snapshot():
        info = clock_state.stat()
        return info.st_ino, info.st_size, info.st_mtime_ns, clock_state.read_bytes()

    require(run_clock("prepare") == b"PREPARED 2 ticks, 25 ms retained",
            "SDK consumer did not save fractional work")
    before = snapshot()
    require(run_clock("retry") == b"RESUMED same receipt, altered request refused, bytes unchanged"
            and snapshot() == before, "SDK receiver changed the exact published prefix")
    require(run_clock("advance") == b"CONTINUED 3 ticks, 0 ms retained",
            "SDK receiver did not complete the retained interval")
    evidence = {"values_after_init_step_reopen_step": [1, 2, 2, 3],
            "clock_receiver": {"ticks": [2, 2, 3], "debt_ms": [25, 25, 0],
                               "retry_read_only": True, "changed_input_refused": True},
            "sdk_packages": [PACKAGE], "consumer_packages": sorted([PACKAGE, SMOKE]),
            "host": host, "rustc": compiler.splitlines()[0]}
    if causal_pair is not None:
        first, second, divergent = causal_pair
        def snapshot_trace(path):
            return regular(path, LIMIT)
        before = tuple(snapshot_trace(p) for p in causal_pair)
        accepted = subprocess.run([executable, "causal-prefix", first, second],
                                  cwd=work, capture_output=True, timeout=10)
        denied = subprocess.run([executable, "causal-prefix", first, divergent],
                                cwd=work, capture_output=True, timeout=10)
        require(accepted.returncode == 0
                and accepted.stdout.strip() == b"EXACT CAUSAL PREFIX 2, SUFFIX 3 4"
                and denied.returncode != 0 and not denied.stdout and b"exact exported prefix: PrefixChanged" in denied.stderr
                and before == tuple(snapshot_trace(p) for p in causal_pair),
                "SDK cannot replay the runtime trace prefix without mutating it")
        evidence["causal_exchange"] = {"prefix_events": 2, "suffix_event_ids": [3, 4],
                                       "changed_prefix_refused": True, "read_only": True}
    return evidence


def verify(revision, archive):
    raw = regular(archive, LIMIT)
    sidecar = regular(archive.with_suffix(".tar.sha256"), 192)
    with tempfile.TemporaryDirectory(prefix="simumonde-sdk-check-") as temp:
        work = Path(temp)
        version, files = collect(revision, work)
        canonical, expected = canonical_archive(files)
        name = f"{PACKAGE}-sdk-{version}.tar"
        require(archive.name == name and sidecar == f"{digest(raw)}  {name}\n".encode("ascii"),
                "SDK filename or outer checksum does not match")
        require(raw == canonical, "SDK is not the exact canonical archive of the trusted revision")
        # No path extractor: extract only the member bytes whose exact
        # canonical representation was just compared to the trusted inputs.
        extracted = {}
        with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as package:
            for entry in package:
                source = package.extractfile(entry)
                require(entry.name in expected and source is not None, "unexpected SDK member")
                with source:
                    extracted[entry.name] = source.read(entry.size + 1)
        require(extracted == expected, "SDK extraction did not reproduce expected bytes")
        sdk = work / "sdk"
        write_staged(sdk, extracted)
        evidence = build_extracted(sdk, work)
    return {"verified": True, "revision": revision, "sha256": digest(raw),
            "bytes": len(raw), "members": sorted(expected), "offline": evidence}



def verify_received(revision, archive, pin, *, causal_pair=None):
    """Rehearse only explicitly trusted source bytes; the sidecar is not authority."""
    require(re.fullmatch(r"(?:[a-f0-9]{40}|[a-f0-9]{64})", revision) is not None,
            "supply an exact trusted lowercase Git commit ID")
    require(re.fullmatch(r"[a-f0-9]{64}", pin) is not None,
            "supply the independently trusted SDK SHA-256")
    raw = regular(archive, LIMIT)
    require(digest(raw) == pin, "SDK archive differs from the independent pin")
    sidecar = regular(archive.with_suffix(".tar.sha256"), 192)
    require(sidecar == f"{pin}  {archive.name}\n".encode("ascii"),
            "SDK filename or outer checksum does not match")
    files = received_files(raw, archive.name, revision)
    with tempfile.TemporaryDirectory(prefix="simumonde-sdk-received-") as temp:
        work = Path(temp)
        sdk = work / "sdk"
        write_staged(sdk, files)
        evidence = build_extracted(sdk, work, causal_pair=causal_pair)
    return {"status": "locally_rehearsed_trusted_source_sdk", "revision": revision,
            "sha256": pin, "members_checked": len(files), "offline": evidence,
            "compared_to_git": False, "runtime_archive_executed": False,
            "publication_authorized": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="operation", required=True)
    pack = modes.add_parser("export")
    pack.add_argument("--output-dir", required=True, type=Path)
    accept = modes.add_parser("verify")
    accept.add_argument("archive", type=Path)
    received = modes.add_parser("verify-received")
    received.add_argument("archive", type=Path)
    received.add_argument("--sdk-sha256", required=True)
    for mode in (pack, accept, received):
        mode.add_argument("--expect-revision", required=True)
    args = parser.parse_args()
    try:
        if args.operation == "export":
            report = export(args.expect_revision, args.output_dir)
        elif args.operation == "verify":
            report = verify(args.expect_revision, args.archive)
        else:
            report = verify_received(args.expect_revision, args.archive, args.sdk_sha256)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, tarfile.TarError) as error:
        parser.exit(1, f"core SDK {args.operation} failed: {error}\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
