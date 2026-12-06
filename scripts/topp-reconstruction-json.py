#!/usr/bin/env python3
"""Bind a local fictional metabolic reconstruction record to exact prior evidence."""
import argparse
from contextlib import contextmanager
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import zipfile

LIMIT = 64 * 1024
CHECKPOINT = "simumonde-topp-reconstruction-json-v1"
CLOCK = "topp-source-model-day"
SCOPE = "fictional-metabolic-subsystem-only"
MODEL_SHA = "e86507d1dc05cbc37d5145eaaafb0ac627ba6f71d69652b3c72a9d129e15851a"
WHEEL_SHA = "bc8736c90bdfaa98d52311bdda6a133aaaa919085473e0b6d4ae59984dd236be"
RECEIPT = "simumonde-topp-reference-json-receipt-v1"
HEX = re.compile(r"[0-9a-f]{64}")
REV = re.compile(r"[0-9a-f]{40}")


def need(ok, message):
    if not ok:
        raise ValueError(message)


def sha(body):
    return hashlib.sha256(body).hexdigest()


def canonical(body):
    return (json.dumps(body, separators=(",", ":"), sort_keys=True, ensure_ascii=True, allow_nan=False)
            + "\n").encode("ascii")


def load_fixed(name, file):
    path = Path(__file__).with_name(file)
    spec = importlib.util.spec_from_file_location(name, path)
    code = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    return code


def parse_canonical(raw, expected):
    need(type(raw) is bytes and 0 < len(raw) <= LIMIT, "invalid reconstruction document size")
    need(type(expected) is str and HEX.fullmatch(expected) and sha(raw) == expected,
         "reconstruction document does not match the caller's trusted digest")
    value = json.loads(raw.decode("ascii"))
    need(type(value) is dict and canonical(value) == raw, "expected canonical result bytes")
    return value


def request_parts(request, day):
    lines = request.decode("ascii").splitlines()
    need(len(lines) >= 8 and type(day) is int and 0 < day <= 365,
         "expected a noninitial source-day checkpoint")
    grid = [int(x.split("\t")[1]) for x in lines[5:] if x.startswith("sample-model-day\t")]
    cut = int(lines[4].split("\t")[1])
    need(day in grid[1:-1], "reconstruction day must be a noninitial, nonfinal sample")
    return cut, ("parameter-change-not-applied" if day <= cut else "parameter-change-applied")


def verify_receipt(raw, expected, document, request, operator):
    receipt = parse_canonical(raw, expected)
    same = {"schema": RECEIPT, "scope": SCOPE, "clock": CLOCK, "action": "run",
            **operator, "document_sha256": sha(document), "compiled_request_sha256": sha(request)}
    need(all(receipt.get(k) == v for k, v in same.items()), "prior result belongs to another request or kit")
    need(receipt.get("native_executed") is True and all(receipt.get(k) is False for k in (
        "includes_vendor_assets", "state_coupling", "clinical_validation", "delivery_authorized")),
        "not a bounded fictional native result")
    provider = receipt.get("provider_identity")
    need(type(provider) is dict and provider.get("model_sha256") == MODEL_SHA
         and provider.get("wheel_sha256") == WHEEL_SHA and type(provider.get("worker_sha256")) is str
         and HEX.fullmatch(provider["worker_sha256"]), "prior result lacks exact provider identity")
    trace = receipt.get("rendered_output")
    need(type(trace) is str and trace.isascii() and 0 < len(trace) <= 16 * 1024
         and receipt.get("output_sha256") == sha(trace.encode("ascii")),
         "prior result trace does not match its own digest")
    return trace.encode("ascii"), provider


def verify_checkpoint(raw, expected, document, request, operator):
    c = parse_canonical(raw, expected)
    signature = {"schema": CHECKPOINT, "scope": SCOPE, "clock": CLOCK, **operator,
                 "document_sha256": sha(document), "compiled_request_sha256": sha(request)}
    need(all(c.get(k) == v for k, v in signature.items()), "checkpoint belongs to another request or kit")
    day = c.get("source_model_day")
    _, phase = request_parts(request, day)
    need(c.get("boundary_phase") == phase and c.get("native_state_archive") is False
         and c.get("clinical_validation") is False, "invalid checkpoint phase or scope")
    for field in ("reference_receipt_sha256", "worker_sha256"):
        need(type(c.get(field)) is str and HEX.fullmatch(c[field]), "incomplete checkpoint identity")
    need(c.get("model_sha256") == MODEL_SHA and c.get("wheel_sha256") == WHEEL_SHA,
         "unsupported checkpoint provider")
    inner = c.get("checkpoint_tsv")
    need(type(inner) is str and inner.isascii() and 0 < len(inner) <= 17 * 1024
         and c.get("checkpoint_tsv_sha256") == sha(inner.encode("ascii")), "invalid inner checkpoint")
    fields, _, payload = inner.partition("\n")
    header = fields.split("\t")
    need(len(header) == 7 and header[:5] == ["simumonde-topp-observed-checkpoint-v1", CLOCK,
          MODEL_SHA, str(day), phase] and header[5] == str(len(request))
          and payload.encode("ascii").startswith(request)
          and header[6] == str(len(payload) - len(request)), "inner checkpoint differs from its envelope")
    return c, inner.encode("ascii")


@contextmanager
def mounted(args):
    router = load_fixed("_topp_replay_router", "run-local-study-kit.py")
    kit, installer = router.KIT, router.INSTALL
    manifest, blobs = kit.check_kit(args.kit, args.kit_sha256, args.expect_revision, with_router=True)
    kit_runtime_sha = manifest["members"][kit.ARCHIVE]["sha256"]
    with tempfile.TemporaryDirectory(prefix="simumonde-topp-reconstruction-") as directory:
        root = Path(directory)
        extracted = root / "kit"
        kit.extract_fresh(extracted, blobs)
        runtime, files = installer.VERIFY.verified_archive(
            extracted / kit.ARCHIVE, kit_runtime_sha, args.expect_revision, installer.VERIFY.host_libc())
        installed = root / "installed"
        installer.FORMAT.write_members(installed, files, installer.PACKAGE.PROGRAM)
        binary = installed / installer.PACKAGE.PROGRAM
        operator = {"kit_sha256": args.kit_sha256, "runtime_sha256": kit_runtime_sha,
                    "binary_sha256": runtime["executable_sha256"], "revision": args.expect_revision}
        yield router, root, extracted, binary, operator


def paths_for_native(router, args, assets, root, checkpoint):
    worker = assets / "tools/roadrunner-evaluation/worker_topp_stdio.py"
    need(worker.is_file() and sha(worker.read_bytes()) == checkpoint["worker_sha256"],
         "installed reconstruction worker differs from the original run")
    model = router.KIT.read_regular(args.model, 128 * 1024)
    need(sha(model) == MODEL_SHA, "external model differs from the original run")
    staged = root / "trusted-model.xml"
    with staged.open("xb") as file:
        file.write(model)
    setup = SimpleNamespace(provider_runtime=args.wheel, provider_runtime_sha256=args.wheel_sha256,
                            provider_data=None, provider_data_sha256=None, biogears_libdir=None)
    paths, identity = router.runtime_args("roadrunner-2.11.0", setup, assets, root)
    need(identity.get("wheel_sha256") == checkpoint["wheel_sha256"],
         "staged wheel differs from the original run")
    return [paths[0], worker, paths[2], paths[3], staged]


def save(args, ctx, document, request):
    router, root, assets, binary, operator = ctx
    receipt = router.KIT.read_regular(args.receipt, LIMIT)
    trace, provider = verify_receipt(receipt, args.receipt_sha256, document, request, operator)
    _, phase = request_parts(request, args.source_model_day)
    frame = (f"simumonde-topp-save-observations-v1\t{args.source_model_day}\t{len(request)}\t{len(trace)}\n"
             .encode("ascii") + request + trace)
    inner = router.invoke(binary, ["topp-reference-save-observations-stdin"], frame, root)
    value = {"schema": CHECKPOINT, "scope": SCOPE, "clock": CLOCK, **operator,
             "source_model_day": args.source_model_day, "boundary_phase": phase,
             "document_sha256": sha(document), "compiled_request_sha256": sha(request),
             "reference_receipt_sha256": args.receipt_sha256, "worker_sha256": provider["worker_sha256"],
             "model_sha256": MODEL_SHA, "wheel_sha256": WHEEL_SHA,
             "checkpoint_tsv": inner.decode("ascii"), "checkpoint_tsv_sha256": sha(inner),
             "native_state_archive": False, "clinical_validation": False}
    sealed = canonical(value)
    verify_checkpoint(sealed, sha(sealed), document, request, operator)
    return sealed


def resume(args, ctx, document, request):
    router, root, assets, binary, operator = ctx
    stored = router.KIT.read_regular(args.checkpoint, LIMIT)
    c, inner = verify_checkpoint(stored, args.checkpoint_sha256, document, request, operator)
    paths = paths_for_native(router, args, assets, root, c)
    out = router.invoke(binary, ["topp-reference-resume-stdin", *paths], inner, root)
    heading = (f"simumonde-topp-observed-resume-v1\t{SCOPE}\t{CLOCK}\t{c['source_model_day']}\t"
               f"{c['boundary_phase']}\n").encode("ascii")
    need(out.startswith(heading), "installed result does not match the saved boundary")
    return canonical({"schema": "simumonde-topp-reconstruction-receipt-v1", "scope": SCOPE,
                      "clock": CLOCK, **operator, "checkpoint_sha256": args.checkpoint_sha256,
                      "reference_receipt_sha256": c["reference_receipt_sha256"],
                      "document_sha256": sha(document), "compiled_request_sha256": sha(request),
                      "source_model_day": c["source_model_day"], "boundary_phase": c["boundary_phase"],
                      "output_sha256": sha(out), "rendered_output": out.decode("ascii"),
                      "model_sha256": c["model_sha256"], "wheel_sha256": c["wheel_sha256"],
                      "native_state_archive": False, "clinical_validation": False,
                      "native_executed": True, "delivery_authorized": False})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="action", required=True)
    capture = modes.add_parser("save")
    capture.add_argument("--receipt", type=Path, required=True)
    capture.add_argument("--receipt-sha256", required=True)
    capture.add_argument("--source-model-day", type=int, required=True)
    reconstruct = modes.add_parser("resume")
    reconstruct.add_argument("--checkpoint", type=Path, required=True)
    reconstruct.add_argument("--checkpoint-sha256", required=True)
    reconstruct.add_argument("--wheel", type=Path, required=True)
    reconstruct.add_argument("--wheel-sha256", required=True)
    reconstruct.add_argument("--model", type=Path, required=True)
    reconstruct.add_argument("--model-sha256", required=True)
    for mode in (capture, reconstruct):
        mode.add_argument("document", type=Path)
        mode.add_argument("--document-sha256", required=True)
        mode.add_argument("--kit", type=Path, required=True)
        mode.add_argument("--kit-sha256", required=True)
        mode.add_argument("--expect-revision", required=True)
    args = parser.parse_args()
    try:
        need(HEX.fullmatch(args.document_sha256) and HEX.fullmatch(args.kit_sha256)
             and REV.fullmatch(args.expect_revision), "expected exact source and runtime trust pins")
        if args.action == "resume":
            need(args.model_sha256 == MODEL_SHA and args.wheel_sha256 == WHEEL_SHA,
                 "resume requires the pinned external model and wheel")
        frontend = load_fixed("_topp_json_compile", "topp-reference-json.py")
        document, request = frontend.document(args.document, args.document_sha256)
        with mounted(args) as ctx:
            output = (save if args.action == "save" else resume)(args, ctx, document, request)
    except (OSError, ValueError, TypeError, KeyError, RecursionError, subprocess.SubprocessError, zipfile.BadZipFile) as error:
        parser.exit(2, f"Topp reconstruction refused: {error}\n")
    sys.stdout.buffer.write(output)


if __name__ == "__main__":
    main()
