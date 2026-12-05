#!/usr/bin/env python3
"""Verify authenticated loopback reconstruction against a separate native run."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

probe, data, bio, rust = [str(Path(arg).resolve(strict=True)) for arg in sys.argv[1:]]
helper = runpy.run_path(str(Path(__file__).with_name("verify-conditioned-warm-http.py")))
serve, receipt = helper["serve"], helper["receipt"]
route, start, timeline = helper["PREFIX"], helper["OPEN"], helper["STEPS"]
label = b"simumonde-synthetic-warm-record-v1\nrecord\t"


def demand(ok, failure):
    if not ok:
        raise RuntimeError(failure)


def failure(code):
    return 409, b"simumonde-request-error-v1\t" + code + b"\n"


def cursor_doc(operation, cursor):
    return f"simumonde-synthetic-warm-{operation}-v1\ncursor\t{cursor[0]}\t{cursor[1]}\n".encode("ascii")


def shaped_step(cursor, end, amount):
    base = cursor_doc("step", cursor)
    return base + f"step\t{end}\t{amount}\n".encode("ascii")


def process(work):
    with serve(rust, probe, data, bio, work, 14, timeout=145) as send:
        cursor, initial, _ = receipt(send(route+"open", start), "ready")
        expired_cursor = list(cursor)
        rows = []
        for end, level in timeline[:2]:
            cursor, before, observed = receipt(send(route+"step", shaped_step(cursor,end,level)), "ack")
            demand(before == initial and len(observed) == 1, "original run receipt differs")
            rows += observed
        demand(send(route+"export", cursor_doc("export", expired_cursor)) == failure(b"stale-warm-cursor"),
               "stale export unexpectedly succeeded")
        status, record = send(route+"export", cursor_doc("export",cursor))
        demand(status == 200 and record.startswith(label) and record.endswith(b"\n"), "no portable record")
        demand(send(route+"rebuild",record) == failure(b"warm-session-active"), "active rebind was not rejected")
        before_close = list(cursor)
        confirmed, _, _ = receipt(send(route+"close",cursor_doc("close",cursor)), "closed")
        demand(confirmed==cursor, "could not close original owner")
        payload = bytearray.fromhex(record[len(label):-1].decode("ascii"))
        payload[-44+20] ^= 1
        changed = label + payload.hex().encode("ascii") + b"\n"
        demand(send(route+"rebuild", changed) == failure(b"warm-prefix-mismatch"), "unverified record activated an owner")
        demand(send(route+"status") == failure(b"warm-session-absent"), "failed rebuild left owner active")
        cursor, matched_initial, last=receipt(send(route+"rebuild",record), "rebuilt")
        demand(cursor[0] != before_close[0] and cursor[1:] == before_close[1:]
               and matched_initial == initial and last[0][:-1] == rows[-1][:-1], "rebuild frontier or markers differ")
        end, level = timeline[2]
        demand(send(route+"step", shaped_step(before_close,end,level)) == failure(b"stale-warm-cursor"), "prior lease cursor was accepted")
        cursor, before, observed = receipt(send(route+"step",shaped_step(cursor,end,level)),"ack")
        demand(before == initial and len(observed)==1, "reconstructed suffix missing")
        rows += observed
        confirmed, _, _ = receipt(send(route+"close",cursor_doc("close",cursor)), "closed")
        demand(confirmed == cursor and send(route+"status") == failure(b"warm-session-absent"), "rebuilt owner still active")
    return rows

with tempfile.TemporaryDirectory() as work, ThreadPoolExecutor(max_workers=2) as pool:
    direct = [probe,"--condition-program", *helper["CONDITION"],data,*helper["PROFILE"],"exercise","0",
              "program","0:0","1000:0.15","2000:0","--","1000","2000","10000"]
    expected = pool.submit(subprocess.run,direct,cwd=work,capture_output=True,check=True,timeout=145)
    observed = process(work)
    outputs = expected.result().stdout.decode("ascii").splitlines()[2:]
bits = helper["bits"]
demand(len(outputs) == len(observed) == 3, "wrong proof length")
for raw, got in zip(outputs,observed):
    fields = raw.split("\t")
    demand(fields[0] == got[1] and bits(fields[1:]) == bits(got[3:6]),"direct native output differed")
print(json.dumps({"scope":"simumonde-native-http-record-rebuild-v1","native_rows_equal":3,
      "modified_record_refused_without_owner":True,"fresh_generation_confirmed":True,
      "old_cursor_refused":True,"active_owner_not_replaced":True,
      "native_checkpoint":False,"clinical_validation":False},sort_keys=True))
