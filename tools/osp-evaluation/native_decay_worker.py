"""Private, synthetic ODE smoke test. Never loads patient or treatment inputs."""
import ctypes as c
import json,math,sys
from pathlib import Path
rt=Path(sys.argv[1]).resolve()
model=Path(sys.argv[2]).resolve()
lib=c.CDLL(str(rt/"libOSPSuite.SimModelNative.so"))
P,B,I,D,S=c.c_void_p,c.c_bool,c.c_int,c.c_double,c.c_char_p
bp,sp=c.POINTER(B),c.POINTER(S)
def bind(name,ret,*args):
    f=getattr(lib,name); f.restype=ret; f.argtypes=args; return f
def guarded(f,*args):
    ok=B(False); detail=S()
    got=f(*args,c.byref(ok),c.byref(detail))
    if not ok.value: raise RuntimeError(f.__name__+": "+(detail.value or b"no error code").decode("utf-8","replace"))
    return got
sim=bind("CreateSimulation",P)()
if not sim: raise RuntimeError("no synthetic simulation")
try:
    guarded(bind("LoadSimulationFromXMLFile",None,P,S,bp,sp),sim,str(model).encode())
    guarded(bind("FinalizeSimulation",None,P,bp,sp),sim)
    changed,ab,rel=B(),D(),D()
    guarded(bind("RunSimulation",None,P,bp,c.POINTER(D),c.POINTER(D),bp,sp),
            sim,c.byref(changed),c.byref(ab),c.byref(rel))
    n=bind("GetNumberOfTimePoints",I,P)(sim)
    if n!=21: raise RuntimeError(f"unexpected grid size {n}")
    times=(D*n)()
    guarded(bind("FillTimeValues",None,P,c.POINTER(D),bp,sp),sim,times)
    out=guarded(bind("GetSpeciesFrom",P,P,S,bp,sp),sim,b"C1")
    if not out: raise RuntimeError("no C1")
    m=guarded(bind("GetQuantityValuesSize",I,P,bp,sp),out)
    if m!=n: raise RuntimeError(f"unexpected stream size {m}")
    values=(D*n)()
    guarded(bind("FillQuantityValues",None,P,c.POINTER(D),I,bp,sp),out,values,n)
    for i,(t,y) in enumerate(zip(times,values,strict=True)):
        if abs(t-i*.2)>1e-12 or not math.isfinite(y) or y<0:
            raise ValueError("unexpected synthetic grid or value")
    if changed.value:
        raise RuntimeError("native solver unexpectedly altered the declared tolerances")
    print(json.dumps({"times":list(times),"values":list(values)},sort_keys=True,allow_nan=False))
finally:
    bind("DisposeSimulation",None,P)(sim)
