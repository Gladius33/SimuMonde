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


if __name__ == "__main__":
    unittest.main()
