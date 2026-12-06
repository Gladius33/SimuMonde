#!/usr/bin/env python3
"""Use a verified private P01 pair kit with either no native work or explicit local execution."""
import argparse
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

sys.dont_write_bytecode = True
NATIVE = ("pulse", "pulse_sha256", "biogears", "biogears_sha256",
          "biogears_libdir", "data", "manifest_sha256")
KINDS = {"quiet": "p01-quiet-pair.py", "exercise": "p01-exercise-pair.py"}


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(file))
    code = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    return code


KIT = load("_independent_pair_kit", "p01-offline-kit.py")
INSTALL = load("_independent_pair_install", "install-p01-api-runtime.py")


def validate(args):
    has = [getattr(args, field) is not None for field in NATIVE]
    native = args.action in ("capture", "recompute")
    KIT.require(all(has) if native else not any(has),
                "execution requires every explicit native input; offline actions accept none")
    if native:
        KIT.require(all(KIT.DIGEST.fullmatch(getattr(args, key)) for key in
                        ("pulse_sha256","biogears_sha256","manifest_sha256")), "expected trusted native digests")
    if args.action == "preflight":
        KIT.require(args.request and args.receipt is None and args.receipt_sha256 is None,
                    "preflight requires only the authored request")
    elif args.action == "capture":
        KIT.require(args.request and args.receipt and args.receipt_sha256 is None,
                    "capture requires an authored request and new receipt path")
    else:
        KIT.require(args.request is None and args.receipt and args.receipt_sha256 and
                    KIT.DIGEST.fullmatch(args.receipt_sha256), "expected the trusted receipt and digest")


def invoke(argv, root, timeout):
    child = subprocess.run(argv, cwd=root, stdin=subprocess.DEVNULL, capture_output=True, check=True,
                           timeout=timeout, env={"PATH":"/no-tool-path","HOME":str(root),
                                                 "TMPDIR":str(root),"LC_ALL":"C"})
    KIT.require(not child.stderr and 0 < len(child.stdout) <= 8192 and child.stdout.isascii(),
                "unexpected installed study output")
    return json.loads(child.stdout)


def result_scope(args, result, request_pin=None):
    if args.action == "preflight":
        KIT.require(result["schema"]=="simumonde-independent-pair-preflight-v1" and result["kind"]==args.kind
                    and result["request_sha256"]==request_pin, "preflight did not bind the selected authored request")
    else:
        KIT.require(result["status"]==args.action and KIT.DIGEST.fullmatch(result["receipt_sha256"])
                    and set(result["provider_revisions"])=={"pulse-4.4.0","biogears-8.2.0"}
                    and (args.receipt_sha256 is None or result["receipt_sha256"]==args.receipt_sha256),
                    "installed result did not bind the independent receipt")
        if args.kind=="exercise":
            KIT.require(set(result["within_provider_nonzero_samples"])=={"pulse-4.4.0","biogears-8.2.0"},
                        "exercise receipt lacks separate modeled differences")
        else:
            KIT.require("within_provider_nonzero_samples" not in result, "quiet receipt contains an exercise model")
    KIT.require(result["native_executed"] is (args.action in ("capture","recompute"))
                and result["providers_combined"] is False and result["clinical_validation"] is False
                and type(result["sample_pairs"]) is int and 3<=result["sample_pairs"]<=16,
                "installed tool result exceeds its bounded fictional study scope")
    return result


def run(args):
    validate(args)
    manifest, blobs = KIT.check_kit(args.kit, args.kit_sha256, args.expect_revision, with_pair=True)
    runtime_digest = manifest["members"][KIT.ARCHIVE]["sha256"]
    python = Path(sys.executable).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="simumonde-independent-pair-kit-") as directory:
        root = Path(directory)
        extracted = root / "kit"
        KIT.extract_fresh(extracted, blobs)
        runtime_manifest, files = INSTALL.VERIFY.verified_archive(
            extracted / KIT.ARCHIVE,runtime_digest,args.expect_revision,INSTALL.VERIFY.host_libc())
        tools = extracted / "tools/pulse-evaluation"
        request_pin = None
        if args.request is not None:
            payload = KIT.read_regular(args.request,1024)
            request_pin = KIT.sha(payload)
            request = root/"fictional-request.tsv"
            with request.open("xb") as file:
                file.write(payload)
        if args.action=="preflight":
            raw = invoke([python,"-B","-E","-s",tools/"pair_preflight.py",args.kind,request],root,15)
        else:
            receipt = args.receipt.absolute()
            argv = [python,"-B","-E","-s",tools/KINDS[args.kind],args.action,receipt]
            if args.action=="capture":
                argv.extend(("--request",request))
            else:
                argv.extend(("--receipt-sha256",args.receipt_sha256))
            if args.action in ("capture","recompute"):
                installed = root/"installed"
                INSTALL.FORMAT.write_members(installed, files, INSTALL.PACKAGE.PROGRAM)
                argv.extend(("--rust",installed/INSTALL.PACKAGE.PROGRAM,"--rust-sha256",runtime_manifest["executable_sha256"]))
                for field in NATIVE:
                    value=getattr(args,field)
                    argv.extend(("--"+field.replace("_","-"),value.absolute() if isinstance(value,Path) else value))
            raw = invoke(argv,root,280 if args.action in ("capture","recompute") else 15)
        result = result_scope(args,raw,request_pin)
        if args.action != "preflight":
            recorded=KIT.read_regular(args.receipt.absolute(),32768)
            KIT.require(KIT.sha(recorded)==result["receipt_sha256"],
                        "installed child receipt bytes differ from the final binding")
            if args.action == "capture":
                KIT.require(json.loads(recorded)["request_sha256"]==request_pin,
                            "installed capture receipt does not bind the authored request")


        return {"schema":"simumonde-p01-independent-physiology-kit-report-v1",
                "action":args.action,"kind":args.kind,"kit_sha256":args.kit_sha256,
                "revision":args.expect_revision,"runtime_sha256":runtime_digest,
                "result":result,"includes_native_provider":False,"delivery_authorized":False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("preflight","capture","verify","recompute"))
    parser.add_argument("kit",type=Path)
    parser.add_argument("--kit-sha256",required=True)
    parser.add_argument("--expect-revision",required=True)
    parser.add_argument("--kind",choices=tuple(KINDS),required=True)
    for opt in ("request","receipt","pulse","biogears","biogears-libdir","data"):
        parser.add_argument("--"+opt,type=Path)
    for opt in ("receipt","pulse","biogears","manifest"):
        parser.add_argument("--"+opt+"-sha256")
    args = parser.parse_args()
    try:
        report = run(args)
    except (OSError,ValueError,TypeError,KeyError,zipfile.BadZipFile,subprocess.SubprocessError) as error:
        parser.exit(2,f"independent study kit refused: {error}\n")
    print(KIT.canonical(report).decode("ascii").strip())

if __name__=="__main__":
    main()
