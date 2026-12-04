#!/usr/bin/env python3
"""Prove one local Pulse owner survives requests and refuses replayed cursors."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
import struct
import subprocess
from tempfile import TemporaryDirectory
import time

serve = runpy.run_path(str(Path(__file__).with_name("verify-http-readiness.py")))["serve"]
PREFIX = "pulse-4.4.0/warm/"
PROFILE = ("male", "35", "1.78", "75")
OPEN = ("simumonde-synthetic-warm-session-v1\n" + "\t".join(("profile", *PROFILE))+"\n").encode("ascii")
BASIC = (b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\n"
         b"request\texercise\t0.15\t1000\n")
STEPS = ((1000, "0"), (2000, "0.15"), (10000, "0"))


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


def bits(fields):
    return [struct.pack(">d", float(field)) for field in fields]


def response(code):
    return 409, f"simumonde-request-error-v1\t{code}\n".encode("ascii")


def status(reply, label):
    code, body = reply
    need(code == 200 and body.endswith(b"\n"), f"unexpected status {code} at {label}")
    lines = [text.split("\t") for text in body.decode("ascii").splitlines()]
    need(lines[0][:3] == [f"simumonde-api-warm-{label}-v1", "pulse-4.4.0", "5e29e5b"]
         and len(lines[0]) == 7, "unexpected model status identity")
    return lines[0][3:], lines[1:]


def lifecycle(rust, pulse, data, bio, work):
    with serve(rust, pulse, data, bio, work, 11, timeout=145) as request:
        need(request(PREFIX+"status") == response("warm-session-absent"), "unexpected initial lease")
        ready, rows = status(request(PREFIX+"open", OPEN), "ready")
        generation, elapsed, count, baseline = ready
        need(elapsed == count == "0" and not rows, "new owner did not start at an empty cursor")
        need(request(PREFIX+"open", OPEN) == response("warm-session-active"), "second owner was not refused")

        def command(cursor, end, level):
            return (f"simumonde-synthetic-warm-step-v1\ncursor\t{generation}\t{cursor}\n"
                    f"step\t{end}\t{level}\n").encode("ascii")

        observations = []
        first_body = command(elapsed, *STEPS[0])
        last, obs = status(request(PREFIX+"step", first_body), "ack")
        need(last[0] == generation and last[1:3] == ["1000", "1"] and len(obs) == 1, "wrong first cursor")
        observations.extend(obs)
        need(request(PREFIX+"step", first_body) == response("stale-warm-cursor"), "replay was not refused")
        recovered, last_obs = status(request(PREFIX+"status"), "status")
        need(recovered == last and last_obs == obs, "status did not recover exact observation")
        need(request("pulse-4.4.0/run", BASIC) == response("warm-session-active"), "overlapping run was admitted")

        for idx, (end, level) in enumerate(STEPS[1:], 2):
            last, obs = status(request(PREFIX+"step", command(last[1], end, level)), "ack")
            need(last[0] == generation and last[1:3] == [str(end), str(idx)]
                 and len(obs) == 1, "wrong advancing cursor")
            observations.extend(obs)
        close = f"simumonde-synthetic-warm-close-v1\ncursor\t{generation}\t{last[1]}\n".encode("ascii")
        closed, closed_obs = status(request(PREFIX+"close", close), "closed")
        need(closed == last and closed_obs == observations[-1:], "close did not match final observation")
        need(request(PREFIX+"status") == response("warm-session-absent"), "closed owner remained active")
    return baseline, observations


def idle_expiry(rust, pulse, data, bio, work):
    with serve(rust, pulse, data, bio, work, 2, timeout=145) as request:
        status(request(PREFIX+"open", OPEN), "ready")
        time.sleep(31)
        need(request(PREFIX+"status") == response("warm-session-absent"), "idle lease did not expire")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    program = [pulse, data, *PROFILE, "exercise", "0", "program", "0:0", "1000:0.15",
               "2000:0", "--", "1000", "2000", "10000"]
    with TemporaryDirectory() as work, TemporaryDirectory() as expiring:
        with ThreadPoolExecutor(max_workers=3) as pool:
            separate = pool.submit(subprocess.run, program, cwd=work, capture_output=True,
                                   timeout=145, check=True)
            active = pool.submit(lifecycle, rust, pulse, data, bio, work)
            idle = pool.submit(idle_expiry, rust, pulse, data, bio, expiring)
            expected = separate.result().stdout.decode("ascii").splitlines()
            baseline, actual = active.result()
            idle.result()
    need(expected[0] == "pulse-program-v1\t4.4.0\t5e29e5b\t4" and len(expected) == 5,
         "unexpected direct model")
    need(bits(expected[1].split("\t")[1:2]) == bits((baseline,)) and len(actual) == 3,
         "wrong baseline or row count")
    for raw, observed in zip(expected[2:], actual):
        e = raw.split("\t")
        need(e[0] == observed[1] and bits(e[1:]) == bits(observed[3:6]),
             "leased owner did not match separate native program")
    print(json.dumps({"scope": "simumonde-native-leased-warm-http-v1",
                      "matching_independent_scheduled_rows": 3,
                      "last_observation_recovered": True, "stale_cursor_refused": True,
                      "overlapping_run_refused": True, "confirmed_close": True,
                      "idle_worker_lease_expired": True, "clinical_validation": False},
                     sort_keys=True))


if __name__ == "__main__":
    main()
