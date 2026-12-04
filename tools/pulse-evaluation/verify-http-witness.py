#!/usr/bin/env python3
"""Check stateless local witness capture/recompute and stale input rejection."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
import subprocess
from tempfile import TemporaryDirectory

serve = runpy.run_path(str(Path(__file__).with_name("verify-http-readiness.py")))["serve"]
HEADER = b"simumonde-synthetic-conditioned-witness-request-v1\n"
PROGRAM = (b"simumonde-synthetic-conditioned-program-v1\nprofile\tmale\t35\t1.78\t75\n"
           b"condition\tchronic-anemia\t0.15\ncontrol\texercise\nevent\t0\t0\n"
           b"event\t400\t0.15\nevent\t3000\t0\nsample\t200\nsample\t400\n"
           b"sample\t1000\nsample\t2500\nsample\t5000\n")


def need(ok, problem):
    if not ok:
        raise RuntimeError(problem)


def flip_observed_bit(witness):
    records = witness.decode("ascii").splitlines()
    pos = next(i for i, row in enumerate(records) if row.startswith("sample\t"))
    fields = records[pos].split("\t")
    fields[-1] = f"{int(fields[-1], 16) ^ 1:016x}"
    records[pos] = "\t".join(fields)
    return ("\n".join(records) + "\n").encode("ascii")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("pulse_probe", "pulse_data_root", "biogears_probe", "rust_probe"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in vars(args).values()]
    with TemporaryDirectory() as work:
        program = Path(work, "program.tsv")
        program.write_bytes(PROGRAM)
        capture = HEADER + b"operation\tcapture\t4\n" + PROGRAM
        with serve(rust, pulse, data, bio, work, 5, timeout=145) as request:
            with ThreadPoolExecutor(max_workers=2) as pool:
                reference = pool.submit(subprocess.run, [
                    rust, "capture-conditioned-witness", pulse, data, str(program), "4"
                ], cwd=work, capture_output=True, timeout=145, check=True)
                http = pool.submit(request, "pulse-4.4.0/run", capture)
                status, witness = http.result()
                need(status == 200 and witness == reference.result().stdout,
                     "HTTP did not match separately captured witness")
            need(witness.startswith(b"simumonde-conditioned-program-witness-v1\t"), "wrong witness")
            file = Path(work, "prefix.tsv")
            file.write_bytes(witness)
            base = HEADER + b"operation\trecompute\n"
            def source(body, proof):
                return base + body + b"--witness--\n" + proof

            recompute = source(PROGRAM, witness)
            rejected = (409, b"simumonde-request-error-v1\twitness-conflict\n")
            need(request("pulse-4.4.0/check", recompute) ==
                 (200, b"simumonde-request-check-v1\tpulse-4.4.0\tconditioned-witness-recompute\tcontract-only\tnot-executed\n"),
                 "wrong declaration-only check")
            stale = PROGRAM.replace(b"event\t3000\t0", b"event\t3000\t0.1")
            need(request("pulse-4.4.0/check", source(stale, witness)) == rejected,
                 "modified future control passed declaration preflight")
            with ThreadPoolExecutor(max_workers=2) as pool:
                reference = pool.submit(subprocess.run, [
                    rust, "recompute-conditioned-scenario", pulse, data, str(program), str(file)
                ], cwd=work, capture_output=True, timeout=145, check=True)
                http = pool.submit(request, "pulse-4.4.0/run", recompute)
                status, suffix = http.result()
                need(status == 200 and suffix == reference.result().stdout,
                     "HTTP did not match separately recomputed suffix")
            offsets = [row.split(b"\t")[3] for row in suffix.splitlines()]
            need(offsets == [b"2500", b"5000"], "unexpected suffix grid")
            need(request("pulse-4.4.0/run", source(PROGRAM, flip_observed_bit(witness))) == rejected,
                 "altered observed bit did not prevent the suffix")
        need(file.read_bytes() == witness and program.read_bytes() == PROGRAM, "input changed")
    print(json.dumps({"scope": "simumonde-native-stateless-witness-api-v1",
                      "matching_prefix_rows": 4, "matching_suffix_rows": 2,
                      "edited_future_refused_before_execution": True,
                      "one_bit_edit_refused": True, "native_snapshot_restored": False,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
