#!/usr/bin/env python3
"""Check explicitly selected observations against both native engines."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from verify import close, output, verify_data

PROFILE = ("male", "30", "1.78", "75")
ACTION = ("exercise", "0.15")
NAMES = ("tidal-volume", "mean-arterial-pressure", "heart-rate")
UNITS = ("mL", "mmHg", "1/min")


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
    with TemporaryDirectory() as work, TemporaryDirectory() as native_work:
        with ThreadPoolExecutor(max_workers=4) as pool:
            p = pool.submit(output, [pulse, "--observe", data, *PROFILE, *ACTION, "10", *NAMES], data, 150)
            b = pool.submit(output, [bio, "--observe", *PROFILE, *ACTION, "10", *NAMES], native_work, 150)
            r1 = pool.submit(output, [rust, "observe", pulse, data, *PROFILE, *ACTION, "10000", *NAMES], work, 150)
            r2 = pool.submit(output, [rust, "biogears", "observe", bio, work, *PROFILE, *ACTION,
                                      "10000", *NAMES], work, 150)
            results = [(p.result(),r1.result(),["pulse-4.4.0","4.4.0","5e29e5b"]),
                       (b.result(),r2.result(),["biogears-8.2.0","8.2.0+1","4195c28b"])]
        for native, wrapped, identity in results:
            header, *body = native
            assert header[:4] == ["simumonde-native-observations-v1", *identity]
            assert len(body) == len(wrapped) == 3 and header[-1] == "3"
            assert close(float(header[5])-float(header[4]),10.0)
            for name,unit,r,c in zip(NAMES,UNITS,body,wrapped):
                assert r[:2] == [name,unit] and len(r)==4
                assert len(c)==10 and c[:6] == ["simumonde-selected-observation-v1",*identity,name,unit]
                assert all(close(float(i),float(j)) for i,j in zip(c[6:],header[4:6]+r[2:]))
        missing = subprocess.run([rust, "observe", pulse, data, *PROFILE, *ACTION, "10000", "oxygen-saturation"],
                                 cwd=work,capture_output=True,timeout=4)
        assert missing.returncode and not missing.stdout and b"UnsupportedSignal" in missing.stderr
    print(json.dumps({"scope": "simumonde-selected-native-observations-v1",
                      "matching_signal_rows": 6, "providers": 2, "units_and_order_checked": True,
                      "undeclared_observation_refused": True, "manifest_sha256": pin,
                      "clinical_validation": False},sort_keys=True))


if __name__ == "__main__":
    main()
