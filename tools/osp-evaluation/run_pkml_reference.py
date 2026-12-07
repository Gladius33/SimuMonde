#!/usr/bin/env python3
"""Private numerical acceptance of a single upstream PKML; no downloads."""
import argparse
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

import xml.etree.ElementTree as ET
from private_osp_runtime import PACKAGE_LIMIT, PACKAGE_SHA256, verified_file


MODEL_SHA = "9c2d589dfd85b0f7b07282926d2a594456f0323163c5aee50229778c54378567"
DOTNET_SHA = "c74333747814ad5fdf5fe643393922001ff2e9019b53e8c075115ee26c9afef2"
COMPILER_SHA = "1b1253cf4fb6ba61db478c9aee3711d8941daec264e57243fae76f5e0465f293"
SDK_VERSION = "8.0.428"
MANAGED_LIMIT = 128 * 1024 * 1024
NAME = re.compile(r"[A-Za-z0-9._-]+\.(?:dll|so|json|xml)\Z")
REQUIRED = {
    "OSPSuite.R.dll", "OSPSuite.Core.dll", "OSPSuite.Utility.dll",
    "OSPSuite.Dimensions.xml", "OSPSuite.PKParameters.xml",
    "libOSPSuite.SimModelNative.so", "libOSPSuite.SimModelSolver_CVODES.so",
    "libOSPSuite.FuncParserNative.so",
}
CONFIG = {"runtimeOptions": {
    "tfm": "net8.0",
    "framework": {"name": "Microsoft.NETCore.App", "version": "8.0.34"},
    "rollForward": "Disable",
    "configProperties": {"System.Runtime.Serialization.EnableUnsafeBinaryFormatterSerialization": False},
}}


def require(flag):
    if not flag:
        raise ValueError("unexpected managed reference inputs or result")


def stage_managed(package, dest):
    prefix = "ospsuite/inst/lib/"
    count, size, names = 0, 0, set()
    with verified_file(package, PACKAGE_LIMIT, PACKAGE_SHA256) as stream:
        with tarfile.open(fileobj=stream, mode="r:gz") as payload:
            for item in payload:
                if not item.name.startswith(prefix):
                    continue
                name = item.name[len(prefix):]
                if not NAME.fullmatch(name):
                    continue
                count += 1
                size += item.size
                require(item.isfile() and name not in names and 0 < item.size <= 35 * 1024 * 1024)
                require(count <= 200 and size <= MANAGED_LIMIT)
                with payload.extractfile(item) as source, (dest / name).open("xb") as target:
                    shutil.copyfileobj(source, target, 64 * 1024)
                require((dest / name).stat().st_size == item.size)
                names.add(name)
    require(REQUIRED <= names)
    return count


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def attempt(args, env, work, deadline=35):
    p = subprocess.run(args, cwd=work, env=env, stdin=subprocess.DEVNULL,
                       capture_output=True, timeout=deadline, check=False)
    require(p.returncode == 0 and not p.stderr and len(p.stdout) < 65536)
    return p.stdout


def run(package, model, sdk):
    dotnet = sdk / "dotnet"
    compiler = sdk / f"sdk/{SDK_VERSION}/Roslyn/bincore/csc.dll"
    refs = sorted((sdk / "packs/Microsoft.NETCore.App.Ref/8.0.34/ref/net8.0").glob("*.dll"))
    require(len(refs) >= 100 and sdk.is_absolute())
    require(digest(dotnet) == DOTNET_SHA and digest(compiler) == COMPILER_SHA)
    with tempfile.TemporaryDirectory(prefix="simumonde-known-pkml-") as work_name:
        work = Path(work_name)
        model_copy = work / "pinned.pkml"
        with verified_file(model, 12 * 1024 * 1024, MODEL_SHA) as source, model_copy.open("xb") as dest:
            shutil.copyfileobj(source, dest, 64 * 1024)
        lib = work / "lib"
        lib.mkdir(mode=0o700)
        files = stage_managed(package, lib)
        bridge = work / "PkmlReference.dll"
        source = Path(__file__).with_name("pkml_reference_worker.cs").resolve(strict=True)
        (work / "PkmlReference.runtimeconfig.json").write_text(json.dumps(CONFIG), encoding="utf-8")
        env = {
            "PATH": "/no-programs-allowed", "LC_ALL": "C", "DOTNET_ROOT": str(sdk),
            "DOTNET_CLI_HOME": str(work), "DOTNET_CLI_TELEMETRY_OPTOUT": "1",
            "DOTNET_NOLOGO": "1", "LD_LIBRARY_PATH": str(lib),
        }
        attempt([dotnet, compiler, "-nologo", "-deterministic", "-target:exe", "-noconfig",
                 "-nostdlib", f"-out:{bridge}", *[f"-r:{x}" for x in refs],
                 *[f"-r:{lib / x}" for x in ("OSPSuite.R.dll", "OSPSuite.Core.dll", "OSPSuite.Utility.dll")],
                 source], env, work)
        reports = []
        reference_bytes = None
        for seq in range(2):
            sandbox = work / str(seq)
            sandbox.mkdir(mode=0o700)
            require(not attempt([dotnet, bridge, lib, model_copy, sandbox], env, sandbox))
            managed = sandbox / "managed.json"
            translated = sandbox / "translated.xml"
            verifier = (
                "import json,sys; from pathlib import Path; sys.path.insert(0,sys.argv[1]); "
                "from pkml_reference_verify import verify; "
                "print(json.dumps(verify(*map(Path,sys.argv[2:])),sort_keys=True))"
            )
            result = attempt([sys.executable, "-I", "-B", "-c", verifier, str(source.parent),
                              str(lib), str(translated), str(managed)], env, sandbox)
            reports.append(json.loads(result))
            current = (digest(managed), digest(translated))
            if reference_bytes is None:
                reference_bytes = current
            else:
                require(reference_bytes == current)
        require(reports[0] == reports[1])
        return {"schema": "simumonde-osp-known-pkml-reference-v1", **reports[0],
                "native_repeat_byte_identical": True, "managed_runtime_members": files,
                "numeric_scope": "fixed-published-model-internal-consistency-only",
                "archive_sha256": PACKAGE_SHA256, "model_sha256": MODEL_SHA,
                "manifest_records": {"managed": reference_bytes[0], "translated": reference_bytes[1]},
                "clinical_validation": False, "third_party_assets_distributed": False, "release_authorized": False}


def wire(report):
    """Fixed schema for the local Rust caller, without raw trajectories."""
    require(report["native_repeat_byte_identical"] and not report["native_solver_reduced_tolerance"])
    require(not report["clinical_validation"] and not report["third_party_assets_distributed"])
    digest_model, digest_pkg = report["model_sha256"], report["archive_sha256"]
    manifest = report["manifest_records"]
    rows = (
        "simumonde-known-pkml-worker-proof-v1",
        f"fixture\t{digest_model}", f"runtime\t{digest_pkg}",
        f"points\t{report['physical_grid_minutes']}\t{report['observer_count']}\t{report['binary32_matches']}\tbinary32",
        f"managed\t{manifest['managed']}", f"translated\t{manifest['translated']}",
        "complete\texact-fresh-repeat\tno-tolerance-reduction\tno-clinical-inference",
    )
    return "\n".join(rows) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator-archive", required=True, type=Path)
    parser.add_argument("--operator-model", required=True, type=Path)
    parser.add_argument("--verified-dotnet-sdk", required=True, type=Path)
    parser.add_argument("--proof-wire", action="store_true")
    args = parser.parse_args()
    report = run(args.operator_archive, args.operator_model,
                 args.verified_dotnet_sdk.resolve(strict=True))
    if args.proof_wire:
        sys.stdout.write(wire(report))
    else:
        print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, OverflowError, TypeError, KeyError, tarfile.TarError,
            subprocess.SubprocessError, ET.ParseError):
        sys.stderr.write("known-pkml-numerical-reference-refused\n")
        raise SystemExit(2)
