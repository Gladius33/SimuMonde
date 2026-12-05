#!/usr/bin/env python3
"""Compare a trusted local Pulse executable with one pinned vendor regression."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile

from study_inputs import MAX_BINARY, REVISION, SHA_RE, read_regular, require, snapshot_data
from upstream_sinus_archive import ARCHIVE_SHA512, compare, native_values, reference_rows

SCENARIO_SHA256 = "83a9c3380f4755d9d5f0d444ef7bf5c2d5eb2af5f461b23737f303fcddaddabb"
MANIFEST_SHA256 = "108bf3b2db3c286db762c08da2dfdc163329fe632ff398a45332763bbe40ab52"
PROFILE_SHA256 = "df99d070d06ae3b7f81e863e991499eabbe092f7c72c884146f293bf4c87eaa2"


def verify(archive, scenario, probe, probe_sha256, data):
    require(SHA_RE.fullmatch(probe_sha256), "expected externally trusted local probe SHA-256")
    raw = read_regular(scenario, 16384)
    require(hashlib.sha256(raw).hexdigest() == SCENARIO_SHA256, "scenario was not the pinned upstream protocol")
    expected = reference_rows(archive)
    program = read_regular(probe, MAX_BINARY)
    require(hashlib.sha256(program).hexdigest() == probe_sha256, "unexpected local probe digest")
    with tempfile.TemporaryDirectory(prefix="simumonde-upstream-technical-") as work:
        root = Path(work)
        staged = root/"pulse-probe"
        with staged.open("xb") as file:
            file.write(program)
        staged.chmod(0o500)
        manifest, _ = snapshot_data(data, root/"data")
        require(manifest == MANIFEST_SHA256 and hashlib.sha256(
                    read_regular(root/"data/patients/StandardMale.json",8192)).hexdigest() == PROFILE_SHA256,
                "unexpected pinned data or standard synthetic profile")
        result = subprocess.run([str(staged),"--upstream-standard-sinus-reference",str(root/"data")],
                                cwd=root,env={"PATH":os.defpath,"LC_ALL":"C","HOME":str(root),"TMPDIR":str(root)},
                                capture_output=True,timeout=240)
        require(not result.stderr and result.returncode == 0, "native verification execution failed")
        require(hashlib.sha256(read_regular(staged,MAX_BINARY)).hexdigest() == probe_sha256,
                "local measurement image changed")
        candidate = native_values(result.stdout)
    return {
        "scope": "upstream-synthetic-sinus-archive-regression-only",
        "source_revision": REVISION, "archive_sha512": ARCHIVE_SHA512,
        "scenario_sha256": SCENARIO_SHA256, "technical_manifest_sha256": MANIFEST_SHA256,
        "synthetic_patient_file_sha256": PROFILE_SHA256, "local_probe_sha256": probe_sha256,
        "native_stdout_sha256": hashlib.sha256(result.stdout).hexdigest(),
        "archive_redistributed": False, "runtime_patient_defaults_changed": False,
        **compare(expected,candidate),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("archive","scenario","probe","data"):
        parser.add_argument("--"+name,type=Path,required=True)
    parser.add_argument("--probe-sha256",required=True)
    args = parser.parse_args()
    try:
        report = verify(args.archive,args.scenario,args.probe,args.probe_sha256,args.data)
    except (OSError,ValueError,TypeError,KeyError,zipfile.BadZipFile,subprocess.SubprocessError) as error:
        parser.exit(2, f"upstream reference refused: {error}\n")
    print(json.dumps(report,sort_keys=True))
    raise SystemExit(0 if report["comparisons_within_printed_half_bin"] == report["comparisons"] else 1)


if __name__ == "__main__":
    main()
