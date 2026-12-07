"""Cross-check one official PKML with the pinned managed and C++ execution paths."""
import ctypes as c
import json
import math
from pathlib import Path
import struct
import xml.etree.ElementTree as ET

POINTS = 491
WIRE_LIMIT = 65536
EXPORT_LIMIT = 5 * 1024 * 1024
PATHS = (
    "Organism|PeripheralVenousBlood|Aciclovir|Plasma (Peripheral Venous Blood)",
    "Organism|VenousBlood|Plasma|Aciclovir|Plasma Unbound",
)


def _expect(flag):
    if not flag:
        raise ValueError("unexpected upstream PKML reference result")


def _bytes(path, limit):
    with path.open("rb") as file:
        raw = file.read(limit + 1)
    _expect(0 < len(raw) <= limit)
    return raw


def managed_result(source):
    raw = json.loads(_bytes(source, WIRE_LIMIT))
    _expect(isinstance(raw, dict) and set(raw) == {"minutes", "values"})
    minutes, values = raw["minutes"], raw["values"]
    _expect(isinstance(minutes, list) and isinstance(values, list) and len(values) == 2)
    for series in (minutes, *values):
        _expect(isinstance(series, list) and len(series) == POINTS)
        _expect(all(type(v) in (int, float) and math.isfinite(v) and v >= 0. for v in series))
    _expect(minutes[0] == 0 and minutes[-1] == 1440)
    _expect(all(a < b for a, b in zip(minutes, minutes[1:])))
    return minutes, values


def selected_observers(xml):
    raw = _bytes(xml, EXPORT_LIMIT)
    _expect(b"<!DOCTYPE" not in raw and b"<!ENTITY" not in raw)
    root = ET.fromstring(raw)
    _expect(root.tag == "{http://www.systems-biology.com}Simulation")
    observers = root.findall("{*}ObserverList/{*}Observer")
    ids = []
    for path in PATHS:
        matches = [
            row.get("id", "") for row in observers
            if row.get("path", "").partition("|")[2] == path and row.get("persistable") == "1"
        ]
        _expect(len(matches) == 1 and matches[0].isascii() and matches[0].isdigit())
        value = int(matches[0])
        _expect(0 < value <= 100_000 and value not in ids)
        ids.append(value)
    return ids


def verify(native, xml, managed):
    dates, series = managed_result(managed)
    ids = selected_observers(xml)
    lib = c.CDLL(str(native / "libOSPSuite.SimModelNative.so"))
    p, b, i, d, s = c.c_void_p, c.c_bool, c.c_int, c.c_double, c.c_char_p
    flag, detail = c.POINTER(b), c.POINTER(s)

    def bind(name, result, *args):
        f = getattr(lib, name)
        f.restype, f.argtypes = result, args
        return f

    def checked(fn, *args):
        good, error = b(), s()
        result = fn(*args, c.byref(good), c.byref(error))
        _expect(good.value)
        return result

    sim = bind("CreateSimulation", p)()
    _expect(sim)
    try:
        checked(bind("LoadSimulationFromXMLFile", None, p, s, flag, detail), sim, str(xml).encode())
        checked(bind("FinalizeSimulation", None, p, flag, detail), sim)
        reduced, absolute, relative = b(), d(), d()
        checked(bind("RunSimulation", None, p, flag, c.POINTER(d), c.POINTER(d), flag, detail),
                sim, c.byref(reduced), c.byref(absolute), c.byref(relative))
        _expect(not reduced.value)
        _expect(bind("GetNumberOfTimePoints", i, p)(sim) == POINTS)
        samples = (d * POINTS)()
        checked(bind("FillTimeValues", None, p, c.POINTER(d), flag, detail), sim, samples)
        comparisons = [(list(samples), dates)]
        for obs, expected in zip(ids, series, strict=True):
            quantity = checked(bind("GetObserverFromId", p, p, i, flag, detail), sim, obs)
            _expect(quantity and bind("QuantityIsObserver", b, p)(quantity))
            n = checked(bind("GetQuantityValuesSize", i, p, flag, detail), quantity)
            _expect(n == POINTS)
            values = (d * n)()
            checked(bind("FillQuantityValues", None, p, c.POINTER(d), i, flag, detail),
                    quantity, values, n)
            comparisons.append((list(values), expected))
        max_errors = []
        for native_values, managed_values in comparisons:
            _expect(all(math.isfinite(x) and x >= 0. for x in native_values))
            _expect(all(struct.pack("<f", a) == struct.pack("<f", b)
                        for a, b in zip(native_values, managed_values, strict=True)))
            max_errors.append(max(abs(a - b) for a, b in zip(native_values, managed_values, strict=True)))
        return {"physical_grid_minutes": POINTS, "observer_count": len(ids),
                "binary32_matches": POINTS * len(comparisons),
                "maximum_absolute_export_decimal_differences": max_errors,
                "native_solver_reduced_tolerance": False}
    finally:
        bind("DisposeSimulation", None, p)(sim)
