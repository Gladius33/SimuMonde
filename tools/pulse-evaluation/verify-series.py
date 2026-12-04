#!/usr/bin/env python3
"""Verify one-owner time series against Pulse directly; no clinical or restart evaluation."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path

from verify import close, output, verify_data

OFFSETS = ("200", "1000", "1400", "3200", "10000")
PLANS = (
    (("female", "39", "1.66", "63"), ("none", "0")),
    (("male", "30", "1.78", "75"), ("exercise", "0.15")),
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("native_probe", type=Path)
    parser.add_argument("rust_probe", type=Path)
    parser.add_argument("data_root", type=Path)
    args = parser.parse_args()
    native, rust, data = [x.resolve(strict=True) for x in (args.native_probe, args.rust_probe, args.data_root)]
    pin = verify_data(data)
    with ThreadPoolExecutor(max_workers=4) as pool:
        native_tasks = [pool.submit(output, [str(native), str(data), *p, *a, "series", *OFFSETS], data, 150)
                        for p, a in PLANS]
        rust_tasks = [pool.submit(output, [str(rust), "series", str(native), str(data), *p, *a, *OFFSETS],
                                  data, 150) for p, a in PLANS]
        checked = 0
        for direct, adapter in zip(native_tasks, rust_tasks):
            header, *native_rows = direct.result()
            wrapped = adapter.result()
            assert header == ["pulse-series-v1", "4.4.0", "5e29e5b", str(len(OFFSETS) + 1)]
            assert len(native_rows) == len(wrapped) == len(OFFSETS) + 1
            base = float(native_rows[0][1])
            for offset, raw, projected in zip(("0", *OFFSETS), native_rows, wrapped):
                assert len(raw) == 4 and len(projected) == 5
                assert raw[0] == projected[1] == offset and projected[0] == "pulse-4.4.0"
                assert all(close(float(x), float(y)) for x, y in zip(raw[1:], projected[2:]))
                assert close(float(raw[1]) - base, int(offset) / 1000)
                checked += 1
    print(json.dumps({"scope": "simumonde-pulse-exact-clock-series-v1",
                      "profiles": len(PLANS), "sample_records": checked,
                      "manifest_sha256": pin, "native_matches_rust": True,
                      "exact_restart_tested": False, "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
