#!/usr/bin/env python3
"""Verify fictional native studies using only an extracted, trusted kit."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

MODELS = {
    "multiphysiology-fixed-preset": (
        "cardio-renal-preset-v1",
        (("pulmonary-coefficient", "0.21"), ("left-renal-coefficient", "0.23"),
         ("right-renal-coefficient", "0.19"), ("onset-ms", "2000"), ("withdrawal-ms", "23000"),
         ("exercise-level", "0.16"), ("virtual-preset-ms", "4500"),
         ("observe", "native-glomerular-net-path-flow"), ("observe", "cardiac-output")),
        (0, 2000, 4500, 15000, 23000, 27000, 43000, 76000),
        b"fixed-model-only-no-care-settings",
        b"claims-treatment",
    ),
    "multiphysiology-projected": (
        "cardio-renal-pulmonary-v1",
        (("pulmonary-coefficient", "0.21"), ("left-renal-coefficient", "0.23"),
         ("right-renal-coefficient", "0.19"), ("onset-ms", "2000"), ("withdrawal-ms", "23000"),
         ("exercise-level", "0.16"), ("observe", "native-glomerular-net-path-flow"), ("observe", "cardiac-output")),
        (0, 2000, 4500, 15000, 23000, 27000, 43000, 76000),
        b"native-signed-path-and-average-diagnostics-not-observed-kidney-function",
        b"clinically-confirmed-kidney-function",
    ),
    "process-audit": (
        "fibrosis-process-restore-audit-v1",
        (("initial-fibrosis", "0.3"), ("support-ms", "1000"), ("checkpoint-ms", "10000")),
        (0, 1000, 10000, 20000, 30000),
        b"no-tolerance-or-equivalence-assumed",
        b"exact-and-portable",
    ),
    "rhythm-transition": (
        "sinus-rhythm-transition-v1", (("onset-ms", "30000"), ("reset-ms", "150000")),
        (0, 30000, 120000, 150000, 160000, 240000, 390000),
        b"no-ecg-or-treatment",
        b"claims-treatment",
    ),
    "four-arm-factorial": (
        "simumonde-fictional-native-factorial-v1",
        (("1000", "exercise-level", "0.23"), ("4000", "fixed-virtual-support", "-")),
        (0, 1000, 2500, 4000, 5000, 10000, 30000, 60000, 90000),
        b"matched-model-contrast-not-clinical-effect",
        b"claims-treatment",
    ),
    "authored-timeline": (
        None,
        (("1000", "exercise-level", "0.23"), ("20000", "shunt-model-coefficient", "0.2"),
         ("30000", "fixed-virtual-support", "-"), ("50000", "exercise-level", "0"),
         ("60000", "shunt-model-coefficient", "0")),
        (0, 1000, 10000, 20000, 30000, 50000, 60000, 90000),
        b"mixed-program-not-isolated-effect",
        b"claims-treatment",
    ),
}


def request_document(model, fields, grid):
    profile = "profile\tfemale\t43\t1.68\t65"
    if model is None or model == "simumonde-fictional-native-factorial-v1":
        top = (model or "simumonde-fictional-native-timeline-v1", profile, "initial-fibrosis\t0.3")
        body = tuple("\t".join(("command",*command)) for command in fields)
    else:
        top = ("simumonde-fictional-experiment-v1", profile, f"model\t{model}")
        body = tuple(f"observe\t{v}" if k == "observe" else f"parameter\t{k}\t{v}" for k,v in fields)
    return ("\n".join((*top,*body,*(f"sample-ms\t{offset}" for offset in grid),""))).encode()


def need(condition, reason):
    if not condition:
        raise ValueError(reason)


def json_command(*args, expected=0, work):
    result = subprocess.run([sys.executable, "-B", *map(str, args)], cwd=work, capture_output=True, timeout=600)
    need(result.returncode == expected, f"{Path(args[0]).name} rejected the expected path: {result.stderr[:240]!r}")
    return json.loads(result.stdout) if expected == 0 else None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("kit", "probe", "data"):
        parser.add_argument(name, type=Path)
    for name in ("kit-sha", "runtime-sha", "probe-sha", "manifest-sha", "revision"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--study", action="append", choices=tuple(MODELS), help="test only these acceptance cases")
    arg = parser.parse_args()
    kit, probe, data = (p.resolve(strict=True) for p in (arg.kit, arg.probe, arg.data))
    extractor = Path(__file__).resolve().parents[2] / "scripts" / "p01-offline-kit.py"
    with TemporaryDirectory(prefix="simumonde-offline-accept-") as directory:
        work = Path(directory)
        extracted, installed = work / "kit", work / "installed"
        json_command(extractor, "extract", kit, "--kit-sha256", arg.kit_sha, "--expect-revision", arg.revision,
                     "--output-dir", extracted, work=work)
        installer = extracted / "scripts/install-p01-api-runtime.py"
        study = extracted / "tools/pulse-evaluation/p01-study.py"
        common = ("--install-dir", installed, "--expect-revision", arg.revision, "--expect-sha256", arg.runtime_sha)
        archive = extracted / "simumonde-p01-local-api-linux-x86_64-gnu.tar"
        install = json_command(installer, "install", archive, *common, work=work)
        need(install["installed"] and not install["executed"], "unexpected native install")
        cases = {}
        for label, (model, fields, grid, marker, tampered) in MODELS.items():
            if arg.study and label not in arg.study:
                continue
            request, receipt, bad = (work / f"{label}.{ext}" for ext in ("tsv", "json", "bad.json"))
            request.write_bytes(request_document(model,fields,grid))
            native = ("--probe", probe, "--native-root", data, "--probe-sha256", arg.probe_sha,
                      "--manifest-sha256", arg.manifest_sha, "--receipt", receipt)
            captured = json_command(installer, "study-capture", "--request", request, *native, *common, work=work)
            verified = json_command(study, "verify", receipt, work=work)
            replayed = json_command(installer, "study-recompute", *native, *common, work=work)
            need(captured["study_status"] == "captured" and verified["status"] == "receipt-integrity-only"
                 and replayed["study_status"] == "exact-recomputation"
                 and captured["result_sha256"] == verified["result_sha256"] == replayed["result_sha256"]
                 and not replayed["checkpoint_equivalence_claimed"] and not replayed["clinical_validation"],
                 "study provenance or evidence status mismatch")
            report = json.loads(receipt.read_bytes())
            altered = base64.b64decode(report["result_base64"], validate=True)
            need(altered.count(marker) == 1, "expected scope marker is missing")
            altered = altered.replace(marker, tampered)
            report["result_base64"] = base64.b64encode(altered).decode()
            report["result_sha256"] = hashlib.sha256(altered).hexdigest()
            bad.write_text(json.dumps(report, sort_keys=True, separators=(",", ":")) + "\n", encoding="ascii")
            json_command(study, "verify", bad, expected=2, work=work)
            cases[label] = {"result_sha256": replayed["result_sha256"], "verified_and_recomputed": True,
                            "scope_change_refused_even_with_new_digest": True}
    print(json.dumps({"scope": "private-offline-fictional-p01-acceptance", "revision": arg.revision, "cases": cases,
                      "vendor_assets_in_kit": False, "native_state_distributed": False,
                      "checkpoint_equivalence_claimed": False, "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
