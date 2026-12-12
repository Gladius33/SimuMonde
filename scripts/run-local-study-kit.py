#!/usr/bin/env python3
"""Operate a strictly local, source-only study-routing kit from a fresh private installation."""
import argparse
import importlib.util
import json
import os
import platform
from pathlib import Path, PurePosixPath
import re
import stat
import subprocess
import sys
import sysconfig
import tempfile
import zipfile

sys.dont_write_bytecode=True


def load_fixed(name, file):
    spec=importlib.util.spec_from_file_location(name,Path(__file__).parent/file)
    code=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(code)
    return code


KIT=load_fixed("_local_study_kit","p01-offline-kit.py")
INSTALL=load_fixed("_local_study_install","install-p01-api-runtime.py")
OPERATOR_INPUTS={
    "pulse-4.4.0": (True,True,True),
    "biogears-8.2.0": (False,True,False),
    "physicell-1.14.2": (True,True,False),
    "osp-simmodel-native": (True,False,False),
    "roadrunner-2.11.0": (False,True,False),
}


def invoke(binary,args,raw,root,with_biogears=False):
    env={"PATH":"/does-not-exist","LC_ALL":"C","HOME":str(root),"TMPDIR":str(root)}
    if with_biogears:
        env["LD_LIBRARY_PATH"]=str(root/"biogears-libs")
    process=subprocess.run([binary,*args],input=raw,capture_output=True,check=True,
                           cwd=root,env=env,timeout=420)
    KIT.require(not process.stderr and 0<len(process.stdout)<=524288 and process.stdout.isascii(),
                "unexpected installed study-router outcome")
    return process.stdout


def executable_copy(path, expected, root):
    KIT.require(isinstance(expected,str) and KIT.DIGEST.fullmatch(expected),"expected trusted provider digest")
    source=path.resolve(strict=True)
    raw=KIT.read_regular(source,96*1024*1024)
    KIT.require(KIT.sha(raw)==expected,"configured provider bytes do not match approved SHA-256")
    binary=root/"operator-provider"
    with binary.open("xb") as file:
        file.write(raw)
    binary.chmod(0o500)
    return binary



ROAD_WHEEL_SHA256 = "bc8736c90bdfaa98d52311bdda6a133aaaa919085473e0b6d4ae59984dd236be"
ROAD_WHEEL_ABI = "cp312-manylinux-2.28-x86_64"
ROAD_WHEEL_LIMIT = 60 * 1024 * 1024
ROAD_EXTRACT_LIMIT = 160 * 1024 * 1024
ROAD_WHEEL_ROOTS = {"roadrunner", "libroadrunner-2.11.0.dist-info"}
ROAD_PATH_COMPONENT = re.compile(r"[A-Za-z0-9._+-]{1,120}")


def stage_roadrunner(payload, destination):
    KIT.require(KIT.sha(payload)==ROAD_WHEEL_SHA256, "unsupported trusted RoadRunner wheel")
    destination.mkdir(mode=0o700)
    import io
    with zipfile.ZipFile(io.BytesIO(payload)) as wheel:
        members=wheel.infolist()
        KIT.require(0<len(members)<=128 and not wheel.comment, "unexpected wheel contents")
        seen=set()
        total=0
        for member in members:
            path=PurePosixPath(member.filename)
            KIT.require(member.orig_filename==member.filename and not path.is_absolute()
                        and member.filename==str(path) and len(path.parts)>1
                        and path.parts[0] in ROAD_WHEEL_ROOTS and member.filename.casefold() not in seen
                        and all(x not in (".","..") and ROAD_PATH_COMPONENT.fullmatch(x) for x in path.parts)
                        and not member.is_dir() and not stat.S_ISLNK(member.external_attr>>16),
                        "wheel member leaves the bounded native package")
            seen.add(member.filename.casefold())
            total+=member.file_size
            KIT.require(0<=total<=ROAD_EXTRACT_LIMIT, "RoadRunner extraction exceeds its bound")
            target=destination.joinpath(*path.parts)
            target.parent.mkdir(mode=0o700,parents=True,exist_ok=True)
            with wheel.open(member) as src,target.open("xb") as dst:
                value=src.read(member.file_size+1)
                KIT.require(len(value)==member.file_size, "wheel member length differs")
                dst.write(value)
        KIT.require((destination/"roadrunner/__init__.py").is_file(), "native Python module missing")


def pulse_worker_count(two_workers,four_workers,timing_workers=False):
    KIT.require(sum((two_workers,four_workers,timing_workers))<=1,"select only one panel worker mode")
    return 4 if four_workers else 3 if timing_workers else 2 if two_workers else 1


def runtime_args(engine,args,extracted,root,two_workers=False,four_workers=False,timing_workers=False):
    copies=pulse_worker_count(two_workers,four_workers,timing_workers)
    KIT.require(copies==1 or engine=="pulse-4.4.0","panel workers require a Pulse panel")
    supplied=(args.provider_data is not None,args.provider_runtime_sha256 is not None,
              args.provider_data_sha256 is not None)
    KIT.require(engine in OPERATOR_INPUTS and supplied==OPERATOR_INPUTS[engine]
                and args.provider_runtime is not None,"operator arguments do not match the selected engine")
    biogears_libdir=getattr(args,"biogears_libdir",None)
    KIT.require(biogears_libdir is None or engine=="biogears-8.2.0",
                "BioGears SDK objects can only be used by the selected BioGears engine")
    provider=args.provider_runtime.resolve(strict=True)
    if engine=="osp-simmodel-native":
        helper=extracted/"tools/osp-evaluation/bridge_transport_stdio.py"
        KIT.require(provider.is_dir() and args.provider_data.is_dir(),"expected optional native directories")
        fixtures=args.provider_data.resolve(strict=True)
        # The installed transport bridge pins the actual staged bytes independently.
        manifest={"scope":"bridge-pinned-inputs-not-transitive-runtime",
                  "runtime_binding":"osp-pinned-three-objects-and-two-immutable-cases-v1"}
        return [Path(sys.executable).resolve(strict=True),helper,provider,fixtures],manifest
    if engine=="roadrunner-2.11.0":
        KIT.require(sys.platform.startswith("linux") and platform.machine()=="x86_64"
                    and sys.version_info[:2]==(3,12), "RoadRunner kit requires Linux x86-64 on Python 3.12")
        KIT.require(args.provider_runtime_sha256==ROAD_WHEEL_SHA256, "expected the pinned portable RoadRunner wheel digest")
        body=KIT.read_regular(provider,ROAD_WHEEL_LIMIT)
        local=root/"road-module"
        stage_roadrunner(body,local)
        configured=sysconfig.get_config_var("LIBDIR")
        candidates=[Path(sys.base_prefix)/"lib"]
        if configured and Path(configured).is_absolute():
            candidates.insert(0,Path(configured))
        libs=next((x.resolve(strict=True) for x in candidates
                   if (x/"libpython3.12.so.1.0").is_file()),None)
        KIT.require(libs is not None, "local Python library directory missing")
        helper=extracted/"tools/roadrunner-evaluation/worker_inert_stdio.py"
        identity={"scope":"wheel-bytes-only-not-transitive-host-python",
                  "wheel_sha256":ROAD_WHEEL_SHA256,"wheel_abi":ROAD_WHEEL_ABI}
        return [Path(sys.executable).resolve(strict=True),helper,local,libs],identity
    pinned=executable_copy(provider,args.provider_runtime_sha256,root)
    identity={"scope":"entrypoint-and-explicit-assets-not-transitive-runtime",
              "entrypoint_sha256":args.provider_runtime_sha256}
    if engine=="physicell-1.14.2":
        helper=extracted/"tools/physicell-evaluation/bridge_tissue_stdio.py"
        source=args.provider_data.resolve(strict=True)
        model=KIT.read_regular(source,128*1024)
        local=root/"tissue-settings.xml"
        with local.open("xb") as file:
            file.write(model)
        identity["fixture_settings_sha256"]=KIT.sha(model)
        return [Path(sys.executable).resolve(strict=True),helper,pinned,args.provider_runtime_sha256,
                local],identity
    if engine=="biogears-8.2.0":
        local=root/"biogears-work"
        local.mkdir(mode=0o700)
        if biogears_libdir is not None:
            KIT.require(sys.platform.startswith("linux") and platform.machine()=="x86_64",
                        "BioGears SDK staging requires Linux x86-64")
            toolkit=extracted/"tools/pulse-evaluation/biogears_assets.py"
            assets=load_fixed("_kit_verified_biogears_assets",toolkit)
            identity["biogears_libraries_sha256"]=assets.stage(biogears_libdir,root/"biogears-libs")
            identity["scope"]="entrypoint-and-pinned-sdk-objects-not-host-runtime"
        return [pinned,local],identity
    primary,manifest=stage_pulse_roots(args,extracted,root,two_workers,four_workers,timing_workers)
    identity["technical_asset_manifest_sha256"]=manifest
    return [pinned,*primary],identity


def pulse_staging_module(extracted):
    toolkit=extracted/"tools/pulse-evaluation/study_inputs.py"
    spec=importlib.util.spec_from_file_location("_kit_verified_study_inputs",toolkit)
    data=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(data)
    return data


def stage_pulse_roots(args,extracted,root,two_workers,four_workers=False,timing_workers=False):
    # Every private snapshot is independently checked against the same operator pin.
    count=pulse_worker_count(two_workers,four_workers,timing_workers)
    data=pulse_staging_module(extracted)
    source=args.provider_data.resolve(strict=True)
    expected=args.provider_data_sha256
    KIT.require(isinstance(expected,str) and KIT.DIGEST.fullmatch(expected)
                and KIT.sha(KIT.read_regular(source/"technical-data-manifest.json",data.MAX_ASSET))==expected,
                "unexpected operator technical-data manifest")
    names=("pulse-assets","pulse-assets-right","pulse-assets-third","pulse-assets-fourth")
    roots=[root/name for name in names[:count]]
    for local in roots:
        manifest,_=data.snapshot_data(source,local)
        KIT.require(manifest==expected,"technical data changed during private staging")
    return roots,expected


def verify_pulse_roots(extracted,roots,expected):
    data=pulse_staging_module(extracted)
    for local in roots:
        manifest,_=data.snapshot_data(local)
        KIT.require(manifest==expected,"technical data changed during private execution")


def require_panel_preflight(output,engine):
    rows=output.split(b"\n")
    panel=rows[1].split(b"\t") if len(rows)==3 and rows[2]==b"" else []
    KIT.require(engine=="pulse-4.4.0" and len(panel)==6
                and panel[:4]==[b"simumonde-fictional-exercise-panel-preflight-v1",b"pulse-4.4.0",b"2",b"2"]
                and re.fullmatch(rb"(?:[1-9]|1[0-6])",panel[4]) is not None and panel[5]==b"no-model-executed",
                "panel workers require a Pulse exercise panel")


def require_retained_bytes(path,limit,expected,label):
    # Recheck the staged private copy, not the operator's original path.
    KIT.require(KIT.sha(KIT.read_regular(path,limit))==expected,
                label+" changed during private execution")


def verify_copied_operator_inputs(root,identity):
    if "entrypoint_sha256" in identity:
        require_retained_bytes(root/"operator-provider",96*1024*1024,
                               identity["entrypoint_sha256"],"staged provider executable")
    if "fixture_settings_sha256" in identity:
        require_retained_bytes(root/"tissue-settings.xml",128*1024,
                               identity["fixture_settings_sha256"],"staged fictional settings")


def require_timing_preflight(output,engine,request):
    rows=output.split(b"\n")
    panel=rows[1].split(b"\t") if len(rows)==3 and rows[2]==b"" else []
    KIT.require(engine=="pulse-4.4.0" and request.split(b"\n",4)[1:4]==[
                b"engine\tpulse-4.4.0",b"",b"simumonde-fictional-copd-timing-panel-trajectory-v2"]
                and len(panel)==7 and panel[:3]==[
                b"simumonde-fictional-copd-timing-panel-trajectory-preflight-v2",b"pulse-4.4.0",b"2"]
                and all(re.fullmatch(rb"[1-9][0-9]{0,8}",x) for x in panel[3:6])
                and panel[-1]==b"no-model-executed",
                "three workers require an exact Pulse timing trajectory")


def native_result(binary,args,checking_fields,request,extracted,root,two_workers=False,four_workers=False,timing_workers=False):
    selected=checking_fields[1]
    count=pulse_worker_count(two_workers,four_workers,timing_workers)
    operator,identity=runtime_args(selected,args,extracted,root,two_workers,four_workers,timing_workers)
    command={1:"local-study-run-stdin",3:"local-study-run-stdin",2:"local-study-panel-two-workers-stdin",
             4:"local-study-panel-four-workers-stdin"}[count]
    output=invoke(binary,[command,*operator],request,root,
                  with_biogears="biogears_libraries_sha256" in identity)
    if selected=="pulse-4.4.0":
        roots=operator[1:]
        KIT.require(len(roots)==len(set(roots))==count,"invalid private Pulse input count")
        verify_pulse_roots(extracted,roots,identity["technical_asset_manifest_sha256"])
    verify_copied_operator_inputs(root,identity)
    if "biogears_libraries_sha256" in identity:
        toolkit=extracted/"tools/pulse-evaluation/biogears_assets.py"
        assets=load_fixed("_kit_verified_biogears_assets",toolkit)
        assets.verify_staged(root/"biogears-libs",identity["biogears_libraries_sha256"])

    result=output.split(b"\n",1)[0].decode("ascii").split("\t")
    KIT.require(result==checking_fields[:3]+["native-result","no-fallback-no-coupling"],
                "native model differs from its declared route")
    return output,identity


def run(args):
    two_workers=getattr(args,"panel_two_workers",False)
    four_workers=getattr(args,"panel_four_workers",False)
    timing_workers=getattr(args,"timing_three_workers",False)
    parallel=pulse_worker_count(two_workers,four_workers,timing_workers)>1
    KIT.require(not parallel or args.execute,"panel workers require explicit execute")
    has_native=any(getattr(args,name) is not None for name in
                   ("provider_runtime","provider_data","provider_runtime_sha256","provider_data_sha256")) or getattr(args,"biogears_libdir",None) is not None
    KIT.require(args.execute==has_native and (not args.execute or args.request is not None),
                "only an explicit execute operation accepts the selected native setup")
    manifest,blobs=KIT.check_kit(args.kit,args.kit_sha256,args.expect_revision,with_router=True)
    kit_runtime_sha=manifest["members"][KIT.ARCHIVE]["sha256"]
    with tempfile.TemporaryDirectory(prefix="simumonde-local-study-kit-") as directory:
        root=Path(directory)
        extracted=root/"kit"
        KIT.extract_fresh(extracted,blobs)
        runtime_manifest,files=INSTALL.VERIFY.verified_archive(
            extracted/KIT.ARCHIVE,kit_runtime_sha,args.expect_revision,INSTALL.VERIFY.host_libc())
        installed=root/"installed"
        INSTALL.FORMAT.write_members(installed,files,INSTALL.PACKAGE.PROGRAM)
        binary=installed/INSTALL.PACKAGE.PROGRAM
        request=None if args.request is None else KIT.read_regular(args.request,65536)
        selected=None
        provider_identity=None
        if request is None:
            output=invoke(binary,["local-study-catalog"],None,root)
            KIT.require(output.startswith(b"simumonde-fictional-study-router-catalog-v1\t"),
                        "unexpected installed model catalog")
        else:
            output=invoke(binary,["local-study-check-stdin"],request,root)
            fields=output.split(b"\n",1)[0].decode("ascii").split("\t")
            KIT.require(len(fields)==5 and fields[0]=="simumonde-fictional-study-route-v1"
                        and fields[1] in OPERATOR_INPUTS and fields[3:]==["contract-only-not-executed","no-fallback-no-coupling"],
                        "unexpected installed model declaration")
            selected=fields[1]
            if args.execute:
                if timing_workers:
                    require_timing_preflight(output,selected,request)
                elif parallel:
                    require_panel_preflight(output,selected)
                output,provider_identity=native_result(
                    binary,args,fields,request,extracted,root,two_workers,four_workers,timing_workers)
        return {"schema":"simumonde-local-study-kit-receipt-v2","revision":manifest["revision"],
                "kit_sha256":args.kit_sha256,"runtime_sha256":kit_runtime_sha,
                "program_sha256":runtime_manifest["executable_sha256"],
                "request_sha256":None if request is None else KIT.sha(request),
                "output_sha256":KIT.sha(output),"selected_engine":selected,
                "native_executed":args.execute,"provider_identity":provider_identity,"rendered_output":output.decode("ascii"),
                "includes_vendor_assets":False,"state_coupling":False,
                "clinical_validation":False,"delivery_authorized":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kit",type=Path,required=True)
    parser.add_argument("--kit-sha256",required=True)
    parser.add_argument("--expect-revision",required=True)
    parser.add_argument("--request",type=Path)
    parser.add_argument("--execute",action="store_true")
    panel=parser.add_mutually_exclusive_group()
    panel.add_argument("--panel-two-workers",action="store_true",
                       help="run a fictional Pulse panel on two private technical snapshots")
    panel.add_argument("--panel-four-workers",action="store_true",
                       help="run a fictional Pulse panel on four private technical snapshots")
    panel.add_argument("--timing-three-workers",action="store_true",
                       help="run a fictional Pulse timing trajectory on three private snapshots")
    parser.add_argument("--provider-runtime",type=Path)
    parser.add_argument("--provider-data",type=Path)
    parser.add_argument("--biogears-libdir",type=Path,help="local Linux SDK containing the three exact BioGears objects")
    parser.add_argument("--provider-runtime-sha256")
    parser.add_argument("--provider-data-sha256")
    parser.add_argument("--receipt",type=Path,help="new private receipt path")
    try:
        args=parser.parse_args()
        KIT.require(args.receipt is None or not os.path.lexists(args.receipt),
                    "private study receipt path already exists")
        report=run(args)
        body=KIT.canonical(report)
        if args.receipt is not None:
            KIT.publish_new(args.receipt,body)
        print(body.decode("ascii").strip())
    except (OSError,ValueError,TypeError,KeyError,zipfile.BadZipFile,subprocess.SubprocessError) as error:
        parser.exit(2,f"private study router kit refused: {error}\n")


if __name__=="__main__":
    main()
