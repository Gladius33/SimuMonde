#!/usr/bin/env python3
"""Explicitly rehearse both members of a trusted neutral core pair in scratch."""
import argparse
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
REHEARSAL_FILES = ("rehearse-portable-core-candidate.py", "install-native-headless.py")


def rehearse(directory, revision, target, receipt_pin):
    recipient = runpy.run_path(str(HERE / "verify-portable-core-candidate.py"))
    require = recipient["require"]
    require(all((HERE / name).is_file() for name in REHEARSAL_FILES),
            "trusted rehearsal helpers are incomplete")
    verified = recipient["verify"](directory, revision, target, receipt_pin)
    bundle = runpy.run_path(str(HERE / "verify-native-core-scenario-bundle.py"))
    bundle["native_target"](target)
    installer = runpy.run_path(str(HERE / "install-native-core-scenario.py"))
    sdk = runpy.run_path(str(HERE / "package-native-core-sdk.py"))
    runtime = directory / f"simumonde-native-core-scenario-{target}.tar"
    sdk_names = [p for p in directory.iterdir() if recipient["SDK_NAME"].fullmatch(p.name)]
    require(len(sdk_names) == 1, "verified SDK location changed")
    # Each execution helper checks its own archive pin again before use.
    source = sdk["verify_received"](revision, sdk_names[0], verified["sdk_sha256"])
    require(source["offline"]["host"] == target, "SDK was not built for the candidate target")
    with tempfile.TemporaryDirectory(prefix="simumonde-neutral-pair-") as tmp:
        installed = installer["install"](
            runtime, Path(tmp) / "runtime", target, verified["runtime_sha256"], True,
        )
    smoke = installed["smoke"]
    clock = source["offline"]["clock_receiver"]
    require(smoke["tick"] == clock["ticks"][0] and smoke["debt_ms"] == clock["debt_ms"][0]
            and smoke["replayed_without_write"] and clock["retry_read_only"],
            "runtime and SDK disagree on the initial 125 ms and checkpoint replay")
    return {
        "status": "locally_rehearsed_trusted_core_pair",
        "revision": revision, "target": target, "receipt_sha256": receipt_pin,
        "runtime_sha256": verified["runtime_sha256"], "sdk_sha256": verified["sdk_sha256"],
        "runtime_smoke": smoke, "sdk_offline": source["offline"],
        "interchangeability_tested": False, "publication_authorized": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--expect-target", required=True)
    parser.add_argument("--receipt-sha256", required=True)
    args = parser.parse_args()
    try:
        result = rehearse(args.directory, args.expect_revision, args.expect_target, args.receipt_sha256)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, tarfile.TarError,
            subprocess.SubprocessError) as error:
        print(f"candidate rehearsal refused: {error}", file=sys.stderr)
        return 2
    print(json.dumps(result, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
