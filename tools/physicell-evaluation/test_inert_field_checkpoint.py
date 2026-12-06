"""Portable checkpoint binding checks, without biological or native models."""
import unittest
from inert_field_checkpoint import RESUME_INPUT, RESUME_OUTPUT, checkpoint, exact_suffix, read_checkpoint, resume_input
from inert_field_ledger import canonical, receipt
from inert_field_ledger_verify import schedule
from test_inert_field_ledger import REQ, make_source, wire


def example():
    source=make_source()
    return canonical(receipt(REQ,source,wire(schedule(REQ,source)),"a"*64))


def example_suffix(boundary):
    source=make_source()
    expected=wire(schedule(REQ,source)).splitlines()[boundary+1:-1]
    return b"\n".join([RESUME_OUTPUT,f"boundary\t{boundary}".encode("ascii"),*expected,
                        f"complete\t{9-boundary}\t8\tend-credit-after-field-step-no-feedback".encode("ascii")])+b"\n"


class InertCheckpointTests(unittest.TestCase):
    def test_inert_checkpoint_binds_original_trace_schedule_binary_and_exact_boundary(self):
        full=example()
        c=checkpoint(full,3)
        self.assertEqual(read_checkpoint(full,canonical(c)),c)
        raw=resume_input(full,canonical(c))
        self.assertTrue(raw.startswith(RESUME_INPUT+b"\ntransfer\t0\t0\n"))
        self.assertTrue(b"\nboundary\t3\nstate\t0\t" in raw)
        for override in ({"rounded_stock":c["rounded_stock"]+1},{"boundary":4},
                         {"state_binary64_hex":list(reversed(c["state_binary64_hex"]))},
                         {"field_binary_sha256":"b"*64},{"transfer_sha256":"c"*64}):
            with self.assertRaisesRegex(ValueError,"does not match"):
                read_checkpoint(full,canonical({**c,**override}))

    def test_inert_checkpoint_requires_exact_native_suffix_and_does_not_restore_source_solver(self):
        full=example()
        for split in (1,3,7):
            saved=canonical(checkpoint(full,split))
            result=exact_suffix(full,saved,example_suffix(split))
            self.assertEqual(result["matched_rows"],9-split)
            self.assertFalse(result["source_solver_restored"])
            self.assertFalse(result["clinical_validation"])
            with self.assertRaisesRegex(ValueError,"suffix differs"):
                exact_suffix(full,saved,example_suffix(split).replace(b"end-credit",b"different"))


    def test_inert_checkpoint_checks_identity_before_any_native_resume(self):
        from pathlib import Path
        import tempfile
        from unittest.mock import patch
        from resume_inert_field import reopen
        original=example()
        c=checkpoint(original,3)
        with tempfile.TemporaryDirectory() as work:
            binary=Path(work)/"not-a-native-executable"
            binary.write_bytes(b"not the approved bytes")
            with patch("resume_inert_field.platform.machine",return_value="x86_64"), patch("resume_inert_field.sys.platform","linux"), patch("resume_inert_field.field_capture",side_effect=AssertionError):
                with self.assertRaisesRegex(ValueError,"approved identity"):
                    reopen(original,canonical(c),binary)
                with self.assertRaisesRegex(ValueError,"does not match"):
                    reopen(original,canonical({**c,"boundary":5}),binary)


if __name__=="__main__":
    unittest.main()
