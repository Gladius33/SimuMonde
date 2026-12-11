import importlib.util
import io
from pathlib import Path
import tempfile
import unittest
import warnings
import zipfile

spec = importlib.util.spec_from_file_location("kit", Path(__file__).resolve().parents[1] / "p01-offline-kit.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
REV = "a" * 40


def members():
    # Bytes must never be treated as Python code during verification.
    files = {path: b'raise AssertionError("bundle content executed")\n' for path in kit.HELPERS}
    files[kit.ARCHIVE] = b"stub archive for shape tests"
    files[kit.MANIFEST] = kit.canonical(kit.metadata(files, REV))
    return files


class OfflineKit(unittest.TestCase):
    def test_paired_study_kit_pins_one_source_helper_without_native_assets(self):
        for receipt in (False, True):
            with tempfile.TemporaryDirectory() as work:
                kit_path = Path(work) / "paired.zip"
                opts = dict(with_router=True, with_receipt=receipt)
                def package(with_study):
                    kw = opts | {"with_provider_study": with_study}
                    files = {path: b"source, never imported" for path in kit.helper_paths(False, **kw)}
                    files[kit.ARCHIVE] = b"stub archive"
                    files[kit.MANIFEST] = kit.canonical(kit.metadata(files, REV, **kw))
                    return files
                for with_study in (False, True):
                    files = package(with_study)
                    payload = kit.encode(files)
                    kit_path.write_bytes(payload)
                    manifest, parsed = kit.check_kit(kit_path, kit.sha(payload), REV, with_router=True)
                    self.assertEqual(parsed, files)
                    self.assertFalse(manifest["includes_native_provider"])
                    self.assertEqual("paired_provider_study_helper" in manifest, with_study)
                files = package(True)
                for other in ({"libbiogears.so": b"forbidden"}, {kit.PROVIDER_STUDY: b"substituted source"}):
                    payload = kit.encode(files | other)
                    kit_path.write_bytes(payload)
                    with self.assertRaises(ValueError):
                        kit.check_kit(kit_path, kit.sha(payload), REV, with_router=True)
                with self.assertRaises(ValueError):
                    kit.helper_paths(False, with_provider_study=True)

    def test_paired_observation_kit_rejects_an_incomplete_contract_bundle(self):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "readout.zip"
            opts = dict(with_router=True, with_provider_study=True, with_provider_readout=True)
            files = {name: b"source only" for name in kit.helper_paths(False, **opts)}
            files[kit.ARCHIVE] = b"stub archive"
            files[kit.MANIFEST] = kit.canonical(kit.metadata(files, REV, **opts))
            data = kit.encode(files)
            path.write_bytes(data)
            manifest, checked = kit.check_kit(path, kit.sha(data), REV, with_router=True)
            self.assertEqual(checked, files)
            self.assertEqual(manifest["paired_provider_readout"], "source-only-separate-observations")
            for name in kit.PROVIDER_READOUT:
                data = kit.encode({k:v for k,v in files.items() if k != name})
                path.write_bytes(data)
                with self.assertRaises(ValueError):
                    kit.check_kit(path, kit.sha(data), REV, with_router=True)

    def test_pbpk_kit_is_source_only_and_rejects_all_unlisted_vendor_assets(self):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "optional.zip"
            files = {name: b"not imported" for name in kit.helper_paths(False, with_pbpk=True)}
            files[kit.ARCHIVE] = b"stub runtime"
            files[kit.MANIFEST] = kit.canonical(kit.metadata(files, REV, with_pbpk=True))
            raw = kit.encode(files)
            path.write_bytes(raw)
            for args in ({}, {"with_router": True}, {"with_pbpk": True, "with_osp": True}):
                with self.assertRaises(ValueError):
                    kit.check_kit(path, kit.sha(raw), REV, **args)
            meta, parsed = kit.check_kit(path, kit.sha(raw), REV, with_pbpk=True)
            self.assertEqual(parsed, files)
            self.assertEqual(meta["schema"], kit.PBPK_REFERENCE_SCHEMA)
            self.assertFalse(meta["includes_native_provider"])
            self.assertEqual(meta["pbpk_reference_helpers"], "source-only-no-runtime-no-models")
            for name in ("icg_body_flat.xml", "roadrunner.so", "vendor.whl"):
                bad = kit.encode(files | {name: b"forbidden"})
                path.write_bytes(bad)
                with self.assertRaises(ValueError):
                    kit.check_kit(path, kit.sha(bad), REV, with_pbpk=True)

    def test_pbpk_receipt_offline_distinguishes_preflight_and_rechecks_all_native_cells(self):
        import base64
        import runpy
        t = runpy.run_path(str(Path(__file__).resolve().parents[1] / "verify-pbpk-reference-receipt.py"))
        model, scope = t["MODEL"], t["SCOPE"]
        request = b"simumonde-pbpk-reference-pair-v1\nreference-circulation-permille\t940\nalternate-circulation-permille\t1060\n"
        row = dict(schema="simumonde-p01-published-pbpk-kit-receipt-v1", scope=scope, revision=REV,
                   kit_sha256="b" * 64, runtime_sha256="c" * 64, binary_sha256="d" * 64,
                   request_sha256=kit.sha(request), model_sha256=model,
                   native_executed=False, administration_simulated=False, clinical_validation=False,
                   includes_vendor_assets=False, release_authorized=False,
                   preflight=f"simumonde-pbpk-reference-preflight-v1\t{scope}\t{model}\t940\t1060\tnot-executed")

        def verify(record, require, channel=None):
            raw = kit.canonical(record)
            return t["verified"](raw, kit.sha(raw), row["kit_sha256"], REV, request, require, channel)

        self.assertFalse(verify(row, False)["native_execution_recorded"])
        with self.assertRaisesRegex(ValueError, "does not record"):
            verify(row, True)
        lines = [f"simumonde-pbpk-reference-native-v1\t2.11.0\t{model}\t{scope}",
                 "columns\tprofile\thalf-model-minute\tcvode-4-normalized\trk45-4-normalized"]
        for arm, level in ((940, 0.3), (1060, 0.4)):
            for step in range(41):
                v = level if step else 1
                lines.append(f"row\t{arm}\t{step}\t{v}\t0\t0\t0\t{v}\t0\t0\t0")
        lines.append("complete\t82\tno-patient-treatment-or-outcomes")

        def native(result):
            raw = ("\n".join(result) + "\n").encode()
            return row | {"native_executed": True, "exact_process_repeats": 2,
                          "result_sha256": kit.sha(raw), "result_base64": base64.b64encode(raw).decode()}

        good = verify(native(lines), True)
        self.assertEqual(good["compared_values"], 328)
        self.assertFalse(good["solver_executed_by_verifier"] or good["authentic_execution_established"])
        first = verify(native(lines), False, "venous-plasma")["projection"]
        self.assertEqual((first["unit"], first["source_clock"], len(first["samples"])),
                         ("normalized-ratio", "half-model-minute", 82))
        self.assertEqual(first["samples"][41], {"branch": "alternate", "profile_permille": 1060,
                                              "half_model_minute": 0, "cvode": 1.0, "rk45": 1.0})
        self.assertEqual(first["samples"][81]["cvode"], 0.4)
        self.assertTrue(all(x["cvode"] == x["rk45"] == 0
                            for x in verify(native(lines), True, "liver-cell")["projection"]["samples"]))
        with self.assertRaisesRegex(ValueError, "does not record"):
            verify(row, False, "liver-cell")
        with self.assertRaisesRegex(ValueError, "unknown numerical channel"):
            verify(native(lines), True, "mass")
        bumped = lines[:]
        bumped[65] = bumped[65].replace("0.4", "0.5", 1)
        with self.assertRaisesRegex(ValueError, "numerical comparison differs"):
            verify(native(bumped), True, "arterial-plasma")

    def test_exact_kit_verification_is_nonexecuting_and_binds_expected_revision(self):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "kit.zip"
            files = members()
            canonical = kit.encode(files)
            self.assertEqual(kit.encode(dict(reversed(tuple(files.items())))), canonical)
            path.write_bytes(canonical)
            manifest, parsed = kit.check_kit(path, kit.sha(canonical), REV)
            self.assertEqual(parsed, files)
            self.assertEqual(manifest["members"][kit.ARCHIVE]["sha256"], kit.sha(files[kit.ARCHIVE]))
            for digest, revision in (("0" * 64, REV), (kit.sha(canonical), "b" * 40)):
                with self.assertRaises(ValueError):
                    kit.check_kit(path, digest, revision)

    def test_offline_kit_rejects_extra_duplicate_modified_or_noncanonical_members(self):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "kit.zip"
            files = members()
            stream = io.BytesIO(kit.encode(files))
            with warnings.catch_warnings(), zipfile.ZipFile(stream, "a") as archive:
                warnings.simplefilter("ignore", UserWarning)
                archive.writestr(kit.ARCHIVE, b"duplicate")
            invalid = (
                kit.encode({**files, "../escape": b"no"}),
                kit.encode({**files, kit.HELPERS[0]: b"modified"}),
                kit.encode(files) + b"trailing",
                stream.getvalue(),
            )
            for payload in invalid:
                path.write_bytes(payload)
                with self.assertRaises(ValueError):
                    kit.check_kit(path, kit.sha(payload), REV)


    def test_extract_writes_only_checked_bytes_and_never_clobbers(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            path = folder / "kit.zip"
            data = members()
            payload = kit.encode(data)
            path.write_bytes(payload)
            _, checked = kit.check_kit(path, kit.sha(payload), REV)
            destination = folder / "operator"
            kit.extract_fresh(destination, checked)
            self.assertEqual({p.relative_to(destination).as_posix(): p.read_bytes()
                              for p in destination.rglob("*") if p.is_file()}, data)
            with self.assertRaises(FileExistsError):
                kit.extract_fresh(destination, checked)
            self.assertEqual((destination / kit.MANIFEST).read_bytes(), data[kit.MANIFEST])


    def test_osp_kit_requires_explicit_kind_and_contains_no_vendor_members(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            path=folder/"osp.zip"
            sources={name:b"source only" for name in kit.helper_paths(True)}
            files=sources|{kit.ARCHIVE:b"stub runtime"}
            files[kit.MANIFEST]=kit.canonical(kit.metadata(files,REV,True))
            raw=kit.encode(files)
            path.write_bytes(raw)
            with self.assertRaises(ValueError):
                kit.check_kit(path,kit.sha(raw),REV)
            manifest,got=kit.check_kit(path,kit.sha(raw),REV,with_osp=True)
            self.assertEqual(got,files)
            self.assertFalse(manifest["includes_native_provider"])
            self.assertEqual(manifest["osp_reference_helpers"],"source-only-no-runtime-no-fixtures")
            unsafe=kit.encode(files|{"libOSPSuite.SimModelNative.so":b"not an allowed input"})
            path.write_bytes(unsafe)
            with self.assertRaises(ValueError):
                kit.check_kit(path,kit.sha(unsafe),REV,with_osp=True)

    def test_osp_transport_kit_has_separate_kind_and_never_admits_native_assets(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            path=folder/"transport.zip"
            sources={name:b"source only" for name in kit.helper_paths(False,True)}
            files=sources|{kit.ARCHIVE:b"stub runtime"}
            files[kit.MANIFEST]=kit.canonical(kit.metadata(files,REV,with_transport=True))
            raw=kit.encode(files)
            path.write_bytes(raw)
            for args in ({},{"with_osp":True},{"with_osp":True,"with_transport":True}):
                with self.assertRaises(ValueError):
                    kit.check_kit(path,kit.sha(raw),REV,**args)
            manifest,got=kit.check_kit(path,kit.sha(raw),REV,with_transport=True)
            self.assertEqual(got,files)
            self.assertEqual(manifest["schema"],kit.TRANSPORT_SCHEMA)
            self.assertFalse(manifest["includes_native_provider"])
            self.assertEqual(manifest["osp_transport_helpers"],"source-only-no-runtime-no-fixtures")
            for name in ("PKModelCoreCaseStudy_01.xml","libOSPSuite.SimModelNative.so"):
                extra=kit.encode(files|{name:b"not an executable kit input"})
                path.write_bytes(extra)
                with self.assertRaises(ValueError):
                    kit.check_kit(path,kit.sha(extra),REV,with_transport=True)

    def test_explicit_study_router_kind_keeps_all_vendor_models_and_runtime_files_out(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            path=folder/"router.zip"
            sources={name:b"source only" for name in kit.helper_paths(False,False,True)}
            files=sources|{kit.ARCHIVE:b"stub runtime"}
            files[kit.MANIFEST]=kit.canonical(kit.metadata(files,REV,with_router=True))
            raw=kit.encode(files)
            path.write_bytes(raw)
            for args in ({},{"with_osp":True},{"with_transport":True},
                         {"with_transport":True,"with_router":True}):
                with self.assertRaises(ValueError):
                    kit.check_kit(path,kit.sha(raw),REV,**args)
            manifest,got=kit.check_kit(path,kit.sha(raw),REV,with_router=True)
            self.assertEqual(got,files)
            self.assertEqual(manifest["schema"],kit.ROUTER_SCHEMA)
            self.assertFalse(manifest["includes_native_provider"])
            self.assertEqual(manifest["study_router_helpers"],"source-only-no-runtime-no-fixtures")
            for name in ("tools/physicell-evaluation/heterogeneity","PKModelCoreCaseStudy_01.xml"):
                extra=kit.encode(files|{name:b"never packaged"})
                path.write_bytes(extra)
                with self.assertRaises(ValueError):
                    kit.check_kit(path,kit.sha(extra),REV,with_router=True)


    def test_receipt_router_v2_requires_exact_member_and_manifest_without_changing_v1(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            path = folder / "router.zip"
            sources = {name: b"source only" for name in kit.helper_paths(False, with_router=True, with_receipt=True)}
            files = sources | {kit.ARCHIVE: b"stub runtime"}
            manifest = kit.metadata(files, REV, with_router=True, with_receipt=True)
            packed = files | {kit.MANIFEST: kit.canonical(manifest)}
            raw = kit.encode(packed)
            path.write_bytes(raw)
            result, blobs = kit.check_kit(path, kit.sha(raw), REV, with_router=True)
            self.assertEqual(result["schema"], kit.ROUTER_RECEIPT_SCHEMA)
            self.assertEqual(kit.report(result, kit.sha(raw), False)["conditioned_receipt_verifier"],
                             "source-only-no-provider-execution")
            self.assertFalse(result["includes_native_provider"])
            self.assertEqual(blobs[kit.RECEIPT_VERIFIER], sources[kit.RECEIPT_VERIFIER])
            with self.assertRaises(ValueError):
                kit.check_kit(path, kit.sha(raw), REV)
            with self.assertRaises(ValueError):
                kit.helper_paths(False, with_receipt=True)
            for variant in (
                {k: v for k, v in packed.items() if k != kit.RECEIPT_VERIFIER},
                packed | {kit.MANIFEST: kit.canonical(kit.metadata(files, REV, with_router=True))},
                packed | {kit.RECEIPT_VERIFIER: b"changed helper"},
                packed | {"receipt.json": b"not a permitted recipient member"},
            ):
                changed = kit.encode(variant)
                path.write_bytes(changed)
                with self.assertRaises(ValueError):
                    kit.check_kit(path, kit.sha(changed), REV, with_router=True)


if __name__ == "__main__":
    unittest.main()
