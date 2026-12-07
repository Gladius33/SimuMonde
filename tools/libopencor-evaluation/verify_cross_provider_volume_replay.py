#!/usr/bin/env python3
"""Verify a pinned two-provider volume receipt without inferring any clinical result."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

from verify_cellml_feedforward_receipt import PIN, pinned_file, require

FILES = {"binary": 8 * 1024 * 1024, "request": 2048, "result": 36 * 1024}
AUDIT = "simumonde-pulse-cellml-volume-transfer-audit-v1"
AUDIT_OK = ("simumonde-pulse-cellml-volume-transfer-audit-result-v1\t"
            "structure-and-arithmetic-only\tno-native-execution-no-authentication")


def stage_file(root, name, data, mode=0o600):
    out = root / name
    # The caller selects a fresh private destination and never a source path.
    require(out.parent == root and name not in {".", ".."}, "unexpected staged filename")
    with out.open("xb") as stream:
        out.chmod(mode)
        stream.write(data)
    return out


def invoke(binary, args, data, root, limit, seconds):
    env = {"HOME": str(root), "LC_ALL": "C", "PATH": ""}
    if os.name == "nt" and "SystemRoot" in os.environ:
        env["SystemRoot"] = os.environ["SystemRoot"]
    with tempfile.TemporaryFile(dir=root) as stdout, tempfile.TemporaryFile(dir=root) as stderr:
        p = subprocess.run([binary, *args], input=data, cwd=root, env=env, stdout=stdout, stderr=stderr,
                           timeout=seconds, check=False)
        stdout.seek(0)
        data = stdout.read(limit + 1)
        stderr.seek(0)
        require(p.returncode == 0 and not stderr.read(1) and 0 < len(data) <= limit,
                "pinned runner refused or returned an unbounded result")
    require(data.endswith(b"\n"), "invalid audit or native framing")
    return data


def pinned_inputs(args):
    target = args.target_bundle_sha256
    require(PIN.fullmatch(target) is not None, "invalid target-bundle pin")
    return {name: pinned_file(getattr(args, name), getattr(args, name + "_sha256"), limit)
            for name, limit in FILES.items()}


def audit_summary(report, target):
    lines = report.decode("ascii").splitlines()
    require(len(lines) == 3 and lines[0] == AUDIT_OK, "invalid portable audit result")
    source = re.fullmatch(r"source\tpulse-4\.4\.0\t5e29e5b\t([1-9][0-9]{0,3})\ttidal-volume\tmL\t([0-9]{1,4}\.[0-9]{9})",
                          lines[1], re.ASCII)
    result = re.fullmatch(r"target\t([a-f0-9]{64})\t(0|[1-9][0-9]{0,6})\tmicrolitres\t([1-9][0-9]?)",
                          lines[2], re.ASCII)
    require(source is not None and result is not None and result[1] == target,
            "audit returned different source or bundle")
    point, volume, samples = int(source[1]), int(result[2]), int(result[3])
    require(point <= 4000 and volume <= 2_000_000 and 2 <= samples <= 65,
            "audit summary outside bounded experiment")
    return {"handoff_ms": point, "target_microlitres": volume, "target_samples": samples}


def audit_result(args, executable, selected, root):
    p = (f"{AUDIT}\ntarget-bundle-sha256\t{args.target_bundle_sha256}\nrequest-begin\n").encode("ascii")
    raw = invoke(executable, ["cross-provider-volume-audit-stdin"],
                 p + selected["request"] + b"result-begin\n" + selected["result"], root, 4096, 12)
    return audit_summary(raw, args.target_bundle_sha256)


def check(args):
    selected = pinned_inputs(args)
    with tempfile.TemporaryDirectory(prefix="simumonde-pulse-cellml-audit-") as directory:
        root = Path(directory)
        tool = stage_file(root, "auditor.exe" if os.name == "nt" else "auditor", selected["binary"], 0o700)
        audit = audit_result(args, tool, selected, root)
    return {"schema": "simumonde-two-provider-volume-pinned-audit-v1",
            "host_sha256": args.binary_sha256, "request_sha256": args.request_sha256,
            "result_sha256": args.result_sha256, "target_bundle_sha256": args.target_bundle_sha256,
            "native_executed": False, "result_authenticated": False, "clinical_validation": False, **audit}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in FILES:
        parser.add_argument("--"+name, type=Path, required=True)
        parser.add_argument("--"+name+"-sha256", required=True)
    parser.add_argument("--target-bundle-sha256", required=True)
    try:
        record = check(parser.parse_args())
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(2, f"two-provider receipt refused: {error}\n")
    print(json.dumps(record, sort_keys=True))


if __name__ == "__main__":
    main()
