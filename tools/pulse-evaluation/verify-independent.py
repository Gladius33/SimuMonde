#!/usr/bin/env python3
"""Check that the two-engine report preserves each direct native result."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from verify import close, output, verify_data

PROFILE = ("male", "30", "1.78", "75")
ACTION = ("exercise", "0.15")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pulse_probe", type=Path)
    parser.add_argument("pulse_data_root", type=Path)
    parser.add_argument("biogears_probe", type=Path)
    parser.add_argument("rust_probe", type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in
                              (args.pulse_probe, args.pulse_data_root, args.biogears_probe, args.rust_probe)]
    pin = verify_data(Path(data))
    with TemporaryDirectory() as work, TemporaryDirectory() as direct_work:
        with ThreadPoolExecutor(max_workers=3) as pool:
            p = pool.submit(output, [pulse, data, *PROFILE, *ACTION, "10"], data, 150)
            b = pool.submit(output, [bio, *PROFILE, *ACTION, "10"], direct_work, 150)
            r = pool.submit(output, [rust, "compare-providers", pulse, data, bio, work,
                                     *PROFILE, *ACTION, "10000"], work, 270)
            native_pulse, native_bg, joint = p.result(), b.result(), r.result()
        assert len(native_pulse) == len(native_bg) == 1 and len(joint) == 2
        expected_versions = [("4.4.0", "5e29e5b", "pulse-4.4.0"), ("8.2.0+1", "4195c28b", "biogears-8.2.0")]
        for actual, direct, (version, revision, identity) in zip(joint, [native_pulse[0], native_bg[0]], expected_versions):
            assert len(actual) == 17 and len(direct) in (9, 13)
            assert actual[:7] == ["simumonde-independent-provider-run-v1", version, revision,
                                  *ACTION, "10000", identity]
            assert direct[1:3] == [version, revision]
            assert all(close(float(x), float(y)) for x, y in zip(actual[7:13], direct[3:9]))
            assert close(float(actual[10])-float(actual[7]), 10.0)
        assert joint[1][13:] == ["replay-not-tested", "-", "-", "-"]
        rejected = subprocess.run([rust, "compare-providers", pulse, data, bio, work,
                                   *PROFILE, "acute-stress", "0.15", "10000"],
                                  cwd=work, capture_output=True, timeout=4)
        assert rejected.returncode and not rejected.stdout and b"UnsupportedAction" in rejected.stderr
        assert not list(Path(work).iterdir())
    print(json.dumps({"scope": "simumonde-independent-provider-execution-v1", "profiles": 1,
                      "matching_direct_provider_traces": 2, "independent_provenance": True,
                      "unsupported_common_action_refused_before_execution": True,
                      "manifest_sha256": pin, "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
