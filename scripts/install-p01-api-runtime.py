#!/usr/bin/env python3
"""Install or smoke-test a local synthetic API candidate without Git, Cargo or Rust."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
import hmac
import importlib.util
import json
import os
from pathlib import Path
import re
import secrets
import stat
import subprocess
import sys
import tarfile
import tempfile

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location(
    "_p01_api_verifier", Path(__file__).with_name("verify-p01-api-runtime.py")
)
VERIFY = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(VERIFY)
FORMAT, PACKAGE = VERIFY.FORMAT, VERIFY.PACKAGE
require = VERIFY.require

FIXTURE = (
    b"simumonde-synthetic-observations-v1\nprofile\tmale\t35\t1.78\t75\n"
    b"request\texercise\t0.15\t10000\nobserve\ttidal-volume\n"
)
CHECK = (
    b"simumonde-request-check-v1\tpulse-4.4.0\tobservations\tcontract-only\tnot-executed\n"
    b"selected\ttidal-volume\tmL\n"
)


def installed_files(directory, expected_sha, revision, libc):
    require(stat.S_ISDIR(directory.lstat().st_mode), "expected a real installed directory")
    permitted = FORMAT.expected_members(PACKAGE.PROGRAM)
    with os.scandir(directory) as entries:
        names = {entry.name for _, entry in zip(range(5), entries)}
    require(names == set(permitted), "installed directory does not match the candidate")
    contents = {
        name: FORMAT.read_regular(directory / name, limit) for name, limit in permitted.items()
    }
    raw = FORMAT.canonical_archive(contents, PACKAGE.PROGRAM)
    require(hmac.compare_digest(FORMAT.sha256(raw), expected_sha),
            "installed contents do not reproduce the trusted archive")
    return VERIFY.verify_files(contents, revision, libc), contents


def test_local_runtime(program, work):
    env = {"PATH": "/does-not-exist", "LC_ALL": "C", "HOME": str(work)}
    args = [program, "request-stdin", "check", "pulse-4.4.0"]
    check = subprocess.run(args, cwd=work, env=env, input=FIXTURE, capture_output=True,
                           timeout=10, check=True)
    require(check.stdout == CHECK and not check.stderr, "installed stdin contract did not match")

    token = secrets.token_hex(16)
    args = [program, "serve-local", "pulse-4.4.0", "0", "3"]
    with subprocess.Popen(args, cwd=work, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as child:
        try:
            child.stdin.write(token.encode("ascii") + b"\n")
            child.stdin.close()
            with ThreadPoolExecutor(max_workers=1) as pool:
                startup = pool.submit(child.stdout.readline, 128)
                try:
                    record = startup.result(timeout=5).decode("ascii").strip()
                except Exception:
                    child.kill()
                    raise
            label, address = record.split("\t")
            host, port = address.split(":")
            require((label, host) == ("simumonde-local-http-v1", "127.0.0.1"), "unsafe or invalid address")

            def send(path, authorized=True):
                connection = HTTPConnection(host, int(port), timeout=5)
                headers = {"Host": address, "Content-Type": "application/vnd.simumonde.scenario+tsv"}
                if authorized:
                    headers["Authorization"] = "Bearer " + token
                try:
                    connection.request("POST", "/v1/synthetic/" + path, FIXTURE, headers)
                    response = connection.getresponse()
                    return response.status, response.read(8193)
                finally:
                    connection.close()

            require(send("check", False) == (403, b"simumonde-request-error-v1\ttoken-required\n"),
                    "installed HTTP transport did not require its token")
            require(send("check") == (200, CHECK), "installed HTTP and stdin contracts disagree")
            require(send("run") == (503, b"simumonde-request-error-v1\tnative-disabled\n"),
                    "installed output implied a native run without a provider")
            require(child.wait(timeout=5) == 0 and not child.stderr.read(1024), "unclean API process exit")
        finally:
            if child.poll() is None:
                child.kill()
    return {"loopback_preflight_matches_stdin": True, "missing_token_refused": True,
            "native_provider_disabled_without_configuration": True}


def test_configured_provider(program, work, provider, probe, root, library_dir=None):
    """Check selected native identity and layout, never run a model."""
    identities = {
        "pulse-4.4.0": ([], "4.4.0", "data-layout-checked"),
        "biogears-8.2.0": (["biogears"], "8.2.0+1", "work-root-checked"),
    }
    prefix, version, layout = identities[provider]
    probe, root = probe.resolve(strict=True), root.resolve(strict=True)
    require(probe.is_file() and root.is_dir(), "native probe and local directory are required")
    env = {"PATH": "/does-not-exist", "LC_ALL": "C", "HOME": str(work)}
    if library_dir is not None:
        library_dir = library_dir.resolve(strict=True)
        require(library_dir.is_dir(), "the explicit native library directory does not exist")
        env["LD_LIBRARY_PATH"] = str(library_dir)
    item = subprocess.run([program, *prefix, "probe-info", probe, root], cwd=work, env=env,
                          timeout=20, capture_output=True, check=True)
    require(0 < len(item.stdout) <= 512 and not item.stderr and item.stdout.endswith(b"\n"),
            "invalid native preflight receipt")
    raw = item.stdout.decode("ascii").removesuffix("\n")
    require("\n" not in raw and "\r" not in raw, "invalid native preflight receipt")
    fields = raw.split("\t")
    require(len(fields) == 7 and fields[:3] == ["simumonde-local-provider-v1", provider, version]
            and fields[5:] == [layout, "synthetic-technical-only"]
            and re.fullmatch(r"[a-f0-9]{7,40}", fields[3]),
            "native identity or layout did not match the selected provider")
    operations = fields[4].split(",")
    require(0 < len(operations) <= 8 and all(re.fullmatch(r"[a-z][a-z-]{0,32}", op) for op in operations)
            and len(operations) == len(set(operations)), "invalid declared operations")
    return {
        "native_provider": provider, "native_version": version, "native_revision": fields[3],
        "native_operations": operations, "native_identity_verified": True,
        "verified_local_layout": layout, "simulation_executed": False, "clinical_validation": False,
    }


def run_installed_study(program, manifest, args):
    tools = Path(__file__).resolve().parents[1] / "tools" / "pulse-evaluation"
    # These are trusted helper scripts installed with this installer, not
    # scripts supplied by a study, a checkpoint, or a provider data root.
    if str(tools) not in sys.path:
        sys.path.insert(0, str(tools))
    spec = importlib.util.spec_from_file_location("_p01_installed_study", tools / "p01-study.py")
    require(spec is not None and spec.loader is not None, "trusted study helpers unavailable")
    study = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(study)
    expected = {"rust_api_sha256": manifest["executable_sha256"],
                "pulse_probe_sha256": args.probe_sha256,
                "technical_manifest_sha256": args.manifest_sha256}
    require(all(study.SHA_RE.fullmatch(value) for value in expected.values()),
            "trusted SHA-256 identities are required")
    if args.operation in ("study-batch-capture", "study-batch-recompute"):
        if args.operation == "study-batch-capture":
            require(not os.path.lexists(args.receipt), "receipt already exists")
            spec = study.read_regular(args.batch, study.BATCH_REQUEST_LIMIT)
            cases = study.batch_request(spec)
            results = study.run_studies(program, args.probe, args.native_root, expected,
                                       [req for _,req in cases], study.BATCH_TIMEOUT)
            payload = study.canonical(study.batch_receipt(spec, results, expected))
            require(len(payload) <= study.BATCH_RECEIPT_LIMIT, "batch receipt exceeds bound")
            study.capture_file(args.receipt, payload)
            status = "batch-captured"
        else:
            spec, bound_identity, prior = study.read_batch_receipt(args.receipt)
            require(bound_identity == expected, "trusted inputs do not match the saved batch")
            cases = [(name,req) for name,req,_ in prior]
            results = study.run_studies(program, args.probe, args.native_root, expected,
                                       [req for _,req in cases], study.BATCH_TIMEOUT)
            require(results == [out for _,_,out in prior], "batch did not recompute byte for byte")
            status = "batch-exact-recomputation"
        return {"study_status": status, "batch_sha256": study.digest(spec),
                "cases": {name:study.digest(out) for (name,_),out in zip(cases,results,strict=True)},
                "checkpoint_equivalence_claimed": False, "clinical_validation": False}

    parallel_window = getattr(args, "parallel_window", False)
    scheduling = {"parallel_window": True} if parallel_window else {}
    if args.operation == "study-capture":
        require(not os.path.lexists(args.receipt), "receipt already exists")
        request = study.request_body(study.read_regular(args.request, study.REQUEST_LIMIT))
        result = study.run_study(program, args.probe, args.native_root, expected, request, **scheduling)
        study.capture_file(args.receipt, study.canonical(study.receipt(request, result, expected)))
        action = "captured"
    else:
        saved, request, prior = study.read_receipt(args.receipt)
        require(saved["identity"] == expected, "trusted inputs do not match the saved receipt")
        result = study.run_study(program, args.probe, args.native_root, expected, request, **scheduling)
        require(result == prior, "native study did not recompute the receipt byte for byte")
        action = "exact-recomputation"
    return {"study_status": action, "result_sha256": study.digest(result),
            "checkpoint_equivalence_claimed": False, "clinical_validation": False,
            **({"study_schedule": "parallel-independent-windows"} if parallel_window else {})}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="operation", required=True)
    install = modes.add_parser("install")
    install.add_argument("archive", type=Path)
    install.add_argument("--install-dir", type=Path, required=True)
    smoke = modes.add_parser("smoke")
    smoke.add_argument("--install-dir", type=Path, required=True)
    native = modes.add_parser("native-check")
    native.add_argument("--install-dir", type=Path, required=True)
    native.add_argument("--provider", choices=("pulse-4.4.0", "biogears-8.2.0"), required=True)
    native.add_argument("--probe", type=Path, required=True)
    native.add_argument("--native-root", type=Path, required=True)
    native.add_argument("--library-dir", type=Path)
    capture = modes.add_parser("study-capture")
    capture.add_argument("--request", type=Path, required=True)
    replay = modes.add_parser("study-recompute")
    for mode in (capture, replay):
        mode.add_argument("--parallel-window", action="store_true",
                          help="opt in to three isolated native workers for one fictional support-window study")
    capture_batch = modes.add_parser("study-batch-capture")
    capture_batch.add_argument("--batch", type=Path, required=True)
    replay_batch = modes.add_parser("study-batch-recompute")
    for mode in (capture, replay, capture_batch, replay_batch):
        mode.add_argument("--install-dir", type=Path, required=True)
        mode.add_argument("--receipt", type=Path, required=True)
        mode.add_argument("--probe", type=Path, required=True)
        mode.add_argument("--native-root", type=Path, required=True)
        mode.add_argument("--probe-sha256", required=True)
        mode.add_argument("--manifest-sha256", required=True)
    for mode in (install, smoke, native, capture, replay, capture_batch, replay_batch):
        VERIFY.add_trust_arguments(mode)
    args = parser.parse_args()
    try:
        require(re.fullmatch(r"[a-f0-9]{64}", args.expect_sha256), "expected a lowercase archive SHA-256")
        PACKAGE.validate_revision(args.expect_revision)
        libc = VERIFY.host_libc()
        if args.operation == "install":
            manifest, files = VERIFY.verified_archive(args.archive, args.expect_sha256, args.expect_revision, libc)
            FORMAT.write_members(args.install_dir, files, PACKAGE.PROGRAM)
            status = {"installed": True, "executed": False}
        else:
            manifest, files = installed_files(args.install_dir, args.expect_sha256, args.expect_revision, libc)
            with tempfile.TemporaryDirectory(prefix="simumonde-api-installed-test-") as directory:
                private = Path(directory) / "runtime"
                FORMAT.write_members(private, files, PACKAGE.PROGRAM)
                if args.operation == "smoke":
                    status = test_local_runtime(private / PACKAGE.PROGRAM, private)
                elif args.operation == "native-check":
                    status = test_configured_provider(private / PACKAGE.PROGRAM, private,
                                                      args.provider, args.probe, args.native_root, args.library_dir)
                else:
                    status = run_installed_study(private / PACKAGE.PROGRAM, manifest, args)
            status |= {"installed": True, "executed": True}
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"local API {args.operation} refused: {error}\n")
    print(json.dumps(manifest | status | {"archive_sha256": args.expect_sha256,
                                         "host_gnu_libc": libc}, sort_keys=True))


if __name__ == "__main__":
    main()
