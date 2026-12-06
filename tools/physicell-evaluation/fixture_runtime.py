"""Private, fixed upstream PhysiCell numerical fixture, not a medical model API."""
import hashlib
import os
from pathlib import Path
import platform
import re
import shutil
import signal
import stat
import subprocess
import sys
import xml.etree.ElementTree as ET

REVISION="dbd3499250141b27600e91e501c54c46f68f2763"
CONFIG_SHA="0a5a738ead1fe32fc0e0167bff8c74de8cc25fa64111ca83248c802d2b2354b4"
SCOPE="upstream-fictional-tissue-fixture-only"
SHA=re.compile(r"[0-9a-f]{64}")
CONFIG_MAX=128*1024
BINARY_MAX=96*1024*1024
FILE_LIMIT=8*1024*1024
SEED=83
DATES=(0,60,120)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(body):
    return hashlib.sha256(body).hexdigest()


def read_regular(path, maximum, expected=None):
    info=path.lstat()
    require(stat.S_ISREG(info.st_mode) and 0<info.st_size<=maximum,"expected bounded regular fixture file")
    flags=os.O_RDONLY | getattr(os,"O_NOFOLLOW",0) | getattr(os,"O_BINARY",0)
    with os.fdopen(os.open(path,flags),"rb") as file:
        fd=os.fstat(file.fileno())
        require((fd.st_dev,fd.st_ino,fd.st_size)==(info.st_dev,info.st_ino,info.st_size),
                "object changed before opening")
        body=file.read(maximum+1)
    require(len(body)==info.st_size and (expected is None or sha(body)==expected),
            "object bytes do not match approved identity")
    return body


def fixed_settings(raw):
    return settings_for_case(raw,SEED,DATES[-1])


def settings_for_case(raw, seed, horizon):
    from authored_tissue import HORIZONS,SEED_MAX
    require(type(seed) is int and 1<=seed<=SEED_MAX and type(horizon) is int and horizon in HORIZONS,
            "unsupported fixed-fixture numerical controls")
    require(0<len(raw)<=CONFIG_MAX and sha(raw)==CONFIG_SHA and b"<!DOCTYPE" not in raw
            and b"<!ENTITY" not in raw,"unsupported vendor configuration")
    root=ET.fromstring(raw)
    require(root.tag=="PhysiCell_settings","wrong vendor configuration root")
    knobs={"overall/max_time":str(horizon),"parallel/omp_num_threads":"1",
           "save/full_data/interval":str(DATES[1]),"save/SVG/enable":"false","options/random_seed":str(seed)}
    for path,text in knobs.items():
        fields=root.findall(path)
        require(len(fields)==1,"missing fixed execution setting")
        fields[0].text=text
    position_file=root.find("initial_conditions/cell_positions")
    # The upstream executable receives only literal, fixture-owned relative names.
    require(root.findtext("save/folder")=="output" and root.findtext("domain/use_2D")=="true"
            and position_file is not None and position_file.get("enabled")=="false",
            "sample would request an unsupported input or output location")
    return ET.tostring(root,encoding="utf-8")


def run_once(binary, settings, root):
    require(sys.platform=="linux" and platform.machine()=="x86_64","local fixture currently tested on Linux x86-64 only")
    limit=shutil.which("prlimit",path=os.defpath)
    require(limit is not None,"standard Linux prlimit is required for this optional fixture")
    root.mkdir(mode=0o700)
    output=root/"output"
    output.mkdir(mode=0o700)
    (root/"settings.xml").write_bytes(settings)
    program=root/"heterogeneity"
    program.write_bytes(binary)
    program.chmod(0o500)
    env={"LC_ALL":"C","PATH":os.defpath,"HOME":str(root),"TMPDIR":str(root),"OMP_NUM_THREADS":"1"}
    cmd=[limit,"--cpu=30","--fsize="+str(FILE_LIMIT),"--",program,"settings.xml"]
    with (root/"stdout").open("xb") as out, (root/"stderr").open("xb") as err:
        proc=subprocess.Popen(cmd,cwd=root,stdin=subprocess.DEVNULL,stdout=out,stderr=err,
                              env=env,start_new_session=True)
        try:
            code=proc.wait(timeout=45)
        except BaseException:
            try:
                os.killpg(proc.pid,signal.SIGKILL)
            except ProcessLookupError:
                pass
            proc.wait()
            raise
    require(code==0 and (root/"stderr").stat().st_size==0,"upstream fictional fixture did not complete")
    require((root/"settings.xml").read_bytes()==settings and sha(program.read_bytes())==sha(binary),
            "upstream fixture changed approved execution inputs")
    return output
