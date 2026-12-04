#!/usr/bin/env python3
"""Exercise native identity-only checks from a digest-verified local install."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def need(ok, explanation):
    if not ok:
        raise RuntimeError(explanation)


def verify_preflight_output(revision):
    package=Path(__file__).with_name("package-p01-api-runtime.py").resolve(strict=True)
    with tempfile.TemporaryDirectory() as work:
        root=Path(work)
        absent=root/"absent-output"
        unit=[sys.executable,package,"--expect-revision",revision,
              "--rustc",root/"no-compiler", "--cargo",root/"no-cargo"]
        def outcome(path):
            return subprocess.run(unit+["--output-dir",path],capture_output=True,timeout=10,
                    env={"PATH":"/does-not-exist","LC_ALL":"C"})
        missing=outcome(absent)
        need(missing.returncode!=0 and not missing.stdout and b"absent-output" in missing.stderr
             and not absent.exists(),"packager touched or built before validating its destination")
        occupied=root/"simumonde-p01-local-api-linux-x86_64-gnu.tar"
        occupied.write_bytes(b"keep")
        existing=outcome(root)
        need(existing.returncode!=0 and not existing.stdout and b"already exists" in existing.stderr
             and occupied.read_bytes()==b"keep","packager attempted to reuse an occupied archive")
    return True


def verify(args):
    installer=Path(__file__).with_name("install-p01-api-runtime.py").resolve(strict=True)
    env={"PATH":"/does-not-exist","LC_ALL":"C"}
    base=[sys.executable,installer,"native-check","--install-dir",args.install_dir,
          "--expect-sha256",args.expect_sha256,"--expect-revision",args.expect_revision]
    with tempfile.TemporaryDirectory() as bio_root:
        bio_selection=["--provider","biogears-8.2.0","--probe",args.biogears,
                       "--native-root",bio_root,"--library-dir",args.bio_library_dir]
        pulse_selection=["--provider","pulse-4.4.0","--probe",args.pulse,"--native-root",args.pulse_data]
        checked={}
        for provider,selection,layout in [
            ("pulse-4.4.0",pulse_selection,"data-layout-checked"),
            ("biogears-8.2.0",bio_selection,"work-root-checked"),
        ]:
            p=subprocess.run(base+selection,capture_output=True,env=env,check=True,timeout=35)
            report=json.loads(p.stdout)
            need(not p.stderr and report["native_provider"]==provider and report["verified_local_layout"]==layout
                 and report["native_identity_verified"] is True and report["simulation_executed"] is False
                 and report["clinical_validation"] is False and report["archive_sha256"]==args.expect_sha256
                 and report["revision"]==args.expect_revision,"false identity or scope")
            checked[provider]=report["native_revision"]
        wrong=pulse_selection.copy()
        wrong[3]=args.biogears
        wrong.extend(["--library-dir",args.bio_library_dir])
        denied=subprocess.run(base+wrong,capture_output=True,env=env,timeout=35)
        need(denied.returncode!=0 and not denied.stdout and b"native-check refused" in denied.stderr,
             "wrong native implementation was accepted")
        untrusted=base.copy()
        untrusted[untrusted.index("--expect-sha256")+1] = ("0" if args.expect_sha256[0]!="0" else "1")+args.expect_sha256[1:]
        denied=subprocess.run(untrusted+pulse_selection,capture_output=True,env=env,timeout=35)
        need(denied.returncode!=0 and not denied.stdout and b"trusted archive" in denied.stderr,
             "untrusted archive was accepted")
    return {"scope":"simumonde-installed-native-identity-only-v1","native_identities":checked,
            "wrong_native_provider_refused":True,"wrong_trusted_digest_refused":True,
            "package_destination_prevalidated":verify_preflight_output(args.expect_revision),
            "compiler_on_path":False,"simulation_executed":False,"clinical_validation":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for key in ("install-dir","pulse","pulse-data","biogears","bio-library-dir"):
        parser.add_argument("--"+key,required=True,type=lambda v:str(Path(v).resolve(strict=True)))
    parser.add_argument("--expect-sha256",required=True)
    parser.add_argument("--expect-revision",required=True)
    print(json.dumps(verify(parser.parse_args()),sort_keys=True))


if __name__=="__main__":
    main()
