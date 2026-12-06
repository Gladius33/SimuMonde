#!/usr/bin/env python3
"""Compare the explicitly selected quiet Pulse driver via stdin and authenticated loopback."""
import hashlib
from http.client import HTTPConnection
import json
from pathlib import Path
import secrets
from shlex import quote
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory
from concurrent.futures import ThreadPoolExecutor

CONTENT = "application/vnd.simumonde.scenario+tsv"
PREFIX = "/v1/synthetic/pulse-4.4.0/"
BINS = tuple(str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)

def rows(raw):
    return [s.split("\t") for s in raw.decode("ascii").splitlines()]

def pipe(argv, cwd, payload=None):
    value=subprocess.run(argv, cwd=cwd, input=payload, capture_output=True, timeout=145, check=True)
    need(not value.stderr, "unexpected model diagnostic")
    return value.stdout

def plan(profile, grid, posture):
    lines=("simumonde-synthetic-quiet-respiratory-grid-v1", "\t".join(("profile",*profile)),
           "posture\t"+posture, *("sample-ms\t"+x for x in grid), "")
    return "\n".join(lines).encode("ascii")

def exercise(pulse,data,rust,p,g):
    payload=plan(p,g,"unspecified")
    neutral=b"\n".join((b"simumonde-fictional-experiment-v1",payload.split(b"\n")[1],
                        b"model\tquiet-respiratory-grid-v1",*payload.split(b"\n")[2:]))
    with TemporaryDirectory(prefix="simumonde-shared-quiet-") as work:
        root=Path(work)
        journal=root/"native-calls"
        tracked=root/"tracked-probe"
        tracked.write_text(
            "#!/bin/sh\n"
            f"printf '%s\\n' \"$1\" >> {quote(str(journal))}\n"
            f"exec {quote(pulse)} \"$@\"\n", encoding="ascii",
        )
        tracked.chmod(0o700)
        token=secrets.token_hex(16)
        declaration=pipe([rust,"study-catalog","declared"],work)
        catalog=pipe([rust,"study-catalog","configured",pulse,data],work)
        need(catalog.startswith(declaration) and b"native-optional-driver\tquiet-respiratory-grid\tinstalled-contract-verified\n" in catalog,
             "declared and configured catalogs did not distinguish the optional driver")
        readiness=(
            b"simumonde-native-study-readiness-v1\tpulse-4.4.0\tquiet-respiratory-grid\t"
            b"quiet-respiratory-grid\tnative-contract-verified\tno-model-executed\n"
        )
        with subprocess.Popen([rust,"serve-local","pulse-4.4.0","0","7",tracked,data],
                              cwd=work,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE) as server:
            try:
                server.stdin.write(token.encode("ascii")+b"\n")
                server.stdin.close()
                with ThreadPoolExecutor(max_workers=1) as pool:
                    future=pool.submit(server.stdout.readline)
                    try:
                        name,address=future.result(timeout=5).decode("ascii").strip().split("\t")
                    except Exception:
                        server.kill()
                        raise
                host,port=address.split(":")
                need((name,host)==("simumonde-local-http-v1","127.0.0.1"),"not loopback")
                def http(suffix,body=payload,authenticate=True):
                    headers={"Host":address,"Content-Type":CONTENT}
                    if authenticate:
                        headers["Authorization"]="Bearer "+token
                    conn=HTTPConnection(host,int(port),timeout=145)
                    try:
                        conn.request("POST",PREFIX+suffix,body,headers)
                        reply=conn.getresponse()
                        return reply.status,reply.read(16385)
                    finally:
                        conn.close()
                need(http("check",authenticate=False)==(403,b"simumonde-request-error-v1\ttoken-required\n"),"loopback authentication missing")
                direct_check=pipe([rust,"request-stdin","check","pulse-4.4.0"],work,payload)
                need(http("check")== (200,direct_check) and not journal.exists(),"declared check ran a provider")
                need(http("check",neutral)==(200,direct_check) and not journal.exists(),
                     "neutral preflight differs or entered provider")
                bad=plan(p,g,"seated")
                need(http("run",bad)==(422,b"simumonde-request-error-v1\tunsupported-posture\n")
                     and not journal.exists(),"unmodeled posture reached provider")
                need(http("study-check")== (200,readiness),"wrong installed driver status")
                need(journal.read_text().splitlines()==["--respiratory-quiet-contract"],
                     "installed check entered the native timeline")
                with ThreadPoolExecutor(max_workers=3) as pool:
                    native=pool.submit(pipe,[pulse,"--respiratory-quiet-grid",data,*p,"unspecified",*g],work)
                    stdio=pool.submit(pipe,[rust,"request-stdin","run","pulse-4.4.0",pulse,data],work,payload)
                    legacy=pool.submit(pipe,[rust,"quiet-respiratory-grid-stdin","run","pulse-4.4.0",pulse,data],work,payload)
                    code,result=http("run")
                    need(code==200 and result==stdio.result()==legacy.result(),"explicit transports differ")
                    source=rows(native.result())
                with ThreadPoolExecutor(max_workers=1) as pool:
                    neutral_stdio=pool.submit(pipe,[rust,"request-stdin","run","pulse-4.4.0",pulse,data],work,neutral)
                    need(http("run",neutral)==(200,result) and neutral_stdio.result()==result,
                         "neutral transport does not match the typed run")
                need(journal.read_text().splitlines()==["--respiratory-quiet-contract","--respiratory-quiet-contract",
                                                         "--respiratory-quiet-grid","--respiratory-quiet-contract",
                                                         "--respiratory-quiet-grid"],"unexpected provider execution")
                need(server.wait(timeout=5)==0 and not server.stderr.read(),"unclean loopback shutdown")
            finally:
                if server.poll() is None:
                    server.kill()
    received=rows(result)
    need(received[0][-3:]==["posture-unspecified","instantaneous-modeled-values","clinical-use-unsupported"],
         "unexpected scope")
    need(received[-1]==source[-1]==["complete",g[-1]],"changed final time")
    need(len(received)==len(g)+3 and len(source)==len(g)+2,"wrong row count")
    for at,x,y in zip(g,received[2:-1],source[1:-1],strict=True):
        need(len(x)==5 and len(y)==6 and x[0]==y[1]==at,"wrong sample")
        need([struct.pack(">d",float(v)) for v in x[1:]]
             ==[struct.pack(">d",float(v)) for v in y[2:]],"not the native measurements")
    return {"case":p[0],"observations":len(g),"terminal_ms":int(g[-1]),
            "sha256":hashlib.sha256(result).hexdigest(),"native_value_checks":len(g)*4}
if __name__=="__main__":
    pulse,data,rust=BINS
    of=[exercise(pulse,data,rust,("female","21","1.65","66"),("0","10000","30000","60000","90000","120000")),
        exercise(pulse,data,rust,("male","23","1.75","79"),("0","10000","20000","30000","60000","90000","120000"))]
    print(json.dumps({"schema":"simumonde-shared-quiet-grid-installed-v1","cases":of,
        "authenticated_loopback_equals_stdio_and_direct":True,"seated_posture_refused_before_native":True,
        "neutral_equals_typed_and_requires_explicit_pulse":True,
        "readiness_checks_only_native_contract":True,"clinical_validation":False,
        "native_binary_sha256":hashlib.sha256(Path(pulse).read_bytes()).hexdigest(),
        "rust_binary_sha256":hashlib.sha256(Path(rust).read_bytes()).hexdigest()},sort_keys=True))
