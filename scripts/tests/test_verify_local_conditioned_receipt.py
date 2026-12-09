"""Portable record conformance; shaped fixture only, not a native execution."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from test_local_experiment_json import client, comparison, conditioned_panel, raw


SCRIPT = Path(__file__).resolve().parents[1] / "verify-local-conditioned-receipt.py"
REVISION = "a" * 40
KIT_SHA = "b" * 64


def encoded(value):
    return (json.dumps(value, separators=(",", ":"), sort_keys=True) + "\n").encode("ascii")


def record(document):
    req = client.digest(client.compile_request(document))
    output = ("simumonde-fictional-study-route-v1\tpulse-4.4.0\tfictional-provider-owned-physiology-only\t"
              "native-result\tno-fallback-no-coupling\n"
              "simumonde-comparison-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t1000\t5\tobserved-prefix-exact\n")
    for at in comparison()["sample_ms"]:
        output += f"pair\t{at}\t100\t70\t16\t100\t{70 if at<=1000 else 71}\t16\n"
    return {"schema": "simumonde-fictional-experiment-json-result-v1", "action": "run",
            "document_sha256": client.digest(document), "compiled_request_sha256": req,
            "receipt": {"schema": "simumonde-local-study-kit-receipt-v2", "revision": REVISION,
                        "kit_sha256": KIT_SHA, "runtime_sha256": "c" * 64, "program_sha256": "d" * 64,
                        "request_sha256": req, "output_sha256": client.digest(output.encode("ascii")),
                        "selected_engine": "pulse-4.4.0", "native_executed": True,
                        "provider_identity": {"scope": "entrypoint-and-explicit-assets-not-transitive-runtime",
                                              "entrypoint_sha256": "e" * 64,
                                              "technical_asset_manifest_sha256": "f" * 64},
                        "rendered_output": output, "includes_vendor_assets": False,
                        "state_coupling": False, "clinical_validation": False, "delivery_authorized": False}}


class VerifyConditionedRecord(unittest.TestCase):
    def invoke(self, document, receipt, *, record_sha=None, revision=REVISION, panel=False):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            request, output = folder / "scenario.json", folder / "record.json"
            request.write_bytes(document)
            output.write_bytes(receipt)
            return subprocess.run([sys.executable, "-B", str(SCRIPT), *(["--panel"] if panel else []), str(request), str(output),
                                   "--document-sha256", client.digest(document), "--record-sha256",
                                   record_sha or client.digest(receipt), "--kit-sha256", KIT_SHA,
                                   "--revision", revision], capture_output=True, timeout=15)

    def test_pinned_wrapper_and_fictional_prefix_rechecked_offline(self):
        document = raw(comparison())
        result = self.invoke(document, encoded(record(document)))
        self.assertEqual(result.returncode, 0, result.stderr)
        proof = json.loads(result.stdout)
        self.assertEqual((proof["frontier_ms"], proof["sample_count"], proof["common_prefix_count"]),
                         (1000, 5, 3))
        for flag in ("native_executed_by_verifier", "clinical_validation", "authenticity_established",
                     "independent_execution_established"):
            self.assertIs(proof[flag], False)

    def test_refuses_wrong_revision_digests_and_resealed_rows(self):
        document = raw(comparison())
        envelope = record(document)
        good = encoded(envelope)
        edited = envelope["receipt"]["rendered_output"].replace(
            "pair\t1000\t100\t70\t16\t100\t70", "pair\t1000\t100\t70\t16\t100\t71")
        envelope["receipt"].update(rendered_output=edited, output_sha256=client.digest(edited.encode("ascii")))
        forged = encoded(envelope)
        for result in (self.invoke(document, good, revision="e" * 40),
                       self.invoke(document, forged, record_sha=client.digest(good)),
                       self.invoke(document, forged),
                       self.invoke(raw({**comparison(), "profile": {**comparison()["profile"], "age_years": "40"}}), good),
                       self.invoke(document, good.replace(b'"action":"run"', b'"action":"check"'))):
            self.assertEqual(result.returncode, 2, result.stderr)
            self.assertEqual(result.stdout, b"")


    def test_both_pinned_panel_profiles_are_verified_without_native_execution(self):
        document = raw(conditioned_panel())
        result = self.invoke(document, encoded(panel_record(document)), panel=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        proof = json.loads(result.stdout)
        self.assertEqual([(r["label"], r["sample_count"], r["common_prefix_count"]) for r in proof["rows"]],
                         [("cedar", 5, 3), ("sage", 5, 3)])
        self.assertTrue(proof["shared_declared_native_setup"])
        self.assertFalse(proof["native_executed_by_verifier"])
        self.assertFalse(proof["authenticity_established"])

    def test_panel_refuses_reordered_mixed_setup_or_invalid_second_receipt(self):
        document = raw(conditioned_panel())
        for failure in ("reordered", "wrong_setup", "second_prefix", "preflight", "wrong_record_pin", "partial"):
            with self.subTest(failure=failure):
                report = panel_record(document)
                expected = client.digest(encoded(report))
                inner = report["rows"][1]["result"]["receipt"]
                if failure == "reordered":
                    report["rows"].reverse()
                elif failure == "wrong_setup":
                    inner["provider_identity"]["entrypoint_sha256"] = "9" * 64
                elif failure == "second_prefix":
                    edited = inner["rendered_output"].replace(
                        "pair\t1000\t100\t70\t16\t100\t70", "pair\t1000\t100\t70\t16\t100\t71")
                    inner.update(rendered_output=edited, output_sha256=client.digest(edited.encode("ascii")))
                elif failure == "preflight":
                    report["native_executed"] = False
                elif failure == "wrong_record_pin":
                    expected = "0" * 64
                else:
                    report["rows"].pop()
                result = self.invoke(document, encoded(report), panel=True,
                                     record_sha=expected if failure == "wrong_record_pin" else None)
                self.assertEqual((result.returncode, result.stdout), (2, b""), result.stderr)


def panel_record(document):
    rows = [{"label": label, "input_sha256": client.digest(body),
             "request_sha256": client.digest(wire), "result": record(body)}
            for label, body, wire in client.conditioned_panel_documents(document)]
    return {"schema": "simumonde-fictional-conditioned-panel-result-v1",
            "document_sha256": client.digest(document), "engine": "pulse-4.4.0", "rows": rows,
            "native_executed": True, "cross_profile_state_coupling": False,
            "clinical_validation": False, "delivery_authorized": False}
