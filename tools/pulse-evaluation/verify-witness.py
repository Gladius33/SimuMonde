#!/usr/bin/env python3
"""Check bounded re-execution after an observable prefix, not native restore."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from verify import output, verify_data

PROFILE = ("female", "39", "1.66", "63")
TIMELINE = ("0:0", "1000:0.15", "5000:0", "--", "200", "1000", "2000", "4000", "5000", "7000", "10000")
PREFIX_COUNT = 6


def call(args, cwd, timeout):
    return subprocess.run(args, cwd=cwd, capture_output=True, timeout=timeout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pulse_probe", type=Path)
    parser.add_argument("pulse_data_root", type=Path)
    parser.add_argument("rust_probe", type=Path)
    args = parser.parse_args()
    native, data, rust = [str(x.resolve(strict=True)) for x in
                          (args.pulse_probe, args.pulse_data_root, args.rust_probe)]
    pin = verify_data(Path(data))
    common = [native, data, *PROFILE, "exercise"]
    with TemporaryDirectory() as work:
        good = Path(work)/"witness.tsv"
        with ThreadPoolExecutor(max_workers=2) as pool:
            cut = pool.submit(call, [rust, "program-witness", *common, str(PREFIX_COUNT), *TIMELINE], work, 150)
            full = pool.submit(output, [rust, "program", *common, *TIMELINE], work, 150)
            receipt, all_rows = cut.result(), full.result()
        assert receipt.returncode == 0, receipt.stderr.decode(errors="replace")[-512:]
        assert len(all_rows) == 8
        good.write_bytes(receipt.stdout)
        rows = receipt.stdout.decode("ascii").splitlines()
        assert rows[0] == "simumonde-program-witness-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t6"
        assert len(rows) == PREFIX_COUNT + 2
        modified = Path(work)/"modified.tsv"
        sample = rows[-1].split("\t")
        assert sample[0] == "sample"
        sample[2] = f"{int(sample[2],16)+1:016x}"
        modified.write_text("\n".join([*rows[:-1], "\t".join(sample)]) + "\n", encoding="ascii")
        alternative = tuple("5000:0.1" if x == "5000:0" else x for x in TIMELINE)
        wrong = call([rust, "program-replay", *common, str(good), *alternative], work, 4)
        assert wrong.returncode and not wrong.stdout and b"WrongRecipe" in wrong.stderr
        with ThreadPoolExecutor(max_workers=2) as pool:
            suffix = pool.submit(output, [rust, "program-replay", *common, str(good), *TIMELINE], work, 150)
            tamper = pool.submit(call, [rust, "program-replay", *common, str(modified), *TIMELINE], work, 150)
            actual, rejected = suffix.result(), tamper.result()
        assert all(row[0] == "simumonde-program-suffix-v1" for row in actual)
        assert [row[1:] for row in actual] == all_rows[PREFIX_COUNT:]
        assert rejected.returncode and not rejected.stdout and b"DivergentPrefix" in rejected.stderr
        assert good.read_bytes() == receipt.stdout
    print(json.dumps({"scope": "simumonde-observable-prefix-reexecution-v1",
                      "clock_boundary_ms": 5000, "observed_prefix_records_checked_bitwise": PREFIX_COUNT,
                      "matching_suffix_records": len(actual), "one_bit_change_refused": True,
                      "changed_future_control_refused": True, "native_snapshot_restored": False,
                      "hidden_state_equivalence_asserted": False, "manifest_sha256": pin,
                      "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
