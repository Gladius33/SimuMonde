#!/usr/bin/env python3
"""Compare optional native and Rust quiet-grid snapshots on two fictitious profiles."""
import hashlib, json, pathlib, struct, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
app,data,rust,cwd=(str(pathlib.Path(s).resolve(strict=True)) for s in sys.argv[1:])
def run(argv,raw=None):
    return subprocess.run(argv,input=raw,capture_output=True,timeout=140,cwd=cwd,check=False)
def bits(v):return struct.pack(">d",float(v))
def doc(p,times,pose="unspecified"):
    return ("\n".join(("simumonde-synthetic-quiet-respiratory-grid-v1","\t".join(("profile",*p)),
                     "posture\t"+pose,*("sample-ms\t"+t for t in times),""))).encode()
base=(rust,"quiet-respiratory-grid-stdin")
def case(p,grid):
    raw=doc(p,grid)
    accepted=run((*base,"check"),raw)
    assert accepted.returncode==0 and not accepted.stderr and b"no-model-executed" in accepted.stdout
    with ThreadPoolExecutor(2) as pool:
        a=pool.submit(run,(*base,"run","pulse-4.4.0",app,data),raw)
        b=pool.submit(run,(app,"--respiratory-quiet-grid",data,*p,"unspecified",*grid))
    A,B=(j.result() for j in (a,b))
    for j in (A,B):assert not j.returncode and not j.stderr,(j.returncode,j.stderr,j.stdout[:170])
    l,r=([x.split("\t") for x in z.stdout.decode().splitlines()] for z in (A,B))
    assert l[0][-3:]==["posture-unspecified","instantaneous-modeled-values","clinical-use-unsupported"]
    assert l[-1]==r[-1]==["complete",grid[-1]]
    assert len(l)==len(grid)+3 and len(r)==len(grid)+2
    for at,x,y in zip(grid,l[2:-1],r[1:-1],strict=True):
        assert len(x)==5 and len(y)==6 and x[0]==y[1]==at
        assert list(map(bits,x[1:]))==list(map(bits,y[2:])),(x,y)
    return {"case":p[0],"verified_rows":len(grid),"native_api_exact_fields":4*len(grid),
            "terminal_ms":int(grid[-1]),"api_sha256":hashlib.sha256(A.stdout).hexdigest(),
            "native_sha256":hashlib.sha256(B.stdout).hexdigest()}
f=("female","21","1.65","66"); male=("male","23","1.75","79")
grid=["0","10000","30000","60000","90000","120000"]
no_path="/no-provider-root-should-be-opened"
for args, raw, expected in (
    ((*base,"run","pulse-4.4.0",no_path,no_path),doc(f,grid,"seated"),b"unsupported-posture"),
    ((*base,"check"),doc(f,grid[:-1]+["120020"]),b"invalid-quiet-grid"),
    ((*base,"run","biogears-8.2.0",no_path,no_path),doc(f,grid),b"unsupported-provider-or-invocation"),
    ((*base,"run","pulse-4.4.0",no_path,no_path),doc(f,grid),b"native-unavailable"),
):
    out=run(args,raw)
    assert out.returncode==2 and not out.stdout and out.stderr.endswith(expected+b"\n"),(out.returncode,out.stdout,out.stderr)
out=[case(f,grid),case(male,grid[:2]+["20000"]+grid[2:])]
print(json.dumps({"schema":"simumonde-quiet-grid-rust-draft-witness-v1","cases":out,
                  "explicit_unsupported_posture_and_provider":True,"clinical_validation":False,
                  "experimental_protocol_reproduced":False,"exact_restoration_claim":False,
                  "binary_sha256":{"pulse":hashlib.sha256(pathlib.Path(app).read_bytes()).hexdigest(),
                                 "rust":hashlib.sha256(pathlib.Path(rust).read_bytes()).hexdigest()}},sort_keys=True))
