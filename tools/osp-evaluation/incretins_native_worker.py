"""Private subprocess entry point; model and runtime staged by the parent only."""
import ctypes as ct
from hashlib import sha256
import os
import json
import math
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

from incretins_figure_alignment import FIGURE_BRANCH_PINS
from incretins_reference import BRANCH_PINS, PATHS, require, select
from private_osp_runtime import LIBRARIES, MEMBER_LIMIT, verified_file


def solve(runtime, model):
    with model.open("rb") as src:
        raw = src.read(18_000_001)
    require(0 < len(raw) <= 18_000_000 and sha256(raw).hexdigest() in (*BRANCH_PINS.values(), *FIGURE_BRANCH_PINS.values()))
    require(os.environ.get("LD_LIBRARY_PATH") == str(runtime) and os.getcwd() == str(model.parent))
    for filename,pin in LIBRARIES.items():
        with verified_file(runtime / filename, MEMBER_LIMIT, pin):
            pass
    observed = select(ET.fromstring(raw))
    lib = ct.CDLL(str(runtime / "libOSPSuite.SimModelNative.so"))
    ptr, flag, integer, number, string = ct.c_void_p, ct.c_bool, ct.c_int, ct.c_double, ct.c_char_p
    goodp, messagep, numberp = ct.POINTER(flag), ct.POINTER(string), ct.POINTER(number)

    def bind(name, result, *args):
        f = getattr(lib, name)
        f.restype, f.argtypes = result, args
        return f

    def checked(function, *args):
        good, message = flag(), string()
        value = function(*args, ct.byref(good), ct.byref(message))
        require(good.value)
        return value

    sim = bind("CreateSimulation", ptr)()
    require(bool(sim))
    try:
        checked(bind("LoadSimulationFromXMLFile", None, ptr, string, goodp, messagep),
                sim, str(model).encode())
        checked(bind("FinalizeSimulation", None, ptr, goodp, messagep), sim)
        reduced, absolute, relative = flag(), number(), number()
        checked(bind("RunSimulation", None, ptr, goodp, numberp, numberp, goodp, messagep),
                sim, ct.byref(reduced), ct.byref(absolute), ct.byref(relative))
        n = bind("GetNumberOfTimePoints", integer, ptr)(sim)
        require(n == 461 and not reduced.value)
        times = (number*n)()
        checked(bind("FillTimeValues", None, ptr, numberp, goodp, messagep), sim, times)
        require(all(math.isfinite(x) for x in times)
                and all(a < b for a,b in zip(times,times[1:])))
        result = {}
        for slug, key in observed.items():
            entry = checked(bind("GetObserverFromId",ptr,ptr,integer,goodp,messagep),sim,key)
            require(entry and bind("QuantityIsObserver",flag,ptr)(entry))
            require(checked(bind("GetQuantityValuesSize",integer,ptr,goodp,messagep),entry)==n)
            series = (number*n)()
            checked(bind("FillQuantityValues", None, ptr, numberp, integer, goodp, messagep),
                    entry, series, n)
            require(all(math.isfinite(x) for x in series))
            result[slug] = {"unit": PATHS[slug][1], "data": list(series)}
        return {"times": list(times), "observed": result, "tolerance_reduced": False}
    finally:
        bind("DisposeSimulation", None, ptr)(sim)


if __name__ == "__main__":
    try:
        runtime, model = tuple(map(Path,sys.argv[1:]))
        payload = json.dumps(solve(runtime,model),allow_nan=False).encode("ascii")
        require(len(payload)<=90_000)
        sys.stdout.buffer.write(payload+b"\n")
    except (ValueError,OSError,ET.ParseError):
        sys.stderr.write("incretins-reference-worker-refused\n")
        raise SystemExit(2)
