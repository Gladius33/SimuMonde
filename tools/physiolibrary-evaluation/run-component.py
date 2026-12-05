#!/usr/bin/env python3
"""Run the pinned optional Windkessel FMU with a trusted local OMSimulator."""
import argparse
import csv
from hashlib import sha256
import json
from pathlib import Path, PurePosixPath
import re
import runpy
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile

trace_contract = runpy.run_path(str(Path(__file__).with_name("check-trace.py")))
MODEL = trace_contract["MODEL"]
check_trace = trace_contract["check_trace"]
EXPECTED_UNITS = dict(zip(trace_contract["SIGNALS"], ("Pa", "m3/s", "Pa", "Pa")))
MAX_FMU_BYTES = 32 * 1024**2
MAX_EXPANDED = 128 * 1024**2
MAX_MODEL_XML = 2 * 1024**2


def copy_and_inspect(source, destination, pinned_sha):
    if re.fullmatch(r"[a-f0-9]{64}", pinned_sha) is None:
        raise ValueError("invalid-trust-pin")
    with source.open("rb") as stream:
        raw = stream.read(MAX_FMU_BYTES + 1)
    if not raw or len(raw) > MAX_FMU_BYTES or sha256(raw).hexdigest() != pinned_sha:
        raise ValueError("artifact-not-trusted")
    destination.write_bytes(raw)
    with zipfile.ZipFile(destination) as fmu:
        members = fmu.infolist()
        names = {m.filename for m in members}
        if (len(members) > 1024 or len(names) != len(members)
                or sum(m.file_size for m in members) > MAX_EXPANDED
                or any(PurePosixPath(m.filename).is_absolute()
                       or ".." in PurePosixPath(m.filename).parts or "\\" in m.filename
                       or (m.external_attr >> 16) & 0o170000 == 0o120000
                       for m in members)):
            raise ValueError("unexpected-artifact-layout")
        meta = fmu.getinfo("modelDescription.xml")
        if not 0 < meta.file_size <= MAX_MODEL_XML:
            raise ValueError("invalid-model-description")
        root = ET.fromstring(fmu.read(meta))
        interface = root.find("CoSimulation")
        if root.get("fmiVersion") != "2.0" or root.get("modelName") != MODEL or interface is None:
            raise ValueError("unsupported-component")
        identifier = interface.get("modelIdentifier", "")
        if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", identifier) is None:
            raise ValueError("invalid-model-identifier")
        if f"binaries/linux64/{identifier}.so" not in names:
            raise ValueError("linux-component-binary-missing")
        variables = root.findall("ModelVariables/ScalarVariable")
        observed = {}
        for variable in variables:
            name = variable.get("name")
            if name in EXPECTED_UNITS:
                real = variable.find("Real")
                if name in observed or real is None:
                    raise ValueError("invalid-component-signals")
                observed[name] = real.get("unit")
        if observed != EXPECTED_UNITS:
            raise ValueError("unexpected-component-units")


def run_component(args):
    with tempfile.TemporaryDirectory(prefix="simumonde-fmi-") as tmp:
        work = Path(tmp)
        validated = work / "component.fmu"
        copy_and_inspect(args.fmu, validated, args.expect_sha256)
        if args.operation == "check":
            return {"scope": "simumonde-optional-component-preflight-v1", "model": MODEL,
                    "artifact_sha256": args.expect_sha256, "fmi_version": "2.0",
                    "units": EXPECTED_UNITS, "simulation_executed": False, "clinical_validation": False}
        if args.omsimulator is None or not args.omsimulator.is_absolute():
            raise ValueError("trusted-executable-required")
        runner = args.omsimulator.resolve(strict=True)
        if not runner.is_file():
            raise ValueError("trusted-executable-required")
        (work / "scratch").mkdir()
        trace = work / "trace.csv"
        with (work / "run.log").open("xb") as log:
            completed = subprocess.run(
                [str(runner), "--mode", "cs", "--stopTime", "5", "--stepSize", "0.02",
                 "--resultFile", str(trace), "--tempDir", str(work / "scratch"), str(validated)],
                cwd=work, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                timeout=60, check=False,
            )
        if completed.returncode or (work / "run.log").stat().st_size > 16 * 1024**2:
            raise ValueError("component-run-failed")
        result, _ = check_trace(trace, "fmi2-cs")
        result.update(artifact_sha256=args.expect_sha256, fmi_version="2.0",
                      simulation_executed=True, state_shared_with_other_provider=False)
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=("check", "run"))
    parser.add_argument("fmu", type=Path)
    parser.add_argument("--expect-sha256", required=True)
    parser.add_argument("--omsimulator", type=Path)
    args = parser.parse_args()
    if args.operation == "check" and args.omsimulator is not None:
        parser.exit(2, "component-probe-refused\n")
    try:
        result = run_component(args)
    except (OSError, ValueError, UnicodeError, KeyError, ET.ParseError,
            zipfile.BadZipFile, subprocess.TimeoutExpired, csv.Error):
        parser.exit(2, "component-probe-refused\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
