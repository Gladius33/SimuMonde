import importlib.util
import json
import runpy
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from study_inputs import MANIFEST, REVISION, SCHEMA, WORKBOOK_SHA, digest, snapshot_data

spec = importlib.util.spec_from_file_location("study", Path(__file__).with_name("p01-study.py"))
study = importlib.util.module_from_spec(spec)
spec.loader.exec_module(study)


class InputSnapshot(unittest.TestCase):
    def test_hash_verified_snapshot_isolated_from_unlisted_and_changed_assets(self):
        with TemporaryDirectory() as work:
            root = Path(work) / "provider"
            root.mkdir()
            asset = root / "legit.json"
            asset.write_bytes(b"{}")
            (root / "unlisted.json").write_bytes(b"untrusted")
            body = json.dumps({"source_revision": REVISION, "source_workbook_sha256": WORKBOOK_SHA,
                               "files": [["legit.json", digest(b"{}")]]}).encode()
            (root / MANIFEST).write_bytes(body)
            dest = Path(work) / "snapshot"
            self.assertEqual(snapshot_data(root, dest), (digest(body), 1))
            self.assertFalse((dest / "unlisted.json").exists())
            asset.write_bytes(b"tampered")
            self.assertEqual((dest / asset.name).read_bytes(), b"{}")
            with self.assertRaises(ValueError):
                snapshot_data(root, Path(work) / "bad")

    def test_manifest_paths_and_symlink_are_not_admitted(self):
        with TemporaryDirectory() as work:
            root = Path(work) / "provider"
            root.mkdir()
            base = {"source_revision": REVISION, "source_workbook_sha256": WORKBOOK_SHA}
            for i, name in enumerate(("../outside.json", "/outside.json", "x//file.json", "x\\file.json")):
                (root / MANIFEST).write_text(json.dumps({**base, "files": [[name, "a" * 64]]}))
                with self.assertRaises(ValueError):
                    snapshot_data(root, Path(work) / f"bad{i}")
            outside = Path(work) / "outside.json"
            outside.write_text("{}")
            try:
                (root / "link.json").symlink_to(outside)
            except (OSError, NotImplementedError):
                return  # the traversal rejection above still runs on all hosts
            (root / MANIFEST).write_text(json.dumps({**base, "files": [["link.json", digest(b"{}")]]}))
            with self.assertRaises(ValueError):
                snapshot_data(root, Path(work) / "escape")


    def test_receipt_digest_and_no_clobber(self):
        with TemporaryDirectory() as work:
            dest = Path(work) / "study.json"
            request = SCHEMA + b"profile\tfake\n"
            output = (study.RESULT_HEADER + b"clinical-use-unsupported\n1\n2\n3\n")
            body = study.receipt(request, output, {key: "1" * 64 for key in study.IDENTITIES})
            raw = study.canonical(body)
            study.capture_file(dest, raw)
            self.assertEqual(study.read_receipt(dest), (body, request, output))
            with self.assertRaises(FileExistsError):
                study.capture_file(dest, b"overwrite")
            self.assertEqual(dest.read_bytes(), raw)
            body["result_sha256"] = "0" * 64
            dest.write_bytes(study.canonical(body))
            with self.assertRaises(ValueError):
                study.read_receipt(dest)

    def test_offline_copd_receipt_binds_result_schema_without_implying_exact_restart(self):
        with TemporaryDirectory() as work:
            dest = Path(work) / "study.json"
            request = (b"simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\n"
                       b"model\tcopd-roundtrip-audit-v1\nparameter\tcheckpoint-ms\t2000\n")
            result = (b"simumonde-api-copd-roundtrip-v1\tpulse-4.4.0\t5e29e5b\tclinical-use-unsupported\n"
                      b"agreement\tclock:bit-exact-observed\tsignals:differs\n1\n2\n")
            identities = {key: "1" * 64 for key in study.IDENTITIES}
            good = study.receipt(request, result, identities)
            study.capture_file(dest, study.canonical(good))
            self.assertEqual(study.read_receipt(dest), (good,request,result))
            for bad_request,bad_result in (
                (request.replace(b"copd-roundtrip-audit-v1",b"unlisted"),result),
                (request,result.replace(b"copd-roundtrip-v1",b"copd-support-v1")),
                (request,result.replace(b"clinical-use-unsupported", b"clinical-use-ready")),
            ):
                dest.write_bytes(study.canonical(study.receipt(bad_request,bad_result,identities)))
                with self.assertRaises(ValueError):
                    study.read_receipt(dest)

    def test_offline_study_uses_only_private_snapshots_of_verified_executables(self):
        with TemporaryDirectory() as work:
            root = Path(work)
            rust, pulse, assets = (root / p for p in ("rust", "pulse", "data"))
            rust.write_bytes(b"rust-original")
            pulse.write_bytes(b"pulse-original")
            assets.mkdir()
            (assets / "resource.json").write_bytes(b"{}")
            manifest = json.dumps({"source_revision":REVISION,"source_workbook_sha256":WORKBOOK_SHA,
                                   "files":[["resource.json",digest(b"{}")]]}).encode()
            (assets / MANIFEST).write_bytes(manifest)
            expected={"rust_api_sha256":digest(b"rust-original"),"pulse_probe_sha256":digest(b"pulse-original"),
                      "technical_manifest_sha256":digest(manifest)}
            request=SCHEMA+b"profile\tfake\n"
            output=study.RESULT_HEADER+b"clinical-use-unsupported\n1\n2\n3\n"

            def actual(args, **options):
                rust.write_bytes(b"replacement")
                pulse.write_bytes(b"replacement")
                self.assertEqual(Path(args[0]).read_bytes(),b"rust-original")
                self.assertEqual(Path(args[4]).read_bytes(),b"pulse-original")
                self.assertEqual(Path(args[5],MANIFEST).read_bytes(),manifest)
                self.assertIsNotNone(Path(args[0]).relative_to(options["cwd"]))
                self.assertEqual(options["input"],request)
                return output

            with patch.object(study,"collect_worker",side_effect=actual):
                self.assertEqual(study.run_study(rust,pulse,assets,expected,request),output)

            rust.write_bytes(b"rust-original")
            pulse.write_bytes(b"pulse-original")

            def changed_copy(args, **options):
                (Path(args[5])/"resource.json").write_bytes(b"unexpected change")
                return output

            with patch.object(study,"collect_worker",side_effect=changed_copy):
                with self.assertRaisesRegex(ValueError, "technical asset hash or size mismatch"):
                    study.run_study(rust,pulse,assets,expected,request)


    def test_untrusted_manifests_do_not_start_the_adapter(self):
        with TemporaryDirectory() as work:
            root = Path(work)
            rust, pulse, assets = (root / p for p in ("rust", "pulse", "data"))
            for binary in (rust, pulse):
                binary.write_text("not executable")
            with self.assertRaisesRegex(ValueError, "executables do not match"):
                study.run_study(rust, pulse, assets, {key: "1" * 64 for key in study.IDENTITIES},
                                SCHEMA)



    def test_parallel_window_uses_three_private_verified_roots(self):
        examples = runpy.run_path(str(Path(__file__).with_name("test-copd-window-receipt.py")))
        request, expected_output = examples["REQUEST"], examples["result"]()
        with TemporaryDirectory() as work:
            folder = Path(work)
            rust, pulse, assets = (folder / p for p in ("rust", "pulse", "data"))
            rust.write_bytes(b"private-rust")
            pulse.write_bytes(b"private-pulse")
            assets.mkdir()
            (assets / "resource.json").write_bytes(b"{}")
            raw = json.dumps({"source_revision":REVISION,"source_workbook_sha256":WORKBOOK_SHA,
                              "files":[["resource.json",digest(b"{}")]]}).encode()
            (assets / MANIFEST).write_bytes(raw)
            pins={"rust_api_sha256":digest(b"private-rust"),"pulse_probe_sha256":digest(b"private-pulse"),
                  "technical_manifest_sha256":digest(raw)}
            def run(args, **op):
                self.assertEqual(args[1], "request-window-parallel-stdin")
                self.assertEqual(op["input"], request)
                self.assertIs(op["window_error_frame"], True)
                roots = list(map(Path, args[3:]))
                self.assertEqual(len(set(roots)), 3)
                for root in roots:
                    self.assertEqual(root.parent, op["cwd"])
                    self.assertEqual(snapshot_data(root), (digest(raw), 1))
                return expected_output

            with patch.object(study,"parallel_window_supported",return_value=True):
                with patch.object(study,"collect_worker",side_effect=run) as worker:
                    result = study.run_study(rust,pulse,assets,pins,request,parallel_window=True)
                    self.assertEqual(result, expected_output)
                    self.assertEqual(worker.call_count,1)
                def modified(args, **options):
                    result = run(args,**options)
                    (Path(args[-1])/"resource.json").write_bytes(b"changed")
                    return result
                with patch.object(study,"collect_worker",side_effect=modified) as worker:
                    with self.assertRaisesRegex(ValueError,"technical asset hash or size mismatch"):
                        study.run_study(rust,pulse,assets,pins,request,parallel_window=True)
                    self.assertEqual(worker.call_count,1)
                with patch.object(study,"collect_worker",side_effect=ValueError("native refusal")) as worker:
                    with self.assertRaisesRegex(ValueError,"native refusal"):
                        study.run_study(rust,pulse,assets,pins,request,parallel_window=True)
                    self.assertEqual(worker.call_count,1)

    def test_parallel_window_preflight_does_not_fall_back_or_open_another_model(self):
        with patch.object(study,"snapshot_native") as check:
            with self.assertRaisesRegex(ValueError,"one fictional support window"):
                study.run_study(None,None,None,{},SCHEMA,parallel_window=True)
            window = runpy.run_path(str(Path(__file__).with_name("test-copd-window-receipt.py")))["REQUEST"]
            with patch.object(study,"parallel_window_supported",return_value=False):
                with self.assertRaisesRegex(ValueError,"only enabled on Linux"):
                    study.run_study(None,None,None,{},window,parallel_window=True)
            check.assert_not_called()


def load_tests(loader, tests, pattern):
    # The window extension is part of the installed study workflow.
    from test_window_prefix import WindowPrefix
    tests.addTests(loader.loadTestsFromTestCase(WindowPrefix))
    return tests


if __name__ == "__main__":
    unittest.main()
