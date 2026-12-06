"""Optional OSP transport reference for pinned, anonymous upstream fixtures."""
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile

from private_osp_runtime import LIBRARIES, MEMBER_LIMIT, PACKAGE_SHA256, require, verified_file
from native_transport_worker import WIRE_LIMIT

UPSTREAM_REVISION = "a83d48c181038ad303bb63d952e864dc68e03dbc"
FIXTURES = {
    "case-01": ("PKModelCoreCaseStudy_01.xml", "6a8b8155a5a9e14c54248f9c142050bb1291b2f4a14fd5367ab95189f4415a8d"),
    "case-02": ("PKModelCoreCaseStudy_02.xml", "99b622f803fee47a6709edd0032f2ff366dc2b44d4ee1469309401140a5fda90"),
}
FIXTURE_LIMIT = 64 * 1024


def canonical(value):
    return (json.dumps(value,separators=(",",":"),sort_keys=True,allow_nan=False)+"\n").encode("ascii")


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def verified_bytes(path, limit, expected):
    with verified_file(path, limit, expected) as item:
        bytes_read = item.read(limit+1)
    require(0 < len(bytes_read) <= limit and sha(bytes_read)==expected, "pinned source changed")
    return bytes_read


def collect_native(runtime, fixtures):
    require(sys.platform=="linux" and platform.machine()=="x86_64", "local native reference is Linux x86-64 only")
    # Fully verify both XML files before making any model eligible for execution.
    inputs = {key:verified_bytes(fixtures/name,FIXTURE_LIMIT,digest) for key,(name,digest) in FIXTURES.items()}
    dependencies = {key:verified_bytes(runtime/key,MEMBER_LIMIT,digest) for key,digest in LIBRARIES.items()}
    worker = Path(__file__).with_name("native_transport_worker.py").resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="simumonde-osp-transport-") as work:
        root = Path(work)
        for key, raw in dependencies.items():
            (root/key).write_bytes(raw)
            (root/key).chmod(0o500)
        output = {}
        env={"LD_LIBRARY_PATH":str(root),"LC_ALL":"C","PATH":os.defpath,"HOME":str(root),"TMPDIR":str(root)}
        for key, raw in inputs.items():
            xml = root / (key+".xml")
            xml.write_bytes(raw)
            xml.chmod(0o400)
            stdout, stderr = root/(key+".result"), root/(key+".diagnostic")
            with stdout.open("xb") as out, stderr.open("xb") as err:
                proc=subprocess.run([sys.executable,"-I",str(worker),str(root),str(xml)],cwd=root,
                                    env=env,stdin=subprocess.DEVNULL,stdout=out,stderr=err,
                                    timeout=20,check=False)
            require(proc.returncode==0 and stderr.stat().st_size==0, "native transport worker did not complete")
            require(0 < stdout.stat().st_size < WIRE_LIMIT, "empty or oversized native response")
            output[key]=stdout.read_bytes()
            require(all(sha((root/n).read_bytes())==expected for n,expected in LIBRARIES.items())
                    and sha(xml.read_bytes())==FIXTURES[key][1], "native worker changed pinned inputs")
    return output


def unique_object(pairs):
    out={}
    for key,value in pairs:
        require(key not in out,"duplicate transport key")
        out[key]=value
    return out


def evaluate(raw):
    """Independently verify the sampled conservation and observer identities."""
    import math
    import struct
    from fractions import Fraction
    from native_transport_worker import STATE_IDS, OBSERVER_IDS, SAMPLE_COUNT
    require(isinstance(raw,bytes) and 0 < len(raw) < WIRE_LIMIT and raw.isascii(),
            "invalid native transport result size")
    try:
        measured=json.loads(raw,object_pairs_hook=unique_object)
    except RecursionError as error:
        raise ValueError("invalid native transport nesting") from error
    require(isinstance(measured,dict) and set(measured)=={"dates","states","observers","tolerances_reduced"}
            and measured["tolerances_reduced"] is False, "native transport shape or tolerances changed")

    def scalar(value):
        return type(value) in (int,float) and 0 <= value <= 1440 and math.isfinite(value)

    dates=measured["dates"]
    require(isinstance(dates,list) and len(dates)==SAMPLE_COUNT and all(map(scalar,dates)),
            "incomplete native transport grid")
    # The vendor fixture defines 240 uniformly spaced dates on [0,1440],
    # plus a separately requested sample at the abstract event boundary t=10.
    exact_grid=sorted([Fraction(1440*i,239) for i in range(240)]+[Fraction(10)])
    require(len(exact_grid)==SAMPLE_COUNT and all(x<y for x,y in zip(dates,dates[1:]))
            and all(abs(got-float(target))<=2e-12 for got,target in zip(dates,exact_grid,strict=True))
            and dates[0]==0 and dates[2]==10 and dates[-1]==1440, "native model returned a different grid")

    def checked_series(group, identifiers):
        ids={str(i) for i in identifiers}
        require(isinstance(group,dict) and set(group)==ids,"native quantity inventory differs")
        expanded={}
        for identifier, seq in group.items():
            require(isinstance(seq,list) and len(seq) in (1,SAMPLE_COUNT) and all(map(scalar,seq)),
                    "nonfinite or incomplete native quantity")
            expanded[identifier]=seq if len(seq)==SAMPLE_COUNT else seq*SAMPLE_COUNT
        return expanded

    states=checked_series(measured["states"],STATE_IDS)
    observers=checked_series(measured["observers"],OBSERVER_IDS)
    before, after = 26.5, 36.5
    totals=[math.fsum(states[str(i)][j] for i in STATE_IDS) for j in range(SAMPLE_COUNT)]
    residual=max(abs(total-(before if t<=10 else after))
                 for t,total in zip(dates,totals,strict=True))
    require(residual<=1e-10,"transport mass-balance deviation")
    ratio=max(abs(a*0.5-b) for a,b in zip(states["3"],observers["7"],strict=True))
    require(ratio<=1e-10,"independent observer identity deviation")
    require(canonical(measured)==raw,"noncanonical native transport trace")
    # Identity of normalized bytes retains zero spellings/signs, ordering and complete columns.
    series_bits=struct.pack(f"!{len(dates)}d",*dates)
    for ids, key in ((STATE_IDS,"states"),(OBSERVER_IDS,"observers")):
        for i in ids:
            seq=measured[key][str(i)]
            series_bits+=struct.pack(f"!I{len(seq)}d",len(seq),*seq)
    return {
        "sample_count":SAMPLE_COUNT,"state_count":len(STATE_IDS),"observer_count":len(OBSERVER_IDS),
        "native_trace_sha256":sha(raw),"sample_bits_sha256":sha(series_bits),
        "mass_rows_checked":len(totals),"observer_rows_checked":SAMPLE_COUNT,
        "max_mass_residual_model_units":residual,"max_observer_residual_model_units":ratio,
        "time_unit":"native-model-time-unspecified","quantity_unit":"native-model-quantity-unspecified",
        "event_boundary_sample_is_pre_event":True,
    }
