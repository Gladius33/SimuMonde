"""Native SimModel execution for private operator-side sealed fixtures only."""
import ctypes as ct
import math
import os

from private_osp_runtime import LIBRARIES, MEMBER_LIMIT, verified_file


def guard(ok):
    if not ok:
        raise ValueError("unverified sealed native SimModel output")


def execute(runtime, model, observed, units, points, *, capture_ids=(), capture_tick=None, expected_tolerances=None):
    guard(os.environ.get("LD_LIBRARY_PATH") == str(runtime) and os.getcwd() == str(model.parent))
    guard(2 <= points <= 4096 and observed and set(observed)==set(units))
    guard((not capture_ids and capture_tick is None) or (
        type(capture_ids) is tuple and 0<len(capture_ids)<=2048
        and len(set(capture_ids))==len(capture_ids)
        and all(type(i) is int and 0<i<=1_000_000 for i in capture_ids)
        and type(capture_tick) is int and 0<=capture_tick<points))
    guard(expected_tolerances is None or (
          type(expected_tolerances) is tuple and len(expected_tolerances)==2
          and all(type(x) is float and math.isfinite(x) and x>0 for x in expected_tolerances)))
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
        if expected_tolerances is not None:
            guard((absolute.value,relative.value)==expected_tolerances)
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
        report = {"times": list(times), "observed": result, "tolerance_reduced": False}
        if capture_ids:
            values_method = bind("GetQuantityValuesSize",integer,ptr,goodp,messagep)
            as_species = bind("GetSpeciesFromId",ptr,ptr,integer,goodp,messagep)
            is_species = bind("QuantityIsSpecies",flag,ptr)
            is_constant = bind("QuantityIsConstant",flag,ptr)
            fill = bind("FillQuantityValues",None,ptr,numberp,integer,goodp,messagep)
            packed,compact={},0
            for key in capture_ids:
                q = checked(as_species,sim,key)
                guard(q and is_species(q))
                count = checked(values_method,q)
                guard(count==n or (count==1 and is_constant(q)))
                array=(number*count)()
                checked(fill,q,array,count)
                value=array[0 if count==1 else capture_tick]
                guard(math.isfinite(value))
                packed[key]=value
                compact+=count==1
            report["native_state"] = packed
            report["compact_constants"] = compact
        return report
    finally:
        bind("DisposeSimulation", None, ptr)(sim)

