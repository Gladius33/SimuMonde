"""Recipient validation does not execute fixture bytes."""
import copy
import importlib.util
import runpy
from pathlib import Path
import tempfile
import unittest
from unittest import mock
import zipfile


FILE = Path(__file__).resolve().parents[1] / "receive-p01-external-host.py"
SPEC = importlib.util.spec_from_file_location("receive_host", FILE)
host = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(host)
TARGET = "x86_64-unknown-linux-gnu"
REVISION = "a" * 40
NAME = host.TARGETS[TARGET]


class HostRecipientTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.archive = Path(temp.name) / "fictional archive.zip"
        raw = b"not executable; evidence-format test only"
        self.evidence = {
            "schema": "simumonde-p01-external-integration-evidence-v1",
            "scope": "fictional-runtime-qualification", "publication_status": host.PUBLICATION,
            "target": TARGET, "revision": REVISION, "compiler": "rustc 1.100.1 (20ddd0171 2026-11-25)",
            "ticks": [0, 2, 2, 4], "host_binary_sha256": host.sha(raw),
            "core_sdk_sha256": "b" * 64, "p01_sdk_sha256": "c" * 64, "model_sha256": "d" * 64,
            "authored": {"phases": 6, "model_sha256": "e" * 64,
                         **dict.fromkeys(host.AUTHORED_TRUE, True)},
            **dict.fromkeys(host.TOP_TRUE, True),
        }
        self.files = {NAME: raw, "EXAMPLE.tsv": b"private fixture\n",
                      "README.txt": b"fictional scope\n",
                      "HOST-EVIDENCE.json": host.canonical(self.evidence)}

    def verify_bytes(self, data, revision=REVISION, target=TARGET):
        self.archive.write_bytes(data)
        return host.verify(self.archive, host.sha(data), revision, target)

    def test_alternate_gnu_userspace_pins_manifest_members_and_exact_resolution(self):
        helper = runpy.run_path(str(FILE.with_name("p01-alternate-gnu-userspace.py")))
        names = helper["NAMES"]
        outer = self.archive.parent
        source = outer / "provided"
        source.mkdir()
        for name in names:
            (source / name).write_bytes(name.encode())
        data = {"schema": helper["SCHEMA"], "glibc": "2.36",
                "members": {name: host.sha(name.encode()) for name in names}}
        manifest = outer / "manifest.json"
        raw = host.canonical(data)
        manifest.write_bytes(raw)
        output = outer / "new private"
        self.assertEqual(helper["prepare"](source, manifest, host.sha(raw), output), data)
        with self.assertRaisesRegex(ValueError, "manifest digest mismatch"):
            helper["prepare"](source, manifest, "a" * 64, outer / "wrong manifest")
        (source / "libm.so.6").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "member digest mismatch"):
            helper["prepare"](source, manifest, host.sha(raw), outer / "wrong library")
        expected = [f"\t{name} => {output / name} (0x123)" for name in names]
        listing = lambda rows: ("\n".join(rows) + "\n").encode()
        check = helper["verified_dependencies"]
        self.assertEqual(check(listing(["linux-vdso.so.1 (0x22)", *expected]), output), sorted(names))
        for changed in (
            expected[:-1] + ["libm.so.6 => /usr/lib/libm.so.6 (0x12)"],
            expected[:-1], expected + [expected[-1]],
            expected[:-1] + ["libm.so.6 => not found"],
        ):
            with self.assertRaises(ValueError):
                check(listing(changed), output)

    def test_external_host_pin_and_canonical_bytes_checked_without_execution(self):
        data = host.zip_bytes(self.files, NAME)
        with mock.patch.object(host.subprocess, "run", side_effect=AssertionError):
            self.assertEqual(self.verify_bytes(data), (self.evidence, self.files))
        with mock.patch.object(host.zipfile, "ZipFile", side_effect=AssertionError):
            with self.assertRaisesRegex(ValueError, "differs from the trusted pin"):
                host.verify(self.archive, "0" * 64, REVISION, TARGET)
        with self.assertRaisesRegex(ValueError, "noncanonical ZIP bytes"):
            self.verify_bytes(data + b"trailing bytes")

    def test_external_host_refuses_wrong_revision_scope_and_binary_evidence(self):
        data = host.zip_bytes(self.files, NAME)
        with self.assertRaisesRegex(ValueError, "revision"):
            self.verify_bytes(data, revision="b" * 40)
        values = (
            ("publication_status", "approved", "scope"),
            ("host_binary_sha256", "9" * 64, "binary"),
            ("ticks", [False, 2, 2, 4], "atomicity"),
        )
        for field, altered, error in values:
            with self.subTest(field=field):
                evidence = copy.deepcopy(self.evidence)
                evidence[field] = altered
                files = self.files | {"HOST-EVIDENCE.json": host.canonical(evidence)}
                with self.assertRaisesRegex(ValueError, error):
                    self.verify_bytes(host.zip_bytes(files, NAME))

    def test_external_host_member_allowlist_and_kind_refused_even_when_repinned(self):
        data = host.zip_bytes(self.files | {"unlisted.txt": b"bytes"}, NAME)
        with self.assertRaisesRegex(ValueError, "unexpected ZIP members"):
            self.verify_bytes(data)
        with zipfile.ZipFile(self.archive, "w", compression=zipfile.ZIP_STORED) as archive:
            for name, payload in sorted(self.files.items()):
                entry = host.member_spec(name, NAME)
                if name == NAME:
                    entry.external_attr = 0o120777 << 16
                archive.writestr(entry, payload)
        with self.assertRaisesRegex(ValueError, "member metadata"):
            self.verify_bytes(self.archive.read_bytes())

    def test_external_host_incompatible_platform_refused_before_execution(self):
        with mock.patch.object(host, "native_target", return_value="aarch64-apple-darwin"), \
                mock.patch.object(host.subprocess, "run", side_effect=AssertionError):
            with self.assertRaisesRegex(ValueError, "authorized native target"):
                host.smoke(self.evidence, self.files)

    def test_external_host_linux_abi_reports_old_glibc_before_staging_or_execution(self):
        class Checker:
            @staticmethod
            def check_linux_host(binary, target):
                if binary != b"not executable; evidence-format test only" or target != TARGET:
                    raise AssertionError("checker did not receive the verified executable")
                return "2.34", "2.33", False

        with mock.patch.object(host, "native_target", return_value=TARGET), \
                mock.patch.object(host.importlib.util, "module_from_spec", return_value=Checker()), \
                mock.patch.object(host.importlib.machinery.SourceFileLoader, "get_source", return_value=""), \
                mock.patch.object(host.tempfile, "TemporaryDirectory", side_effect=AssertionError), \
                mock.patch.object(host.subprocess, "run", side_effect=AssertionError):
            self.assertEqual(host.external_linux_abi(self.evidence, self.files), {
                "gnu_libc_symbol_floor": "2.34", "host_gnu_libc": "2.33",
                "host_has_declared_glibc_floor": False,
                "scope": "gnu-libc-version-requirements-only",
            })
            with self.assertRaisesRegex(ValueError, "older than the external executable symbol floor"):
                host.smoke(self.evidence, self.files)

    def test_external_host_linux_refuses_bad_elf_before_any_disposable_write(self):
        with mock.patch.object(host, "native_target", return_value=TARGET), \
                mock.patch.object(host.tempfile, "TemporaryDirectory", side_effect=AssertionError), \
                mock.patch.object(host.subprocess, "run", side_effect=AssertionError):
            with self.assertRaisesRegex(ValueError, "unsupported GNU ELF runtime"):
                host.smoke(self.evidence, self.files)

    def test_external_host_linux_deployment_baseline_is_separate_from_running_host(self):
        checker = mock.Mock()
        checker.check_linux_host.return_value = ("2.34", "2.41", True)
        checker.libc_version_key.side_effect = lambda value: tuple(map(int, value.split(".")))
        with mock.patch.object(host, "native_target", return_value=TARGET), \
                mock.patch.object(host.importlib.util, "module_from_spec", return_value=checker), \
                mock.patch.object(host.importlib.machinery.SourceFileLoader, "get_source", return_value=""), \
                mock.patch.object(host.tempfile, "TemporaryDirectory", side_effect=AssertionError), \
                mock.patch.object(host.subprocess, "run", side_effect=AssertionError):
            self.assertEqual(host.external_linux_abi(self.evidence, self.files, "2.34")
                             ["maximum_allowed_floor"], "2.34")
            with self.assertRaisesRegex(ValueError, "exceeds the authorized deployment baseline"):
                host.smoke(self.evidence, self.files, "2.9")
