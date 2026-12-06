#!/usr/bin/env python3
"""Offline authored-Pulse extension receipts preserve the observed frontier."""
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

here = Path(__file__).parent
tool = here / "p01-study.py"
functions = runpy.run_path(str(tool))
canonical, compare, digest, receipt = (
    functions[name] for name in ("canonical", "compare_timeline_receipts", "digest", "receipt")
)
test = runpy.run_path(str(here / "test-authored-timeline-receipt.py"))
SHORT, TRACE = (test[name] for name in ("request", "trace"))
IDENTITY = {key: ("abc"[i] * 64) for i, key in enumerate(sorted(functions["IDENTITIES"]))}


def extension():
    # Keep both legal short arms intact and add a real new command to the
    # input, plus its two receipts after the completed short frontier.
    full = SHORT.replace(b"sample-ms\t0", b"command\t4000\tshunt-model-coefficient\t0\nsample-ms\t0")
    full += b"sample-ms\t4000\nsample-ms\t6000\n"
    rows = TRACE.replace(b"\t20\t2\tsample-before-command", b"\t20\t3\tsample-before-command").splitlines()
    result = rows[:4]
    for arm in (b"reference", b"commanded"):
        kept = [row for row in rows[4:] if row.split(b"\t")[1] == arm]
        row = kept[-1].split(b"\t")
        result.extend(kept)
        result.append(b"\t".join((*row[:2], b"4000", b"4", *row[4:])))
        outcome = b"reference-no-action" if arm == b"reference" else b"accepted-by-model"
        result.append(b"\t".join((b"command", arm, b"4000", b"shunt-model-coefficient", b"0", outcome)))
        result.append(b"\t".join((*row[:2], b"6000", b"6", *row[4:])))
    return full, b"\n".join((*result, b""))


def pack(req, trace, who=IDENTITY):
    return canonical(receipt(req, trace, who))


def verify(short, long):
    return compare(short, digest(short), long, digest(long))


class AuthoredTimelineExtension(unittest.TestCase):
    def setUp(self):
        self.short = pack(SHORT, TRACE)
        self.extended, self.trace = extension()
        self.long = pack(self.extended, self.trace)

    def test_exact_prefixed_rows_and_commands_report_no_execution_or_restore(self):
        result = verify(self.short, self.long)
        self.assertEqual((result["frontier_ms"], result["matched_rows"], result["matched_command_receipts"]),
                         (3000, 8, 4))
        for key in ("solver_executed", "native_state_restored", "independent_execution_established",
                    "authenticity_established", "clinical_validation"):
            self.assertIs(result[key], False)

    def test_bind_receipt_pins_and_identical_runtime_inputs(self):
        with self.assertRaisesRegex(ValueError, "operator-supplied digest"):
            compare(self.short, "0" * 64, self.long, digest(self.long))
        alt = dict(IDENTITY)
        alt["technical_manifest_sha256"] = "9" * 64
        with self.assertRaisesRegex(ValueError, "execution identity"):
            verify(self.short, pack(self.extended, self.trace, alt))
        with self.assertRaisesRegex(ValueError, "profile or initial state"):
            verify(self.short, pack(self.extended.replace(b"female\t43", b"female\t44"), self.trace))
        with self.assertRaisesRegex(ValueError, "changes the prefix observation grid"):
            verify(self.short, self.short)

    def test_different_committed_observation_and_boundary_command_refused(self):
        drift = self.trace.replace(b"commanded\t3000\t3\t0.95", b"commanded\t3000\t3\t0.951")
        self.assertNotEqual(drift, self.trace)
        with self.assertRaisesRegex(ValueError, "commanded prefix differs at 3000"):
            verify(self.short, pack(self.extended, drift))
        insert = self.extended.replace(b"command\t4000\tshunt", b"command\t3000\tshunt")
        shifted = self.trace.replace(b"command\treference\t4000", b"command\treference\t3000").replace(
            b"command\tcommanded\t4000", b"command\tcommanded\t3000")
        for arm in (b"reference", b"commanded"):
            rows = shifted.splitlines(keepends=True)
            index = next(i for i, row in enumerate(rows) if row.startswith(b"command\t"+arm+b"\t3000\t"))
            rows[index-1], rows[index] = rows[index], rows[index-1]
            shifted = b"".join(rows)
        with self.assertRaisesRegex(ValueError, "control at or before"):
            verify(self.short, pack(insert, shifted))

    def test_cli_writes_no_files_and_refuses_native_or_wrong_pin_without_output(self):
        with tempfile.TemporaryDirectory() as directory:
            tmp = Path(directory)
            s, l = tmp / "short", tmp / "long"
            s.write_bytes(self.short)
            l.write_bytes(self.long)
            cmd = [sys.executable, "-B", str(tool.resolve()), "timeline-extension", str(s),
                   "--extended-receipt", str(l), "--receipt-sha", digest(self.short),
                   "--extended-receipt-sha", digest(self.long)]
            ok = subprocess.run(cmd, check=True, capture_output=True, cwd=tmp)
            self.assertEqual(json.loads(ok.stdout)["matched_rows"], 8)
            self.assertFalse(ok.stderr)
            for args in ((*cmd, "--pulse", "not-a-tool"), (*cmd[:-1], "0" * 64)):
                bad = subprocess.run(args, check=False, capture_output=True, cwd=tmp)
                self.assertEqual(bad.returncode, 2)
                self.assertFalse(bad.stdout)
            self.assertEqual(sorted(p.name for p in tmp.iterdir()), ["long", "short"])
            self.assertEqual(s.read_bytes(), self.short)
            self.assertEqual(l.read_bytes(), self.long)


if __name__ == "__main__":
    unittest.main()
