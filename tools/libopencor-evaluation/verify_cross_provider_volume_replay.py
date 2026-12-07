#!/usr/bin/env python3
"""Verify a pinned two-provider volume receipt without inferring any clinical result."""
import argparse
import json
import os
import platform
import stat
from pathlib import Path, PurePosixPath
import re
import subprocess
import tempfile

from verify_cellml_feedforward_receipt import PIN, pinned_file, require

FILES = {"binary": 8 * 1024 * 1024, "request": 2048, "result": 36 * 1024}
AUDIT = "simumonde-pulse-cellml-volume-transfer-audit-v1"
AUDIT_OK = ("simumonde-pulse-cellml-volume-transfer-audit-result-v1\t"
            "structure-and-arithmetic-only\tno-native-execution-no-authentication")
LOCK = "simumonde-two-provider-volume-native-inventory-v1"
DATA_MANIFEST = "technical-data-manifest.json"
PULSE_REVISION = "5e29e5b13710a08cec90874be7d36ecb192ebcda"
PULSE_SOURCE = "a87b41c3a7cf68a597ed117c492bc3f9c46abcd91fa42c8df99597f99838c185"
WORKER = "worker_cellml_reviewed_series_stdio.py"
HELPERS = {WORKER, "audit_local_cellml_bundle.py", "preflight_local_cellml_bundle.py",
           "seal_local_cellml_bundle.py", "reviewed_cellml_initial.py", "reviewed_cellml_volume.py"}
VENDOR_LIMITS = {"pulse_binary": 32*1024*1024, "cellml_python": 40*1024*1024,
                 "cellml_bundle": 1024*1024, "cellml_capture_pins": 64*1024,
                 "cellml_profile": 8192, "cellml_wheel": 32*1024*1024}
FRESH_PATHS = set(VENDOR_LIMITS) | {"pulse_root","cellml_tools"}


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


def unique_keys(items):
    result = {}
    for key, value in items:
        require(key not in result, "duplicate inventory key")
        result[key] = value
    return result


def exact_inventory(raw):
    record = json.loads(raw.decode("ascii"), object_pairs_hook=unique_keys)
    fields = set(VENDOR_LIMITS) | {"schema", "pulse_manifest", "cellml_worker_files"}
    require(type(record) is dict and set(record) == fields and record["schema"] == LOCK,
            "unsupported native inventory")
    for key in set(VENDOR_LIMITS) | {"pulse_manifest"}:
        require(type(record[key]) is str and PIN.fullmatch(record[key]), "invalid native artifact pin")
    helpers = record["cellml_worker_files"]
    require(type(helpers) is dict and set(helpers) == HELPERS
            and all(type(h) is str and PIN.fullmatch(h) for h in helpers.values()),
            "native helper inventory did not enumerate exactly the worker modules")
    return record


def technical_files(raw):
    document = json.loads(raw.decode("ascii"), object_pairs_hook=unique_keys)
    require(type(document) is dict and set(document) == {"files","source_revision","source_workbook_sha256"}
            and document["source_revision"] == PULSE_REVISION and document["source_workbook_sha256"] == PULSE_SOURCE,
            "wrong Pulse technical fixture manifest")
    rows = document["files"]
    require(type(rows) is list and 1 <= len(rows) <= 128, "invalid technical file count")
    indexed = {}
    for pair in rows:
        require(type(pair) is list and len(pair) == 2, "bad technical manifest row")
        name, digest = pair
        require(type(name) is str and re.fullmatch(r"[A-Za-z0-9_./-]{1,140}",name,re.ASCII)
                and type(digest) is str and PIN.fullmatch(digest), "technical manifest row is not safely named and pinned")
        relative = PurePosixPath(name)
        require(not relative.is_absolute() and relative.as_posix() == name
                and all(part not in {".",".."} for part in relative.parts)
                and name not in indexed and name != DATA_MANIFEST, "conflicting or nonlocal technical file")
        indexed[name]=digest
    require(all(not any("/".join(PurePosixPath(n).parts[:i]) in indexed for i in range(1,len(PurePosixPath(n).parts)))
                for n in indexed), "technical file conflicts with a directory")
    return indexed


def ordinary_directory(path):
    flags=path.lstat()
    require(stat.S_ISDIR(flags.st_mode) and not getattr(flags,"st_file_attributes",0)&0x400,
            "expected an ordinary local directory")


def file_under(root, name):
    current=root
    ordinary_directory(current)
    for part in PurePosixPath(name).parts[:-1]:
        current=current/part
        ordinary_directory(current)
    return current/PurePosixPath(name).name


def copy_technical_root(source, digest, dest):
    raw=pinned_file(file_under(source,DATA_MANIFEST),digest,32*1024)
    indexed=technical_files(raw)
    total=0
    dest.mkdir()
    stage_file(dest, DATA_MANIFEST, raw)
    for rel, pin in sorted(indexed.items()):
        chunk=pinned_file(file_under(source,rel),pin,512*1024)
        total+=len(chunk)
        require(total<=4*1024*1024,"technical fixture volume exceeds the replay limit")
        path=dest.joinpath(*PurePosixPath(rel).parts)
        path.parent.mkdir(parents=True,exist_ok=True)
        stage_file(path.parent,path.name,chunk)
    return len(indexed)


def stage_native(args, root, inventory):
    require(platform.system()=="Linux" and platform.machine()=="x86_64", "local native replay is Linux x86-64 only")
    for name in FRESH_PATHS:
        require(getattr(args,name) is not None, "fresh replay requires all nine explicit local operator paths")
    require(inventory["cellml_bundle"]==args.target_bundle_sha256, "target bundle pin differs from the offline audit")
    for name, lim in VENDOR_LIMITS.items():
        if name=="cellml_python":
            # Use the pinned local interpreter in place; system libraries and
            # standard library are not transitive artifact claims.
            pinned_file(args.cellml_python,inventory[name],lim)
            continue
        data=pinned_file(getattr(args,name),inventory[name],lim)
        if name=="pulse_binary":
            pulse=stage_file(root,"pulse-native",data,0o700)
        else:
            stage_file(root,name,data)
    cells=root/"reviewed-worker"
    cells.mkdir()
    for name, pin in sorted(inventory["cellml_worker_files"].items()):
        stage_file(cells,name,pinned_file(file_under(args.cellml_tools,name),pin,128*1024))
    fixture=root/"pulse-data"
    count=copy_technical_root(args.pulse_root,inventory["pulse_manifest"],fixture)
    return ([pulse,fixture,args.cellml_python.resolve(strict=True),cells/WORKER,
             root/"cellml_bundle",root/"cellml_capture_pins",root/"cellml_profile",
             inventory["cellml_profile"],root/"cellml_wheel"],count)


def fresh(args):
    selected=pinned_inputs(args)
    require(args.native_inventory is not None and args.native_inventory_sha256 is not None,
            "fresh replay needs a separate independently pinned native inventory")
    manifest=pinned_file(args.native_inventory,args.native_inventory_sha256,8192)
    inventory=exact_inventory(manifest)
    with tempfile.TemporaryDirectory(prefix="simumonde-pulse-cellml-fresh-") as directory:
        root=Path(directory)
        tool=stage_file(root,"host",selected["binary"],0o700)
        audited=audit_result(args,tool,selected,root)
        native, count=stage_native(args,root,inventory)
        actual=invoke(tool,["local-study-run-stdin",*native],selected["request"],root,FILES["result"],210)
        require(actual==selected["result"],"fresh run differs from the exact audited receipt")
    return {"schema":"simumonde-two-provider-volume-fresh-replay-v1","native_executed":True,
            "native_inventory_sha256":args.native_inventory_sha256,"technical_fixture_members":count,
            "host_sha256":args.binary_sha256,"request_sha256":args.request_sha256,
            "result_sha256":args.result_sha256,"target_bundle_sha256":args.target_bundle_sha256,
            "byte_identical_fresh_execution":True,"restored_native_state":False,
            "result_authenticated":False,"clinical_validation":False,**audited}


def publish_report(destination, raw):
    """No-clobber private artifact; this is not a storage durability guarantee."""
    require(destination.name not in {"", ".", ".."}, "an explicit fresh report filename is required")
    ordinary_directory(destination.parent)
    fd, temporary = tempfile.mkstemp(prefix=".simumonde-volume-evidence-", dir=destination.parent)
    try:
        with os.fdopen(fd,"wb") as stream:
            stream.write(raw)
            stream.flush()
            os.fsync(stream.fileno())
        os.link(temporary,destination)
    finally:
        Path(temporary).unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in FILES:
        parser.add_argument("--"+name, type=Path, required=True)
        parser.add_argument("--"+name+"-sha256", required=True)
    parser.add_argument("--target-bundle-sha256", required=True)
    parser.add_argument("--output",type=Path,help="publish this exact report to a new private file")
    parser.add_argument("--fresh",action="store_true",help="also rerun both explicitly pinned providers")
    parser.add_argument("--native-inventory",type=Path)
    parser.add_argument("--native-inventory-sha256")
    for name in sorted(FRESH_PATHS):
        parser.add_argument("--"+name.replace("_","-"),type=Path)
    args=parser.parse_args()
    try:
        if not args.fresh:
            require(not any(getattr(args,name) is not None for name in FRESH_PATHS|{"native_inventory","native_inventory_sha256"}),
                    "offline check accepts no native inventory or provider paths")
        record = fresh(args) if args.fresh else check(args)
        encoded=(json.dumps(record,sort_keys=True,separators=(",",":"))+"\n").encode("ascii")
        if args.output is not None:
            publish_report(args.output,encoded)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(2, f"two-provider receipt refused: {error}\n")
    print(encoded.decode("ascii"),end="")


if __name__ == "__main__":
    main()
