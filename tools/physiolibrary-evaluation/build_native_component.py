#!/usr/bin/env python3
"""Build a private fixed educational component using externally pinned tools and sources."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import re
import runpy
import shutil
import stat
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile

from pinned_build_inputs import MODEL, sources
from project_trace import MAX_CSV, MAX_LOG, MAX_XML, direct_outlet, require, write_projection

VERSION=b"OpenModelica 1.27.2"
BASE=Path(__file__).resolve().parent
load_component=runpy.run_path(str(BASE/"run-component.py"))
MAX_FMU=load_component["MAX_FMU_BYTES"]
MAX_EXEC=32*1024**2
INSPECT=load_component["copy_and_inspect"]


def read(path,maximum):
    info=path.lstat()
    require(stat.S_ISREG(info.st_mode) and 0<info.st_size<=maximum,"expected bounded private artifact")
    with path.open("rb") as stream:
        raw=stream.read(maximum+1)
    require(len(raw)==info.st_size and 0<len(raw)<=maximum,"unexpected private artifact length")
    return raw


def hash_bytes(raw):
    return sha256(raw).hexdigest()


def variables(tool_home,scratch):
    home=scratch/"home"
    home.mkdir(mode=0o700)
    env={"OPENMODELICAHOME":str(tool_home),"HOME":str(home),"TMPDIR":str(scratch),
         "PATH":str(tool_home/"bin")+os.pathsep+os.defpath,"LC_ALL":"C",
         "GIT_TERMINAL_PROMPT":"0","OMP_NUM_THREADS":"1"}
    for key in ("LD_LIBRARY_PATH","LIBRARY_PATH","CMAKE_LIBRARY_PATH"):
        if key in os.environ:
            env[key]=os.environ[key]
    return env


def run(argv,folder,env,log,maximum=MAX_LOG):
    with log.open("xb") as file:
        subprocess.run(argv,cwd=folder,env=env,stdin=subprocess.DEVNULL,stdout=file,stderr=subprocess.STDOUT,
                       timeout=180,check=True)
    return read(log,maximum)


def modelica_script(root,part):
    libs=("msl/Complex.mo","msl/ModelicaServices/package.mo","msl/Modelica/package.mo",
          "chemical/Chemical/package.mo","physiolibrary/Physiolibrary/package.mo")
    paths=[str(root/path) for path in libs]
    require(all(all(32<=ord(c)<127 for c in value) for value in paths),"unsupported temporary library path")
    base=['setCommandLineOptions("--std=3.4");']+[
        f"loadFile({json.dumps(path)},uses=false);" for path in paths
    ]+['getErrorString();','setCompiler("gcc");','setCXXCompiler("g++");']
    if part=="direct":
        base.append(f'simulate({MODEL},startTime=0.0,stopTime=5.0,numberOfIntervals=250,tolerance=1e-10,outputFormat="csv",variableFilter="time|pressureMeasure.pressure|resistance.volumeFlowRate|resistance.q_in.p|resistance.q_out.p",fileNamePrefix="wind-direct");')
    elif part=="fmi":
        base.extend(['setCommandLineOptions("--fmiFlags=s:cvode --fmuRuntimeDepends=modelica");',
                     f'buildModelFMU({MODEL},version="2.0",fmuType="cs",fileNamePrefix="Windkessel_4element",platforms={{"static"}});'])
    else:
        raise ValueError("unapproved fixed native build operation")
    return ("\n".join([*base,"getErrorString();"])+"\n").encode("ascii")


def build(args,root):
    require(sys.platform=="linux" and platform.machine()=="x86_64","native proof targets Linux x86-64")
    require(re.fullmatch(r"[a-f0-9]{64}",args.expect_compiler_sha256),"expected trusted compiler SHA-256")
    compiler=args.compiler.resolve(strict=True)
    payload=read(compiler,MAX_EXEC)
    require(hash_bytes(payload)==args.expect_compiler_sha256,"wrong trusted compiler bytes")
    pinned=root/"omc"
    with pinned.open("xb") as file:
        file.write(payload)
    pinned.chmod(0o500)
    tool_home=args.tool_home.resolve(strict=True)
    require(tool_home.is_dir(),"expected explicit installed compiler tool directory")
    env=variables(tool_home,root)
    require(run([pinned,"--version"],root,env,root/"compiler-version.log").strip()==VERSION,
            "unsupported exact native toolchain version")
    records=sources(args,root)
    direct,export=root/"direct",root/"export"
    direct.mkdir(mode=0o700)
    export.mkdir(mode=0o700)
    for folder,part in ((direct,"direct"),(export,"fmi")):
        script=folder/"fixed-build.mos"
        script.write_bytes(modelica_script(root,part))
        log=run([pinned,script],folder,env,folder/"compile.log",4*1024**2)
        require(not any(line.startswith(b"Error:") for line in log.splitlines()),"native compiler reported an error")
    executable=direct/"wind-direct"
    raw_direct=read(direct/"wind-direct_res.csv",MAX_CSV)
    initialise=read(direct/"wind-direct_init.xml",MAX_XML)
    runtime=run([executable,"-output=veins.pressure_start","-r=repeat.csv"],direct,env,direct/"runtime.log")
    require(raw_direct==read(direct/"repeat.csv",MAX_CSV),"direct native repeat did not produce identical observations")
    outlet=direct_outlet(initialise,runtime)
    projected=write_projection(raw_direct,"direct",outlet)
    fmu=export/"Windkessel_4element.fmu"
    artifact=read(fmu,MAX_FMU)
    digest=hash_bytes(artifact)
    INSPECT(fmu,root/"checked-native.fmu",digest)
    require(hash_bytes(read(pinned,MAX_EXEC))==args.expect_compiler_sha256,"compiler changed during build")
    result={"compiler_version":VERSION.decode(),"compiler_sha256":args.expect_compiler_sha256,
            "source_records":records,"model":MODEL,
            "direct_executable_sha256":hash_bytes(read(executable,MAX_EXEC)),
            "direct_projection_sha256":hash_bytes(projected),"direct_repeat_byte_identical":True,
            "numeric_regression_already_qualified":False,"clinical_validation":False,
            "reproducible_export_archive_bytes_claimed":False,"vendor_artifacts_distributed":False}
    return result,{"direct.csv":raw_direct,"direct-init.xml":initialise,
                  "direct-runtime.log":runtime,"Windkessel_4element.fmu":artifact}


def publish_local(destination,report,files):
    require(destination.parent.is_dir() and not os.path.lexists(destination),"output must be a fresh private directory")
    destination.mkdir(mode=0o700)
    try:
        metadata=(json.dumps(report,sort_keys=True,separators=(",",":"),allow_nan=False)+"\n").encode("ascii")
        for name,value in files.items():
            with (destination/name).open("xb") as file:
                file.write(value)
        with (destination/"private-build.json").open("xb") as file:
            file.write(metadata)
    except BaseException:
        shutil.rmtree(destination)
        raise


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for key in ("compiler","tool-home","msl","physiolibrary","chemical","output-dir"):
        parser.add_argument("--"+key,required=True,type=Path)
    parser.add_argument("--expect-compiler-sha256",required=True)
    args=parser.parse_args()
    try:
        require(args.output_dir.parent.is_dir() and not os.path.lexists(args.output_dir),"fresh private output directory required")
        with tempfile.TemporaryDirectory(prefix="simumonde-wind-pinned-build-") as work:
            facts,files=build(args,Path(work))
        report={"schema":"simumonde-private-windkessel-build-v1",**facts,"artifacts":{k:hash_bytes(v) for k,v in files.items()}}
        publish_local(args.output_dir,report,files)
        print(json.dumps(report,sort_keys=True,allow_nan=False))
    except (OSError,ValueError,TypeError,KeyError,UnicodeError,ET.ParseError,zipfile.BadZipFile,subprocess.SubprocessError) as error:
        parser.exit(2,f"private native build refused: {error}\n")


if __name__=="__main__":
    main()
