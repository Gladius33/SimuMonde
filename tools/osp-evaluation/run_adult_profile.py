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
from adult_projection_verify import REFERENCE_PIN, verify_native, wire as projection_wire
from pkml_paired_input_verify import scales, verify_paired, wire as paired_wire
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


def run(package, sdk, raw, *, projection=None, approved_reference=None, fixture_fractions=None):
    request = plan(raw)
    require((projection is None and approved_reference is None and fixture_fractions is None)
            or (projection in ("check", "run") and approved_reference is not None and fixture_fractions is None)
            or (projection == "compare" and approved_reference is not None and fixture_fractions is not None))
    if projection == "compare":
        fixture_fractions = scales(fixture_fractions)
    require(sys.platform == "linux" and sdk.is_absolute())
    dotnet = sdk / "dotnet"
    compiler = sdk / f"sdk/{SDK_VERSION}/Roslyn/bincore/csc.dll"
    refs = sorted((sdk / "packs/Microsoft.NETCore.App.Ref/8.0.34/ref/net8.0").glob("*.dll"))
    require(len(refs) >= 100 and digest(dotnet) == DOTNET_SHA and digest(compiler) == COMPILER_SHA)
    with tempfile.TemporaryDirectory(prefix="simumonde-pksim-adult-") as directory:
        root = Path(directory)
        local_reference = None
        if approved_reference is not None:
            local_reference = root / "known.pkml"
            with verified_file(approved_reference, 12 * 1024 * 1024, REFERENCE_PIN) as source, local_reference.open("xb") as dest:
                shutil.copyfileobj(source,dest,64 * 1024)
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
            invocation = [dotnet,harness]
            if projection == "compare":
                invocation += ["--compare-known-pkml-input", local_reference, *map(str, fixture_fractions)]
            elif local_reference is not None:
                invocation += [f"--{projection}-known-pkml-projection",local_reference]
            result = subprocess.run(invocation, input=raw, cwd=work, env=isolated,
                                    capture_output=True, timeout=30, check=False)
            require(result.returncode == 0 and not result.stderr)
            if projection == "compare":
                report = verify_paired(result.stdout, request, fixture_fractions)
            else:
                report = (verify_native(result.stdout, projection, request) if local_reference is not None
                          else verify(request, result.stdout))
            require(prior is None or prior == result.stdout)
            prior = result.stdout
        if local_reference is not None:
            require(digest(local_reference) == REFERENCE_PIN)
        return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator-archive", required=True, type=Path)
    parser.add_argument("--verified-dotnet-sdk", required=True, type=Path)
    parser.add_argument("--profile-wire", action="store_true")
    parser.add_argument("--projection", choices=("check","run","compare"))
    parser.add_argument("--fixture-inputs", nargs=2, metavar=("A", "B"),
                        help="two distinct input shares in integer permille (0–1000; numerical reference only)")
    parser.add_argument("--approved-reference", type=Path)
    parser.add_argument("--projection-wire", action="store_true")
    parser.add_argument("--paired-wire", action="store_true")
    args = parser.parse_args()
    try:
        require(not (args.profile_wire and args.projection))
        require(not args.projection_wire or args.projection == "run")
        require(not args.paired_wire or args.projection == "compare")
        profile = run(args.operator_archive, args.verified_dotnet_sdk.resolve(strict=True),
                      sys.stdin.buffer.read(MAX_INPUT + 1), projection=args.projection,
                      approved_reference=args.approved_reference, fixture_fractions=args.fixture_inputs)
        if args.profile_wire:
            sys.stdout.write(wire(profile))
        elif args.projection_wire:
            sys.stdout.write(projection_wire(profile))
        elif args.paired_wire:
            sys.stdout.write(paired_wire(profile))
        else:
            print(json.dumps({**profile,"separate_generations_byte_identical":True}, sort_keys=True))
    except (OSError, ValueError, OverflowError, TypeError, KeyError, tarfile.TarError,
            subprocess.SubprocessError):
        parser.exit(2, "pksim-fictional-adult-profile-refused\n")


if __name__ == "__main__":
    main()
