"""One fixed inert ODE through a privately staged native solver, never clinical input."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import stat
import subprocess
import sys
import tempfile

from private_osp_runtime import LIBRARIES, MEMBER_LIMIT, PACKAGE_SHA256, require, verified_file

FIXTURE_SHA="f29b0a333ff71b850d3cc2c09d929c9b8fa4f2000e3b605bf728795742f22a7c"
SCHEMA="simumonde-osp-inert-ode-v1"
MODEL_LIMIT=8192
BOUND=2e-7


def unique(pairs):
    out={}
    for k,v in pairs:
        require(k not in out,"duplicate request key")
        out[k]=v
    return out


def parse_request(raw):
    require(0<len(raw)<=2048 and raw.isascii(),"invalid bounded request")
    data=json.loads(raw,object_pairs_hook=unique)
    require(isinstance(data,dict) and set(data)=={"schema","initial_amount","decay_coefficient"}
            and data["schema"]==SCHEMA,"unsupported experiment request")
    args=(data["initial_amount"],data["decay_coefficient"])
    for value,(lo,hi) in zip(args,((1,20),(.1,2)),strict=True):
        require(type(value) in (int,float)
                and lo<=value<=hi and math.isfinite(value),"invalid fictional scalar")
    return tuple(map(float,args))


def write_model(fixture,out,initial,coefficient):
    with verified_file(fixture,MODEL_LIMIT,FIXTURE_SHA) as stream:
        raw=stream.read(MODEL_LIMIT+1)
    require(hashlib.sha256(raw).hexdigest()==FIXTURE_SHA,"upstream reference changed while copying")
    replacements=((b'path="S3|Organism|A0" persistable="0" value="10"',
                   b'path="S3|Organism|A0" persistable="0" value="'+format(initial,".17g").encode()+b'"'),
                  (b'path="S3|Organism|k" persistable="0" value="0.5"',
                   b'path="S3|Organism|k" persistable="0" value="'+format(coefficient,".17g").encode()+b'"'),
                  (b'path="AbsTol" persistable="0" value="1E-10"',b'path="AbsTol" persistable="0" value="1E-13"'),
                  (b'path="RelTol" persistable="0" value="0.000001"',b'path="RelTol" persistable="0" value="1E-10"'))
    for old,new in replacements:
        require(raw.count(old)==1,"upstream reference field not found exactly once")
        raw=raw.replace(old,new)
    with out.open("xb") as file:
        file.write(raw)


def compare(raw,initial,coefficient):
    require(0<len(raw)<=8192 and raw.isascii(),"invalid native response")
    data=json.loads(raw,object_pairs_hook=unique)
    require(isinstance(data,dict) and set(data)=={"times","values"}
            and all(isinstance(data[k],list) and len(data[k])==21 for k in data),"unexpected native grid")
    errors=[]
    for i,(t,val) in enumerate(zip(data["times"],data["values"],strict=True)):
        require(type(t) in (int,float) and type(val) in (int,float)
                and math.isfinite(t) and math.isfinite(val) and val>=0
                and abs(t-i*.2)<=1e-12,"invalid native sample")
        errors.append(abs(val-initial*math.exp(-coefficient*t)))
    worst=max(errors)
    require(worst<=BOUND,"native result failed the independent arithmetic bound")
    return data,worst


def run(runtime,fixture,request):
    initial,coefficient=parse_request(request)
    require(sys.platform=="linux" and platform.machine()=="x86_64","native proof currently Linux x86-64 only")
    with tempfile.TemporaryDirectory(prefix="simumonde-osp-inert-") as work:
        root=Path(work)
        for name,expected in LIBRARIES.items():
            with verified_file(runtime/name,MEMBER_LIMIT,expected) as source:
                copied=source.read(MEMBER_LIMIT+1)
            require(hashlib.sha256(copied).hexdigest()==expected,"native file changed while copying")
            with (root/name).open("xb") as target:
                target.write(copied)
            (root/name).chmod(0o500)
        model=root/"synthetic.xml"
        write_model(fixture,model,initial,coefficient)
        env={"LD_LIBRARY_PATH":str(root),"LC_ALL":"C","PATH":os.defpath,"HOME":str(root),"TMPDIR":str(root)}
        worker=Path(__file__).with_name("native_decay_worker.py").resolve(strict=True)
        result=subprocess.run([sys.executable,"-I",str(worker),str(root),str(model)],capture_output=True,
                              cwd=root,env=env,timeout=15,check=True)
        require(not result.stderr,"unexplained native error output")
        values,worst=compare(result.stdout,initial,coefficient)
        return {"schema":SCHEMA,"scope":"synthetic-mathematical-reference-only",
                "provider":"osp-simmodel-native","input_sha256":hashlib.sha256(request).hexdigest(),
                "archive_sha256":PACKAGE_SHA256,"upstream_fixture_sha256":FIXTURE_SHA,
                "generated_input_sha256":hashlib.sha256(model.read_bytes()).hexdigest(),
                "initial_amount":initial,"decay_coefficient":coefficient,
                "unit":"synthetic-quantity","time_unit":"synthetic-model-time",
                "maximum_absolute_numerical_error":worst,"absolute_comparison_bound":BOUND,
                "clinical_validation":False,"treatment_modeled":False,**values}


def read_request(path):
    info=path.lstat()
    require(stat.S_ISREG(info.st_mode) and 0<info.st_size<=2048,"invalid bounded request file")
    with path.open("rb") as file:
        raw=file.read(2049)
    parse_request(raw)
    return raw


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("runtime","upstream-fixture","request"):
        parser.add_argument("--"+name,type=Path,required=True)
    args=parser.parse_args()
    try:
        print(json.dumps(run(args.runtime,args.upstream_fixture,read_request(args.request)),sort_keys=True,allow_nan=False))
    except (OSError,ValueError,TypeError,subprocess.SubprocessError) as error:
        parser.exit(2,f"OSP experiment refused: {error}\n")


if __name__=="__main__":
    main()
