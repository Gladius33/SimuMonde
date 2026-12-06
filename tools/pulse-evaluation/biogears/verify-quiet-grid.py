#!/usr/bin/env python3
"""Check exact within-provider parity through the same fictional Rust request."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import math
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory

CASES = (
    (("female", "38", "1.68", "62"), (0, 20, 2000, 10000, 120000)),
    (("male", "44", "1.78", "83"), (0, 60, 1200, 19300, 120000)),
)
PROVIDERS = (
    ("pulse-4.4.0", "4.4.0", "5e29e5b"),
    ("biogears-8.2.0", "8.2.0+1", "4195c28b"),
)
MAX_OUTPUT = 4096


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def wire(profile, offsets):
    lines = ["simumonde-fictional-experiment-v1", "\t".join(("profile", *profile)),
             "model\tquiet-respiratory-grid-v1", "posture\tunspecified"]
    lines.extend(f"sample-ms\t{t}" for t in offsets)
    return ("\n".join(lines)+"\n").encode("ascii")


def call(argv, directory, request=None):
    child = subprocess.run(argv, cwd=directory, input=request, stdin=None if request is not None
                           else subprocess.DEVNULL, capture_output=True, timeout=180, check=False)
    require(child.returncode == 0 and not child.stderr and len(child.stdout) <= MAX_OUTPUT,
            f"unexpected response to {Path(argv[0]).name}: exit {child.returncode}")
    return child.stdout.decode("ascii").splitlines()


def normalized(raw, expected):
    numbers = tuple(float(v) for v in raw)
    require(len(numbers) == 4 and all(math.isfinite(v) and v >= 0. for v in numbers),
            "invalid numerical row")
    t, rate, volume, ventilation = numbers
    require(abs((rate*(volume/1000.))-ventilation) <= 1e-10, "different derived quantity")
    require(expected is None or abs(t-expected) <= 1e-8, "wrong sample clock")
    return t, struct.pack("!4d", *numbers)


def compare(n, r, grid, provider):
    name, version, revision = provider
    require(n[0].split("\t") == ["simumonde-native-quiet-respiratory-grid-v1", name, version,
            revision, "posture-unspecified", "native-derived-ventilation", str(len(grid))],
            "incorrect native identity or scope")
    require(r[0].split("\t") == ["simumonde-api-quiet-respiratory-grid-v1", name, revision,
            "posture-unspecified", "instantaneous-modeled-values", "clinical-use-unsupported"],
            "incorrect API identity or scope")
    require(r[1] == "sample_ms\tnative_s\trate_per_min\ttidal_ml\tnative_derived_ventilation_l_per_min",
            "wrong units or order")
    require(n[-1] == r[-1] == f"complete\t{grid[-1]}" and len(n) == len(grid)+2
            and len(r) == len(grid)+3, "missing or extra sample")
    origin = None
    samples = []
    for at, native_row, rust_row in zip(grid, n[1:-1], r[2:-1], strict=True):
        x, y = native_row.split("\t"), rust_row.split("\t")
        require(x[:2] == ["observation", str(at)] and y[0] == str(at), "different grid")
        t, bits = normalized(x[2:], None if origin is None else origin+at/1000.)
        _, actual = normalized(y[1:], t)
        require(bits == actual, "native and Rust samples differ at the bit level")
        origin = t if origin is None else origin
        samples.append(bits)
    return samples


def one(rust, pulse, data, bio, provider, profile, grid):
    name = provider[0]
    native = pulse if name == "pulse-4.4.0" else bio
    control = wire(profile, grid)
    with TemporaryDirectory() as work:
        root = Path(work)
        direct = root/"direct"
        adapter = root/"adapter"
        direct.mkdir()
        adapter.mkdir()
        prefix = (data,) if native == pulse else ()
        expected = call([native, "--respiratory-quiet-grid", *prefix, *profile,
                         "unspecified", *map(str, grid)], direct)
        home = data if native == pulse else adapter
        ready = call([rust, "study-check-stdin", name, native, home], root, control)
        require(ready == [f"simumonde-native-study-readiness-v1\t{name}\tquiet-respiratory-grid\t"
                          "quiet-respiratory-grid\tnative-contract-verified\tno-model-executed"],
                "the selected native driver did not verify")
        measured = call([rust, "request-stdin", "run", name, native, home], root, control)
        require(not list(adapter.iterdir()), "a provider working directory leaked")
    return compare(expected, measured, grid, provider)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("rust", "pulse", "pulse-data", "biogears"):
        parser.add_argument("--"+name, type=Path, required=True)
    for name in ("rust", "pulse", "biogears"):
        parser.add_argument("--"+name+"-sha256", required=True)
    a = parser.parse_args()
    rust, pulse, data, bio = [p.resolve(strict=True) for p in (a.rust, a.pulse, a.pulse_data, a.biogears)]
    for file, pin in ((rust, a.rust_sha256), (pulse, a.pulse_sha256), (bio, a.biogears_sha256)):
        require(file.is_file() and sha(file) == pin, "unexpected caller-supplied executable")
    with ThreadPoolExecutor(max_workers=4) as pool:
        result = [[pool.submit(one, rust, pulse, data, bio, p, profile, grid)
                   for p in PROVIDERS] for profile, grid in CASES]
        reports = [{"profile": profile[0], "sample_offsets_ms": grid,
                    "exact_native_rust_samples": {p[0]: len(grid) for p in PROVIDERS},
                    "providers_differ_on_at_least_one_numeric_sample":
                    any(a[8:] != b[8:] for a,b in zip(rows[0].result(), rows[1].result(), strict=True))}
                   for (profile,grid),rows in zip(CASES,result,strict=True)]
    print(json.dumps({"schema":"simumonde-dual-provider-quiet-verification-v1",
                      "cases":reports,"clinical_validation":False,
                      "provider_models_blended":False,"means_native_temporal_average":False},
                     sort_keys=True))


if __name__ == "__main__":
    main()
