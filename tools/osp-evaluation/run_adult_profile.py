#!/usr/bin/env python3
"""Run the optional local PK-Sim fictional adult generator from two pinned inputs."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile

from adult_profile_verify import DATABASE_PIN, MAX_INPUT, plan, require, verify, wire
from private_osp_runtime import PACKAGE_LIMIT, PACKAGE_SHA256, verified_file
from run_pkml_reference import COMPILER_SHA, CONFIG, DOTNET_SHA, SDK_VERSION, attempt, digest, stage_managed

DATABASE_MEMBER = "ospsuite/inst/lib/PKSimDB.sqlite"
DATABASE_BYTES = 30658560
PKSIM_R_SHA = "06b8e83662e6782eecbe5b166780d4a8ae462de50f2e3c69d74d06bb38c98bb3"


def stage_database(package, lib):
    dest = lib / "PKSimDB.sqlite"
    with verified_file(package, PACKAGE_LIMIT, PACKAGE_SHA256) as stream:
        with tarfile.open(fileobj=stream, mode="r:gz") as payload:
            matches = [item for item in payload if item.name == DATABASE_MEMBER]
            require(len(matches) == 1 and matches[0].isfile() and matches[0].size == DATABASE_BYTES)
            with payload.extractfile(matches[0]) as source, dest.open("xb") as target:
                shutil.copyfileobj(source, target, 64 * 1024)
    require(dest.stat().st_size == DATABASE_BYTES and digest(dest) == DATABASE_PIN)
    require(digest(lib / "PKSim.R.dll") == PKSIM_R_SHA)


def run(package, sdk, raw):
    request = plan(raw)
    require(sys.platform == "linux" and sdk.is_absolute())
    dotnet = sdk / "dotnet"
    compiler = sdk / f"sdk/{SDK_VERSION}/Roslyn/bincore/csc.dll"
    refs = sorted((sdk / "packs/Microsoft.NETCore.App.Ref/8.0.34/ref/net8.0").glob("*.dll"))
    require(len(refs) >= 100 and digest(dotnet) == DOTNET_SHA and digest(compiler) == COMPILER_SHA)
    with tempfile.TemporaryDirectory(prefix="simumonde-pksim-adult-") as directory:
        root = Path(directory)
        lib = root / "lib"
        lib.mkdir(mode=0o700)
        stage_managed(package, lib)
        stage_database(package, lib)
        harness = lib / "AdultProfile.dll"
        source = Path(__file__).with_name("adult_profile_worker.cs").resolve(strict=True)
        (lib / "AdultProfile.runtimeconfig.json").write_text(json.dumps(CONFIG), encoding="utf-8")
        env = {
            "PATH": "/no-programs-allowed", "LC_ALL": "C", "DOTNET_ROOT": str(sdk),
            "DOTNET_CLI_HOME": str(root), "DOTNET_CLI_TELEMETRY_OPTOUT": "1",
            "DOTNET_NOLOGO": "1", "LD_LIBRARY_PATH": str(lib), "TZ": "UTC", "HOME": str(root),
        }
        attempt([dotnet, compiler, "-nologo", "-deterministic", "-target:exe", "-noconfig",
                 "-nostdlib", f"-out:{harness}", *[f"-r:{x}" for x in refs],
                 *[f"-r:{lib / x}" for x in ("OSPSuite.R.dll","OSPSuite.Core.dll","OSPSuite.Utility.dll","PKSim.R.dll","PKSim.Core.dll")],
                 source], env, root)
        prior = None
        for seq in range(2):
            work = root / str(seq)
            work.mkdir(mode=0o700)
            isolated = {**env, "HOME": str(work), "XDG_CONFIG_HOME": str(work / "config"),
                        "XDG_DATA_HOME": str(work / "share"), "XDG_CACHE_HOME": str(work / "cache"),
                        "DOTNET_CLI_HOME": str(work)}
            result = subprocess.run([dotnet,harness], input=raw, cwd=work, env=isolated,
                                    capture_output=True, timeout=30, check=False)
            require(result.returncode == 0 and not result.stderr)
            report = verify(request, result.stdout)
            require(prior is None or prior == result.stdout)
            prior = result.stdout
        return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator-archive", required=True, type=Path)
    parser.add_argument("--verified-dotnet-sdk", required=True, type=Path)
    parser.add_argument("--profile-wire", action="store_true")
    args = parser.parse_args()
    try:
        profile = run(args.operator_archive, args.verified_dotnet_sdk.resolve(strict=True),
                      sys.stdin.buffer.read(MAX_INPUT + 1))
        if args.profile_wire:
            sys.stdout.write(wire(profile))
        else:
            print(json.dumps({**profile,"separate_generations_byte_identical":True}, sort_keys=True))
    except (OSError, ValueError, OverflowError, TypeError, KeyError, tarfile.TarError,
            subprocess.SubprocessError):
        parser.exit(2, "pksim-fictional-adult-profile-refused\n")


if __name__ == "__main__":
    main()
