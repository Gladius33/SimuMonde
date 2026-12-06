#!/usr/bin/env python3
"""Translate an authored fictional Topp request to its dedicated local Rust contract."""
import argparse
from decimal import Decimal
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import sys
import tempfile
from types import SimpleNamespace
import subprocess
import zipfile

LIMIT = 8192
SCHEMA = "simumonde-topp-reference-json-v1"
AUTHORED_SCHEMA = "simumonde-topp-reference-json-v2"
CLOCK = "topp-source-model-day"
DECIMAL = re.compile(r"(?:0|[1-9][0-9]{0,3})(?:\.[0-9]{1,6})?")
MODEL_SHA256 = "e86507d1dc05cbc37d5145eaaafb0ac627ba6f71d69652b3c72a9d129e15851a"
SCOPE = "fictional-metabolic-subsystem-only"
RECEIPT = "simumonde-topp-reference-json-receipt-v1"
LOCAL_RECEIPT = "simumonde-topp-local-refinement-json-receipt-v1"
HASH = re.compile(r"[a-f0-9]{64}")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(body):
    return hashlib.sha256(body).hexdigest()


def unique(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate JSON key")
        result[key] = value
    return result


def nonstandard(_):
    raise ValueError("nonfinite JSON value")


def bounded(value, low, high):
    require(type(value) is str and DECIMAL.fullmatch(value) and low <= Decimal(value) <= high,
            "state values must be bounded decimal strings")
    return value


def compile_request(raw):
    require(type(raw) is bytes and 0 < len(raw) <= LIMIT, "invalid document size")
    record = json.loads(raw.decode("utf-8"), object_pairs_hook=unique, parse_constant=nonstandard)
    require(type(record) is dict and record.get("schema") in (SCHEMA, AUTHORED_SCHEMA),
            "unsupported structured reference version")
    authored = record["schema"] == AUTHORED_SCHEMA
    keys = {"schema", "clock", "synthetic_initial", "sensitivity_factor", "compare_after", "sample_model_day"}
    if authored:
        keys.update(("production_ratio", "response_ratio"))
    require(set(record) == keys, "unexpected request fields")
    require(record["clock"] == CLOCK, "expected the dedicated source-day contract")
    state = record["synthetic_initial"]
    require(type(state) is dict and set(state) == {"glucose_mg_dl", "insulin_uu_ml", "beta_cell_mass_mg"},
            "expected three synthetic subsystem values")
    g = bounded(state["glucose_mg_dl"], 1, 1000)
    i = bounded(state["insulin_uu_ml"], 0, 100)
    b = bounded(state["beta_cell_mass_mg"], 1, 1000)
    si = bounded(record["sensitivity_factor"], Decimal(".1"), 1)
    grid = record["sample_model_day"]
    cut = record["compare_after"]
    require(type(grid) is list and 3 <= len(grid) <= 16 and
            all(type(t) is int and 0 <= t <= 365 for t in grid) and grid[0] == 0 and
            all(a < b for a, b in zip(grid, grid[1:])) and type(cut) is int and cut in grid[1:-1],
            "event must follow a noninitial, nonfinal source-day sample")
    wire = "simumonde-topp-reference-v2" if authored else "simumonde-topp-reference-v1"
    lines = [wire, f"clock\t{CLOCK}", f"synthetic-initial\t{g}\t{i}\t{b}",
             f"sensitivity-factor\t{si}", f"compare-after\t{cut}"]
    if authored:
        prod = bounded(record["production_ratio"], Decimal(".6"), Decimal("1.2"))
        response = bounded(record["response_ratio"], Decimal(".7"), Decimal("1.8"))
        lines.extend((f"production-ratio\t{prod}", f"response-ratio\t{response}"))
    lines.extend(f"sample-model-day\t{day}" for day in grid)
    return ("\n".join(lines) + "\n").encode("ascii")


def document(path, expected=None):
    require(path.is_file(), "expected a local JSON file")
    with path.open("rb") as source:
        raw = source.read(LIMIT + 1)
    if expected is not None:
        require(HASH.fullmatch(expected) and sha(raw) == expected, "document does not match the trusted digest")
    return raw, compile_request(raw)


def route_module():
    path = Path(__file__).with_name("run-local-study-kit.py")
    spec = importlib.util.spec_from_file_location("_p01_topp_private_router", path)
    code = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    return code


def check_arguments(args):
    has_kit = [args.kit is not None, args.kit_sha256 is not None, args.expect_revision is not None]
    native = [getattr(args, key) is not None for key in ("wheel", "wheel_sha256", "model", "model_sha256")]
    if args.action == "compile":
        require(not any(has_kit + native), "compile takes no kit or native setup")
    elif args.action == "describe":
        require(all(has_kit) and args.document is None and args.document_sha256 is None and not any(native),
                "describe needs only the trusted kit and revision")
    else:
        require(all(has_kit) and args.document_sha256 is not None,
                "check or run requires exact kit, revision, and document digests")
        if args.action in ("check", "solve"):
            require(not any(native), "offline modes do not accept native setup")
        else:
            require(all(native) and args.model_sha256 == MODEL_SHA256, "run needs both trusted native inputs")


def install_scope(router, args, root):
    kit = router.KIT
    install = router.INSTALL
    manifest, blobs = kit.check_kit(args.kit, args.kit_sha256, args.expect_revision, with_router=True)
    kit_runtime_sha = manifest["members"][kit.ARCHIVE]["sha256"]
    extracted = root / "kit"
    kit.extract_fresh(extracted, blobs)
    runtime_manifest, files = install.VERIFY.verified_archive(
        extracted / kit.ARCHIVE, kit_runtime_sha, args.expect_revision, install.VERIFY.host_libc())
    installed = root / "installed"
    install.FORMAT.write_members(installed, files, install.PACKAGE.PROGRAM)
    return manifest, kit_runtime_sha, runtime_manifest, extracted, installed / install.PACKAGE.PROGRAM


def read_declaration(output):
    require(type(output) is bytes and 0 < len(output) <= 4096 and output.isascii() and output.endswith(b"\n"),
            "invalid installed declaration framing")
    h1, a1, a2, *tail = output.decode("ascii")[:-1].split("\n")
    require(h1.split("\t") == ["simumonde-topp-reference-declaration-v1", SCOPE, CLOCK, "provider-not-inspected"],
            "unexpected installed declaration")
    expected = [("glucose_mg_dl", "mg-per-dl"), ("insulin_uu_ml", "uu-per-ml"),
                ("beta_cell_mass_mg", "mg"), ("sensitivity_factor", "dimensionless"),
                ("production_ratio", "dimensionless"), ("response_ratio", "dimensionless")]
    require(len(tail) == len(expected) + 4
            and a1.split("\t") == ["request", "simumonde-topp-reference-v1", "legacy-default-alternatives"]
            and a2.split("\t") == ["request", "simumonde-topp-reference-v2", "authored-alternatives"],
            "unexpected installed declaration versions")
    fields = {}
    for i, ((name, unit), line) in enumerate(zip(expected, tail[:6], strict=True)):
        kind, field, units, low, high, variant = line.split("\t")
        require((kind,field,units,variant) == ("input",name,unit,"v1-v2" if i < 4 else "v2-only")
                and DECIMAL.fullmatch(low) and DECIMAL.fullmatch(high) and Decimal(low) < Decimal(high),
                "invalid installed field bounds")
        fields[name] = {"unit":unit, "minimum":low, "maximum":high, "supported_versions":variant}
    grid, defaults, boundary, scope = [x.split("\t") for x in tail[6:]]
    require(len(grid) == 5 and grid[0] == "sample-grid" and grid[-1] == "starts-zero-increasing"
            and all(re.fullmatch(r"[1-9][0-9]{0,2}", x) for x in grid[1:4])
            and 2 < int(grid[1]) <= int(grid[2]) <= 64 and int(grid[3]) <= 365
            and len(defaults) == 3 and defaults[0] == "legacy-defaults"
            and boundary == ["boundary","interior-committed-sample","apply-after-observation"]
            and scope == ["scope","non-clinical","no-patient-profiles","no-treatment-doses"],
            "invalid installed grid or scope")
    for value, key in zip(defaults[1:], ("production_ratio","response_ratio"), strict=True):
        bounded(value,Decimal(fields[key]["minimum"]),Decimal(fields[key]["maximum"]))
    return {"versions":[SCHEMA, AUTHORED_SCHEMA], "fields":fields,
            "sample_grid":{"minimum_samples":int(grid[1]),"maximum_samples":int(grid[2]),"maximum_source_day":int(grid[3]),
                           "starts_at_zero":True,"strictly_increasing":True},
            "legacy_defaults":{"production_ratio":defaults[1],"response_ratio":defaults[2]},
            "boundary":"interior-committed-sample-change-after-observation"}


def describe(args):
    router = route_module()
    with tempfile.TemporaryDirectory(prefix="simumonde-topp-declaration-") as directory:
        root = Path(directory)
        manifest, kit_runtime_sha, runtime_manifest, _, binary = install_scope(router, args, root)
        output = router.invoke(binary, ["topp-reference-describe"], None, root)
        return router.KIT.canonical({"schema":"simumonde-topp-json-declaration-receipt-v1",
            "scope":SCOPE,"clock":CLOCK,"revision":manifest["revision"],"kit_sha256":args.kit_sha256,
            "runtime_sha256":kit_runtime_sha,"binary_sha256":runtime_manifest["executable_sha256"],
            "declaration_sha256":sha(output),"declaration":read_declaration(output),
            "provider_availability":"unknown","native_executed":False,"clinical_validation":False,
            "delivery_authorized":False})


def dispatch(args, raw, request):
    router = route_module()
    kit = router.KIT
    with tempfile.TemporaryDirectory(prefix="simumonde-topp-verified-json-") as directory:
        root = Path(directory)
        manifest, kit_runtime_sha, runtime_manifest, extracted, binary = install_scope(router, args, root)
        preflight = router.invoke(binary, ["topp-reference-check-stdin"], request, root)
        prefix = f"simumonde-topp-reference-preflight-v1\t{SCOPE}\t{CLOCK}\tnot-executed\t".encode("ascii")
        expected_preflight = request.decode("ascii").splitlines()
        cut = expected_preflight[4].split("\t")[1]
        size = sum(line.startswith("sample-model-day\t") for line in expected_preflight)
        require(preflight == prefix + f"{cut}\t{size}\n".encode("ascii"),
                "verified Rust program reported a different source-day contract")
        output = preflight
        identity = None
        if args.action == "solve":
            output = router.invoke(binary, ["topp-reference-solve-stdin"], request, root)
            local_header = f"simumonde-topp-local-refinement-v1\t{SCOPE}\t{CLOCK}\t{cut}\tno-native-provider\n".encode("ascii")
            require(output.startswith(local_header) and output.endswith(f"complete\t{3 * size}\n".encode("ascii")),
                    "verified Rust program did not return the checked local trace")
        if args.action == "run":
            # Validate the external model before staging the native wheel.
            data = kit.read_regular(args.model, 128 * 1024)
            require(sha(data) == args.model_sha256, "external model does not match the trusted digest")
            staged = root / "trusted-model.xml"
            with staged.open("xb") as file:
                file.write(data)
            selection = SimpleNamespace(provider_runtime=args.wheel, provider_runtime_sha256=args.wheel_sha256,
                                        provider_data=None, provider_data_sha256=None, biogears_libdir=None)
            paths, identity = router.runtime_args("roadrunner-2.11.0", selection, extracted, root)
            worker = extracted / "tools/roadrunner-evaluation/worker_topp_stdio.py"
            require(worker.is_file(), "verified kit does not contain the dedicated worker")
            output = router.invoke(binary, ["topp-reference-run-stdin", paths[0], worker,
                                             paths[2], paths[3], staged], request, root)
            header = f"simumonde-topp-reference-result-v1\t{SCOPE}\t{CLOCK}\t{cut}\n".encode("ascii")
            require(output.startswith(header) and output.endswith(f"complete\t{3 * size}\n".encode("ascii")),
                    "verified Rust program did not return the checked native trace")
            identity["model_sha256"] = args.model_sha256
            identity["worker_sha256"] = sha(worker.read_bytes())
        return kit.canonical({"schema": LOCAL_RECEIPT if args.action == "solve" else RECEIPT,
                              "scope": SCOPE, "clock": CLOCK,
                              "action": args.action, "revision": manifest["revision"],
                              "kit_sha256": args.kit_sha256, "runtime_sha256": kit_runtime_sha,
                              "binary_sha256": runtime_manifest["executable_sha256"],
                              "document_sha256": sha(raw), "compiled_request_sha256": sha(request),
                              "output_sha256": sha(output), "rendered_output": output.decode("ascii"),
                              "native_executed": args.action == "run", "provider_identity": identity,
                              "includes_vendor_assets": False, "state_coupling": False,
                              "clinical_validation": False, "delivery_authorized": False})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("compile", "check", "run", "describe", "solve"))
    parser.add_argument("document", type=Path, nargs="?")
    parser.add_argument("--document-sha256")
    for option in ("kit", "wheel", "model"):
        parser.add_argument("--" + option, type=Path)
    for option in ("kit-sha256", "expect-revision", "wheel-sha256", "model-sha256"):
        parser.add_argument("--" + option)
    args = parser.parse_args()
    try:
        check_arguments(args)
        if args.action == "describe":
            output = describe(args)
        else:
            require(args.document is not None, "expected one local JSON document")
            raw, request = document(args.document, args.document_sha256)
            output = request if args.action == "compile" else dispatch(args, raw, request)
    except (OSError, ValueError, TypeError, KeyError, RecursionError, subprocess.SubprocessError, zipfile.BadZipFile) as error:
        parser.exit(2, f"Topp JSON refused: {error}\n")
    sys.stdout.buffer.write(output)


if __name__ == "__main__":
    main()
