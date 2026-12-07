"""Native SimModel execution for private operator-side sealed fixtures only."""
import ctypes as ct
import math
import os

from private_osp_runtime import LIBRARIES, MEMBER_LIMIT, verified_file


def guard(ok):
    if not ok:
        raise ValueError("unverified sealed native SimModel output")


def execute(runtime, model, observed, units, points):
    guard(os.environ.get("LD_LIBRARY_PATH") == str(runtime) and os.getcwd() == str(model.parent))
    guard(2 <= points <= 4096 and observed and set(observed)==set(units))
    for filename,pin in LIBRARIES.items():
        with verified_file(runtime / filename, MEMBER_LIMIT, pin):
            pass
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
        guard(good.value)
        return value

    sim = bind("CreateSimulation", ptr)()
    guard(bool(sim))
    try:
        checked(bind("LoadSimulationFromXMLFile", None, ptr, string, goodp, messagep),
                sim, str(model).encode())
        checked(bind("FinalizeSimulation", None, ptr, goodp, messagep), sim)
        reduced, absolute, relative = flag(), number(), number()
        checked(bind("RunSimulation", None, ptr, goodp, numberp, numberp, goodp, messagep),
                sim, ct.byref(reduced), ct.byref(absolute), ct.byref(relative))
        n = bind("GetNumberOfTimePoints", integer, ptr)(sim)
        guard(n == points and not reduced.value)
        times = (number*n)()
        checked(bind("FillTimeValues", None, ptr, numberp, goodp, messagep), sim, times)
        guard(all(math.isfinite(x) for x in times)
                and all(a < b for a,b in zip(times,times[1:])))
        result = {}
        for slug, key in observed.items():
            entry = checked(bind("GetObserverFromId",ptr,ptr,integer,goodp,messagep),sim,key)
            guard(entry and bind("QuantityIsObserver",flag,ptr)(entry))
            guard(checked(bind("GetQuantityValuesSize",integer,ptr,goodp,messagep),entry)==n)
            series = (number*n)()
            checked(bind("FillQuantityValues", None, ptr, numberp, integer, goodp, messagep),
                    entry, series, n)
            guard(all(math.isfinite(x) for x in series))
            result[slug] = {"unit": units[slug], "data": list(series)}
        return {"times": list(times), "observed": result, "tolerance_reduced": False}
    finally:
        bind("DisposeSimulation", None, ptr)(sim)

