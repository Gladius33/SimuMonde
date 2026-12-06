"""Materialize only the selected Git objects of one pinned numerical reference build."""
import hashlib
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess

from project_trace import require

MSL="6626538a236a34a390655b55d5e8c906bfe31772"
PHYSIO="0ef8b5848b8bd08912a1713d0641b6bb03c3e3b2"
CHEMICAL="5645573fced862430b7b598b4d7ec1a39c7aa0fa"
MODEL="Physiolibrary.Fluid.Examples.Windkessel_4element"
SHA=re.compile(rb"[0-9a-f]{40}\Z")
TREE_LIMIT=8*1024**2
BLOB_LIMIT=20*1024**2
TOTAL_LIMIT=160*1024**2
FILE_LIMIT=20000


def git_command(repo,*args):
    git=shutil.which("git",path=os.defpath) or shutil.which("git")
    require(git is not None,"standard git required to materialize pinned sources")
    return [git,"--no-replace-objects","-C",str(repo.resolve(strict=True)),*args]


def git_env():
    env={"PATH":os.defpath,"LC_ALL":"C","GIT_CONFIG_NOSYSTEM":"1",
         "GIT_CONFIG_GLOBAL":os.devnull,"GIT_NO_LAZY_FETCH":"1","GIT_TERMINAL_PROMPT":"0"}
    for key in ("SystemRoot","WINDIR","TEMP","TMP"):
        if os.name=="nt" and key in os.environ:
            env[key]=os.environ[key]
    return env


def selected_tree(repo,revision,prefixes):
    require(type(revision) is str and SHA.fullmatch(revision.encode("ascii")),"expected one pinned source revision")
    commit=subprocess.check_output(git_command(repo,"rev-parse","--verify",revision+"^{commit}"),env=git_env(),timeout=20)
    require(commit.strip().decode("ascii")==revision,"source revision does not name one exact commit")
    raw=subprocess.check_output(git_command(repo,"ls-tree","-r","-z",revision,"--",*prefixes),
                                env=git_env(),timeout=25)
    require(0<len(raw)<=TREE_LIMIT and raw.endswith(b"\0"),"invalid or empty pinned source tree")
    entries=[]
    seen=set()
    for entry in raw[:-1].split(b"\0"):
        meta,path=entry.split(b"\t",1)
        mode,kind,oid=meta.split(b" ")
        name=path.decode("utf-8")
        item=PurePosixPath(name)
        require(len(entries)<FILE_LIMIT and mode in (b"100644",b"100755") and kind==b"blob"
                and SHA.fullmatch(oid) and not item.is_absolute() and item.as_posix()==name
                and all(part not in ("",".","..") for part in item.parts) and "\\" not in name
                and name not in seen
                and any(name==p or name.startswith(p+"/") for p in prefixes),
                "unexpected pinned source member or type")
        seen.add(name)
        entries.append((item,oid))
    return entries


def materialize(repo,revision,prefixes,root):
    entries=selected_tree(repo,revision,prefixes)
    root.mkdir(mode=0o700)
    total=0
    with subprocess.Popen(git_command(repo,"cat-file","--batch"),env=git_env(),stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE,stderr=subprocess.DEVNULL) as reader:
        assert reader.stdin is not None and reader.stdout is not None
        try:
            for path,oid in entries:
                reader.stdin.write(oid+b"\n")
                reader.stdin.flush()
                fields=reader.stdout.readline(128).split()
                require(len(fields)==3 and fields[:2]==[oid,b"blob"],"unexpected pinned source object")
                length=int(fields[2])
                require(0<=length<=BLOB_LIMIT and total+length<=TOTAL_LIMIT,"pinned source size bound exceeded")
                blob=reader.stdout.read(length)
                end=reader.stdout.read(1)
                require(len(blob)==length and end==b"\n"
                        and hashlib.sha1(f"blob {length}\0".encode()+blob).hexdigest().encode()==oid,
                        "pinned source bytes differ from Git object")
                dest=root.joinpath(*path.parts)
                dest.parent.mkdir(mode=0o700,parents=True,exist_ok=True)
                with dest.open("xb") as file:
                    file.write(blob)
                total+=length
            reader.stdin.close()
            require(reader.wait(timeout=10)==0,"pinned source reader did not exit normally")
        except BaseException:
            if reader.poll() is None:
                reader.kill()
            raise
    return {"revision":revision,"files":len(entries),"bytes":total}


def sources(args,root):
    library=materialize(args.msl,MSL,("Complex.mo","Modelica","ModelicaServices"),root/"msl")
    model=materialize(args.physiolibrary,PHYSIO,("Physiolibrary",),root/"physiolibrary")
    companion=materialize(args.chemical,CHEMICAL,("Chemical",),root/"chemical")
    return {"standard_library":library,"component_library":model,"required_companion_library":companion}
