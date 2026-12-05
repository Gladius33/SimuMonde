#!/usr/bin/env python3
"""Prove a fixed fictional record crosses Rust process boundaries."""
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile


def must(ok, message):
    if not ok:
        raise RuntimeError(message)


def main():
    demo, probe, root = [Path(s).resolve(strict=True) for s in sys.argv[1:]]
    with tempfile.TemporaryDirectory() as temporary, ThreadPoolExecutor(max_workers=2) as pool:
        work = Path(temporary)
        record, altered = work / "confirmed", work / "changed"
        def invoke(mode, path):
            return subprocess.run([demo, mode, probe, root, path], cwd=work, capture_output=True, timeout=145)
        full = pool.submit(invoke, "full", record)
        save = pool.submit(invoke, "record", record)
        expected = full.result()
        authored = save.result()
        must(expected.returncode == authored.returncode == 0 and not authored.stdout, (expected.stderr,authored.stderr))
        original = record.read_bytes()
        must(original.startswith(b"SMWRMV01"), "wrong record identity")
        # A one-ULP perturbation remains well-formed and within the structural
        # constraints. The real replay, not an unexplained parser check, must fail.
        bad = bytearray(original)
        bad[-44+20] ^= 1
        altered.write_bytes(bad)
        positive = pool.submit(invoke, "rebuild", record)
        negative = pool.submit(invoke, "rebuild", altered)
        observed, refused = positive.result(), negative.result()
        must(observed.returncode == 0 and observed.stdout == expected.stdout,
             (observed.stderr,observed.stdout,expected.stdout))
        must(refused.returncode != 0 and not refused.stdout
             and b"PrefixDiffers { step: 2 }" in refused.stderr, (refused.stdout,refused.stderr))
        must(record.read_bytes() == original and len(observed.stdout.splitlines()) == 4, "record changed or result incomplete")
    print(json.dumps({"scope":"simumonde-native-prefix-file-cross-process-v1","native_rows_equal":3,
        "prefix_rows":2,"suffix_rows":1,"one_bit_plausible_change_refused_on_replay":True,
        "record_bytes":len(original),"trace_sha256":sha256(observed.stdout).hexdigest(),
        "native_checkpoint":False,"clinical_validation":False},sort_keys=True))


if __name__ == "__main__":
    main()
