#!/usr/bin/env python3
"""Verify a pinned private P01 binary pair against an operator-supplied GNU library set."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import stat
import subprocess
import sys
import tempfile

from p01_linux_elf_abi import EXPECTED_LOADER, RENDER_LIMIT, check_closure, parse, require

DYNAMIC_OBJECTS = (EXPECTED_LOADER,"libc.so.6","libm.so.6","libstdc++.so.6","libgcc_s.so.1")
MANIFEST_SCHEMA = "simumonde-p01-linux-gnu-library-set-v1"
SHA = re.compile(r"[0-9a-f]{64}")
FILE_LIMIT = 128 * 1024 * 1024
MANIFEST_LIMIT = 8192


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def unique_object(items):
    result={}
    for key,value in items:
        require(key not in result,"duplicate library manifest key")
        result[key]=value
    return result


def read_checked(path, limit, digest):
    require(isinstance(digest,str) and SHA.fullmatch(digest),"expected independently trusted SHA-256")
    path=path.resolve(strict=True)
    file=path.lstat()
    require(stat.S_ISREG(file.st_mode) and 0<file.st_size<=limit,"expected bounded regular input file")
    flags=os.O_RDONLY | getattr(os,"O_NOFOLLOW",0) | getattr(os,"O_BINARY",0)
    with os.fdopen(os.open(path,flags),"rb") as stream:
        fd=os.fstat(stream.fileno())
        require((file.st_dev,file.st_ino,file.st_size)==(fd.st_dev,fd.st_ino,fd.st_size),
                "input file changed before opening")
        body=stream.read(limit+1)
    require(len(body)==file.st_size and sha(body)==digest,"input bytes do not match approved SHA-256")
    return body


def bundle(args):
    manifest_bytes=read_checked(args.library_manifest,MANIFEST_LIMIT,args.manifest_sha256)
    m=json.loads(manifest_bytes,object_pairs_hook=unique_object)
    require(isinstance(m,dict) and set(m)=={"schema","objects"} and m["schema"]==MANIFEST_SCHEMA
            and isinstance(m["objects"],dict) and set(m["objects"])==set(DYNAMIC_OBJECTS),
            "unknown operator library-set contract")
    library_root=args.library_root.resolve(strict=True)
    require(library_root.is_dir(),"the isolated library directory does not exist")
    deps={}
    for name in DYNAMIC_OBJECTS:
        path=(library_root/name).resolve(strict=True)
        require(path.parent==library_root,"a library symlink escapes the pinned operator directory")
        deps[name]=read_checked(path,FILE_LIMIT,m["objects"][name])
    pair={"api":read_checked(args.api,FILE_LIMIT,args.api_sha256),
          "probe":read_checked(args.probe,FILE_LIMIT,args.probe_sha256)}
    return pair,deps


def stage(root, pair, deps):
    paths={}
    libraries=root/"libraries"
    libraries.mkdir(mode=0o700)
    for name,data in pair.items():
        path=root/name
        path.write_bytes(data)
        path.chmod(0o500)
        paths[name]=path
    for name,data in deps.items():
        path=libraries/name
        path.write_bytes(data)
        path.chmod(0o500)
    return paths,libraries


def validate_runtime(paths,libraries):
    require(sys.platform=="linux" and platform.machine()=="x86_64","requires a GNU x86-64 Linux inspector")
    readelf=shutil.which("readelf",path=os.defpath)
    require(readelf is not None,"GNU readelf unavailable")
    external={"PATH":os.defpath,"LC_ALL":"C"}
    def inspect(path):
        fields=[]
        for flag in ("--file-header","--dynamic","--version-info"):
            p=subprocess.run([readelf,"--wide",flag,path],stdin=subprocess.DEVNULL,
                             capture_output=True,env=external,timeout=10,check=True)
            require(not p.stderr and 0<len(p.stdout)<=RENDER_LIMIT,"unexpected ELF inspection response")
            fields.append(p.stdout.decode("ascii"))
        return parse(*fields)
    targets={name:inspect(path) for name,path in paths.items()}
    objects={name:inspect(libraries/name) for name in DYNAMIC_OBJECTS}
    require(all(not elf.soname for elf in targets.values()),"expected two executables, not shared libraries")
    return check_closure(targets,objects)


def arguments(parser):
    for name in ("api","probe","library-root","library-manifest"):
        parser.add_argument("--"+name,type=Path,required=True)
    for name in ("api-sha256","probe-sha256","manifest-sha256"):
        parser.add_argument("--"+name,required=True)


def abi_report(args, pair, deps):
    with tempfile.TemporaryDirectory(prefix="simumonde-p01-elf-abi-") as directory:
        root=Path(directory)
        paths,libraries=stage(root,pair,deps)
        report=validate_runtime(paths,libraries)
    return {"schema":"simumonde-p01-linux-abi-namespace-report-v1",
            "scope":"static-gnu-elf-version-namespace-coverage-only",
            "abi":"x86_64-linux-gnu","library_manifest_sha256":args.manifest_sha256,
            "targets_sha256":{name:sha(content) for name,content in pair.items()},
            "object_checks":report,"loaded_or_executed_targets":False,
            "tested_operating_system":False,"includes_vendor_assets":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    arguments(parser)
    args=parser.parse_args()
    try:
        pair,deps=bundle(args)
        result=abi_report(args,pair,deps)
        print(json.dumps(result,sort_keys=True,allow_nan=False))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError) as error:
        parser.exit(2,f"private ABI check refused: {error}\n")


if __name__=="__main__":
    main()
