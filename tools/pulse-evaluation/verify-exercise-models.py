#!/usr/bin/env python3
"""Compare model-specific exercise responses without combining native states."""
from concurrent.futures import ThreadPoolExecutor
from tempfile import TemporaryDirectory
import hashlib
import json
from pathlib import Path
import runpy
import sys

shared = runpy.run_path(str(Path(__file__).with_name("verify-exercise-course.py")))
serve, execute, need, rows, bits = (shared[k] for k in ("serve", "execute", "need", "rows", "bits"))
GRID, START, STOP, TOKEN = (shared[k] for k in ("GRID", "START", "STOP", "TOKEN"))
PROVIDERS = (("pulse-4.4.0", "4.4.0", "5e29e5b"), ("biogears-8.2.0", "8.2.0+1", "4195c28b"))


def check(pulse, root, bio, rust, profile, level):
    request = "\n".join(("simumonde-synthetic-exercise-model-course-v1",
                         "\t".join(("profile", *profile)), f"exercise\t{START}\t{STOP}\t{level}",
                         *(f"sample\t{t}" for t in GRID), "")).encode("ascii")
    neutral = "\n".join(("simumonde-fictional-experiment-v1",
                         "\t".join(("profile", *profile)), "model\tshared-exercise-v1",
                         f"parameter\twithdrawal-ms\t{STOP}", f"parameter\tonset-ms\t{START}",
                         f"parameter\texercise-level\t{level}",
                         *(f"sample-ms\t{t}" for t in GRID), "")).encode("ascii")
    with TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=6) as pool:
        native, cli = {}, {}
        for (engine, _, _), (binary, pref, model_root) in zip(
                PROVIDERS, ((pulse, [pulse, "--exercise-course", root], root),
                            (bio, [bio, "--exercise-course"], work)), strict=True):
            for level_value in ("0", level):
                direct_dir = Path(work) / f"{engine}-{level_value}"
                direct_dir.mkdir()
                native[engine, level_value] = pool.submit(
                    execute, [*pref, *profile, START, STOP, level_value, *GRID], direct_dir)
            cli[engine] = pool.submit(execute, [rust, "request-stdin", "run", engine,
                                               binary, model_root], work, request)
        with serve(rust, pulse, root, bio, work, 3, timeout=250) as send:
            invalid = neutral.replace(b"exercise-level", b"physical-watts")
            status, rejected = send("independent/check", invalid)
            need(status == 400 and b"provider\t" not in rejected,
                 f"unit substitution did not fail atomically: {status} {rejected!r}")
            status, preflight = send("independent/check", neutral)
            need(status == 200 and preflight.startswith(
                b"simumonde-independent-local-preflight-v1\t2\tdeclared-only\tno-model-executed\n")
                and all(f"provider\t{engine}\t".encode() in preflight
                        for engine, _, _ in PROVIDERS),
                "independent declarations not separately labeled")
            status, received = send("independent/run", neutral)
            need(status == 200, f"independent neutral run refused: {status} {received!r}")
        results = [(engine, cli[engine].result()) for engine, _, _ in PROVIDERS]
    expected = b"simumonde-independent-local-http-v1\t2\tnot-combined\n" + b"".join(
        f"provider\t{engine}\t{len(value)}\n".encode() + value for engine, value in results)
    need(received == expected, "provider envelopes/transport output differ")
    deltas = []
    for (engine, version, revision), (_, api) in zip(PROVIDERS, results, strict=True):
        parsed = rows(api)
        need(parsed[0] == ["simumonde-api-exercise-model-course-v1", engine, revision, START, STOP,
                           level, "20", str(len(GRID)), TOKEN, "clinical-use-unsupported"]
             and parsed[1] == ["comparison", "within-provider-reference", "no-model-state-sharing"]
             and len(parsed) == 2 + 3 * len(GRID), "API course header mismatch")
        native_values = []
        for i, (name, amount) in enumerate(zip(("reference", "exercise"), ("0", level), strict=True)):
            direct = rows(native[engine, amount].result())
            need(direct[0][:6] == ["simumonde-native-exercise-course-v1", engine, version, revision, START, STOP]
                 and bits(direct[0][6:7]) == bits([amount]) and direct[0][7:] == ["20", str(len(GRID)), TOKEN]
                 and direct[-1] == ["complete", GRID[-1], TOKEN], "bad native trace")
            nrows = [x for x in direct if x[0] == "observation"]
            start = 2 + (1 + i) * len(GRID)
            for t, n, a in zip(GRID, nrows, parsed[start:start + len(GRID)], strict=True):
                need(len(n) == 6 and len(a) == 7 and n[:2] == ["observation", t]
                     and a[:3] == ["observation", name, t] and bits(n[2:]) == bits(a[3:]),
                     "native/transport observation differs")
            native_values.append(nrows)
        observed = []
        for t, control, exercised, d in zip(GRID, *native_values, parsed[2:2 + len(GRID)], strict=True):
            diff = [float(b) - float(a) for a, b in zip(control[3:], exercised[3:], strict=True)]
            need(d[:2] == ["model-difference", t] and bits(diff) == bits(d[2:]),
                 "unexpected treatment of provider differences")
            observed.append(diff)
        need(observed[:2] == [[0.0] * 3] * 2, "unexpected response before control")
        deltas.append(observed)
    need(deltas[0] != deltas[1], "the pinned models unexpectedly gave identical response vectors")
    max_gaps = [max(abs(a[i] - b[i]) for a, b in zip(*deltas)) for i in range(3)]
    return {"profile": profile[0], "matched_rows": 4 * len(GRID), "within_model_differences": 2 * len(GRID),
            "max_between_model_delta_gaps": max_gaps,
            "receipt_sha256": hashlib.sha256(received).hexdigest()}


def main():
    pulse, root, bio, rust, *old = (str(Path(x).resolve(strict=True)) for x in sys.argv[1:])
    if len(old) > 1:
        raise SystemExit("usage: verify-exercise-models.py PULSE DATA BIOGEARS RUST [OLDER_PULSE]")
    cases = [check(pulse, root, bio, rust, ("male", "39", "1.76", "72"), "0.15"),
             check(pulse, root, bio, rust, ("female", "41", "1.66", "62"), "0.2")]
    if old:
        neutral = "\n".join(("simumonde-fictional-experiment-v1", "profile\tmale\t39\t1.76\t72",
                              "model\tshared-exercise-v1", f"parameter\twithdrawal-ms\t{STOP}",
                              f"parameter\tonset-ms\t{START}", "parameter\texercise-level\t0.15",
                              *(f"sample-ms\t{t}" for t in GRID), "")).encode("ascii")
        with TemporaryDirectory() as work, serve(rust, old[0], root, bio, work, 2, timeout=30) as send:
            status, _ = send("independent/check", neutral)
            need(status == 200, "legacy adapter should not affect declarations")
            status, reply = send("independent/run", neutral)
            need(status == 503 and reply == b"simumonde-request-error-v1\tnative-driver-unavailable\n",
                 f"missing installed driver did not fail without a result: {status} {reply!r}")
    print(json.dumps({"scope": "fictional-exercise-model-divergence-only", "cases": cases,
                      "matches_native": True, "http_equals_stdio": True, "models_not_combined": True,
                      "neutral_input": True, "explicit_preflight_no_result": True,
                      "older_missing_driver_refused": bool(old),
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
