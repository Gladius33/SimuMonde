#!/usr/bin/env python3
"""Exercise two independently authored native study jobs through one installed kit."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory

helper = runpy.run_path(str(Path(__file__).with_name("verify-offline-native-studies.py")))
MODELS, json_command, need, request_document = (helper[name] for name in
    ("MODELS","json_command","need","request_document"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("kit","probe","data"):
        parser.add_argument(name,type=Path)
    for name in ("kit-sha","runtime-sha","probe-sha","manifest-sha","revision"):
        parser.add_argument("--"+name,required=True)
    parser.add_argument("--expect-export",action="store_true")
    parser.add_argument("--expect-contrast",action="store_true")
    parser.add_argument("--shunt-factorial",action="store_true",help="verify the separately authored shunt cases")
    arg = parser.parse_args()
    need(not (arg.shunt_factorial and (arg.expect_export or arg.expect_contrast)),
         "use only the applicable acceptance mode")
    kit,probe,data = (p.resolve(strict=True) for p in (arg.kit,arg.probe,arg.data))
    extractor = Path(__file__).resolve().parents[2]/"scripts/p01-offline-kit.py"
    with TemporaryDirectory(prefix="simumonde-offline-batch-") as directory:
        work = Path(directory)
        extracted,installed = work/"kit",work/"installed"
        json_command(extractor,"extract",kit,"--kit-sha256",arg.kit_sha,"--expect-revision",arg.revision,
                     "--output-dir",extracted,work=work)
        installer = extracted/"scripts/install-p01-api-runtime.py"
        study = extracted/"tools/pulse-evaluation/p01-study.py"
        common = ("--install-dir",installed,"--expect-revision",arg.revision,"--expect-sha256",arg.runtime_sha)
        archive = extracted/"simumonde-p01-local-api-linux-x86_64-gnu.tar"
        install = json_command(installer,"install",archive,*common,work=work)
        need(install["installed"] and not install["executed"],"installation unexpectedly executed")
        plain,variant,batch,output = (work/x for x in ("plain.tsv","preset.tsv","batch.tsv","receipt.json"))
        if arg.shunt_factorial:
            native_reference = runpy.run_path(str(Path(__file__).with_name("verify-fictional-factorial.py")))
            cases = native_reference["SHUNT_CASES"]
            request = native_reference["controls"]
            plain.write_bytes(request(cases[0],shunt=True)[0])
            variant.write_bytes(request(cases[1],shunt=True)[0])
        elif arg.expect_contrast:
            base = request_document(*MODELS["multiphysiology-fixed-preset"][:3])
            plain.write_bytes(base)
            variant.write_bytes(base.replace(b"virtual-preset-ms\t4500",b"virtual-preset-ms\t15000"))
        else:
            plain.write_bytes(request_document(*MODELS["multiphysiology-projected"][:3]))
            variant.write_bytes(request_document(*MODELS["multiphysiology-fixed-preset"][:3]).replace(
                b"profile\tfemale\t43\t1.68\t65", b"profile\tmale\t39\t1.76\t72"))
        planned = json_command(study,"batch-plan",batch,"--case","plain",plain,"--case","preset",variant,work=work)
        native = ("--probe",probe,"--native-root",data,"--probe-sha256",arg.probe_sha,
                  "--manifest-sha256",arg.manifest_sha,"--receipt",output)
        captured = json_command(installer,"study-batch-capture","--batch",batch,*native,*common,work=work)
        verified = json_command(study,"batch-verify",output,work=work)
        replayed = json_command(installer,"study-batch-recompute",*native,*common,work=work)
        need(captured["study_status"]=="batch-captured" and verified["status"]=="batch-receipt-integrity-only"
             and replayed["study_status"]=="batch-exact-recomputation"
             and not replayed["clinical_validation"] and not replayed["checkpoint_equivalence_claimed"]
             and planned["batch_sha256"]==captured["batch_sha256"]==verified["batch_sha256"]==replayed["batch_sha256"]
             and captured["cases"]==verified["cases"]==replayed["cases"],"batch proof differs")
        forged = json.loads(output.read_bytes())
        forged["cases"].reverse()
        tampered = work/"tampered.json"
        tampered.write_text(json.dumps(forged,sort_keys=True,separators=(",",":"))+"\n",encoding="ascii")
        json_command(study,"batch-verify",tampered,expected=2,work=work)
        export = None
        if arg.expect_export:
            target = work/"derived.tsv"
            export = json_command(study,"batch-export",output,"--include-case","plain",
                                  "--signal","cardiac-output","--output",target,work=work)
            material = target.read_bytes()
            rows = [line.split(b"\t") for line in material.splitlines() if line.startswith(b"value\t")]
            need(export["status"]=="verified-batch-export" and export["solver_executed"] is False
                 and export["rows"]==len(rows)==40
                 and export["export_sha256"]==hashlib.sha256(material).hexdigest()
                 and all(line[1]==b"plain" and line[4:6]==[b"cardiac-output",b"L/min"] for line in rows)
                 and sum(line[8]==b"within-model-interaction" for line in rows)==8,
                 "unexpected exported evidence shape or scope")
            json_command(study,"batch-export",output,"--output",target,expected=2,work=work)
            not_written = work/"invalid.tsv"
            json_command(study,"batch-export",output,"--signal","oxygen-saturation",
                         "--output",not_written,expected=2,work=work)
            need(not not_written.exists(),"failed projection left output")

        shunt_export = None
        if arg.shunt_factorial:
            target = work/"shunt-factors.tsv"
            shunt_export = json_command(study,"batch-export",output,"--signal","cardiac-output",
                                        "--output",target,work=work)
            material = target.read_bytes()
            rows = [line.split(b"\t") for line in material.splitlines() if line.startswith(b"value\t")]
            need(shunt_export["status"]=="verified-batch-export" and shunt_export["solver_executed"] is False
                 and shunt_export["rows"]==len(rows)==144
                 and shunt_export["export_sha256"]==hashlib.sha256(material).hexdigest()
                 and all(line[3] in {b"0",b"2000",b"12000",b"18000",b"30000",b"50000",b"65000",b"90000",
                                    b"3000",b"6000",b"10000",b"28000",b"52000",b"68000",b"92000"}
                         and line[4:6]==[b"cardiac-output",b"L/min"]
                         and line[9]==b"authored-model-shunt-not-disease-prognosis" for line in rows)
                 and {line[1] for line in rows}=={b"plain",b"preset"}
                 and sum(line[8]==b"within-model-interaction" for line in rows)==16,
                 "unexpected exported shunt factors or scope")
            missing = work/"bad-shunt-signal.tsv"
            json_command(study,"batch-export",output,"--signal","unknown-vital",
                         "--output",missing,expected=2,work=work)
            need(not missing.exists(),"failed shunt projection left output")
        contrast = None
        if arg.expect_contrast:
            target = work/"contrast.tsv"
            contrast = json_command(study,"batch-contrast",output,"--earlier-case","plain",
                                    "--later-case","preset","--output",target,work=work)
            material = target.read_bytes()
            rows = [line.split(b"\t") for line in material.splitlines() if line.startswith(b"difference\t")]
            need(contrast["status"]=="verified-batch-contrast" and not contrast["solver_executed"]
                 and contrast["rows"]==len(rows)==80
                 and contrast["contrast_sha256"]==hashlib.sha256(material).hexdigest()
                 and b"paired-cases\tplain\tpreset\t4500\t15000" in material
                 and all(float(r[7])==0 for r in rows if int(r[1])<=4500 or b"no-preset" in r[4])
                 and any(float(r[7])!=0 for r in rows if int(r[1])>4500),
                 "unmatched or empty timing comparison")
            never = work/"reversed.tsv"
            json_command(study,"batch-contrast",output,"--earlier-case","preset",
                         "--later-case","plain","--output",never,expected=2,work=work)
            need(not never.exists(),"failed pair comparison left an artifact")
    print(json.dumps({"scope":"private-offline-fictional-p01-batch-acceptance","revision":arg.revision,
                      "batch_sha256":planned["batch_sha256"],"cases":captured["cases"],
                      "native_jobs_recomputed_exactly":True,"reordered_cases_refused":True,
                      "vendor_assets_in_kit":False,"clinical_validation":False,
                      "checkpoint_equivalence_claimed":False,"verified_export":export,"verified_contrast":contrast,
                      "verified_shunt_export":shunt_export},sort_keys=True))


if __name__ == "__main__":
    main()
