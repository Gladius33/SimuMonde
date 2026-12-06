"""Private worker for two exact upstream models, never an XML upload service."""
import ctypes as c
import json
import math
from pathlib import Path
import sys

STATE_IDS = (3, 9, 26, 32, 38, 50, 54, 58, 77, 83, 93, 97, 101, 107, 125, 131, 137, 145)
OBSERVER_IDS = (7, 13, 30, 36, 44, 62, 81, 87, 105, 113, 129, 135, 143, 151, 190, 215, 243)
SAMPLE_COUNT = 241
WIRE_LIMIT = 512 * 1024


def read_trace(runtime, model):
    # The parent stages an exact verified library set in its own local directory.
    lib = c.CDLL(str(runtime / "libOSPSuite.SimModelNative.so"))
    ptr, boolean, integer, double, string = c.c_void_p, c.c_bool, c.c_int, c.c_double, c.c_char_p
    success, message = c.POINTER(boolean), c.POINTER(string)

    def bind(name, result, *args):
        f = getattr(lib, name)
        f.restype, f.argtypes = result, args
        return f

    def checked(function, *args):
        ok, detail = boolean(False), string()
        value = function(*args, c.byref(ok), c.byref(detail))
        # Never copy a path or uncontrolled diagnostic from the native parser.
        if not ok.value:
            raise ValueError(f"{function.__name__} failed")
        return value

    simulation = bind("CreateSimulation", ptr)()
    if not simulation:
        raise ValueError("native simulation creation failed")
    release = bind("DisposeSimulation", None, ptr)
    try:
        checked(bind("LoadSimulationFromXMLFile", None, ptr, string, success, message),
                simulation, str(model).encode())
        checked(bind("FinalizeSimulation", None, ptr, success, message), simulation)
        reduced, absolute, relative = boolean(), double(), double()
        checked(bind("RunSimulation", None, ptr, success, c.POINTER(double),
                     c.POINTER(double), success, message),
                simulation, c.byref(reduced), c.byref(absolute), c.byref(relative))
        count = bind("GetNumberOfTimePoints", integer, ptr)(simulation)
        quantity_count = checked(bind("GetNumberOfQuantitiesWithValues", integer, ptr, success, message),
                                 simulation)
        if count != SAMPLE_COUNT or quantity_count != len(STATE_IDS) + len(OBSERVER_IDS) or reduced.value:
            raise ValueError("unexpected native contract")
        ticks = (double * count)()
        checked(bind("FillTimeValues", None, ptr, c.POINTER(double), success, message),
                simulation, ticks)
        native_ids = (integer * quantity_count)()
        checked(bind("FillIdsForQuantitiesWithValues", None, ptr, c.POINTER(integer),
                     integer, success, message), simulation, native_ids, quantity_count)
        if tuple(native_ids) != STATE_IDS + OBSERVER_IDS:
            raise ValueError("native inventory differs from pinned study")
        if not all(math.isfinite(x) for x in ticks):
            raise ValueError("nonfinite native date")
        size = bind("GetQuantityValuesSize", integer, ptr, success, message)
        copy = bind("FillQuantityValues", None, ptr, c.POINTER(double), integer, success, message)

        def read_kind(ids, native_lookup, native_type):
            lookup = bind(native_lookup, ptr, ptr, integer, success, message)
            model_type = bind(native_type, boolean, ptr)
            constant = bind("QuantityIsConstant", boolean, ptr)
            result = {}
            for identifier in ids:
                quantity = checked(lookup, simulation, identifier)
                if not quantity or not model_type(quantity):
                    raise ValueError("native quantity has wrong type")
                length = checked(size, quantity)
                if length not in (1, count) or (length == 1) != constant(quantity):
                    raise ValueError("unexpected quantity series length")
                values = (double * length)()
                checked(copy, quantity, values, length)
                if not all(math.isfinite(x) for x in values):
                    raise ValueError("nonfinite native observer")
                result[str(identifier)] = list(values)
            return result
        return {"dates": list(ticks),
                "states": read_kind(STATE_IDS, "GetSpeciesFromId", "QuantityIsSpecies"),
                "observers": read_kind(OBSERVER_IDS, "GetObserverFromId", "QuantityIsObserver"),
                "tolerances_reduced": False}
    finally:
        release(simulation)


def main():
    import resource

    if len(sys.argv) != 3:
        raise SystemExit(2)
    resource.setrlimit(resource.RLIMIT_FSIZE, (WIRE_LIMIT, WIRE_LIMIT))
    resource.setrlimit(resource.RLIMIT_CPU, (10, 10))
    figure = read_trace(Path(sys.argv[1]), Path(sys.argv[2]))
    body = (json.dumps(figure,sort_keys=True,separators=(",",":"),allow_nan=False)+"\n").encode("ascii")
    if len(body) >= WIRE_LIMIT:
        raise ValueError("native result exceeds worker limit")
    sys.stdout.buffer.write(body)


if __name__ == "__main__":
    main()
