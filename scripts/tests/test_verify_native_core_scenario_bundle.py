"""Regression cases for the shipped core-only Cargo graph and artifact guard."""

from copy import deepcopy
import hashlib
import io
import json
from pathlib import Path
import runpy
import struct
import tarfile
import tempfile
import unittest
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parents[1]
TOOLS = runpy.run_path(str(SCRIPTS / "export-native-headless.py"))
SELECTION = TOOLS["SELECTIONS"]["core"]
CORE_ID = "path+file:///synthetic/core#simumonde-core@0.1.0"


def artifact(kind, name, **changes):
    return {
        "package_id": CORE_ID, "target": {"kind": [kind], "name": name},
        "features": [], "fresh": False, "profile": {"test": False},
    } | changes


class CoreOnlyArtifacts(unittest.TestCase):
    def test_exact_clean_core_library_and_scenario_are_required(self):
        library = artifact("lib", "simumonde_core")
        scenario = artifact("bin", "simumonde-scenario")
        check = TOOLS["assert_isolated_core_artifacts"]
        check([library, scenario], CORE_ID)
        for label, sequence in (
            ("other package", [library, scenario, artifact("lib", "simumonde_agents",
                package_id="agents")]),
            ("other binary", [library, scenario, artifact("bin", "simumonde-navigation-http")]),
            ("build script", [library, scenario, artifact("custom-build", "build-script-build")]),
            ("feature", [library, artifact("bin", "simumonde-scenario", features=["economy"])]),
            ("cache reuse", [library, artifact("bin", "simumonde-scenario", fresh=True)]),
            ("test", [library, artifact("bin", "simumonde-scenario", profile={"test": True})]),
            ("duplicate", [library, scenario, scenario]),
            ("missing library", [scenario]),
        ):
            with self.subTest(label=label), self.assertRaisesRegex(ValueError, "core-only"):
                check(sequence, CORE_ID)


class CoreOnlyResolvedGraph(unittest.TestCase):
    def test_only_the_reachable_root_with_no_features_is_allowed(self):
        check = TOOLS["cargo_inventory"]
        version = TOOLS["audit_inventory"](SELECTION)[0]["version"]
        unrelated = "path+file:///synthetic/unused#simumonde-agents@0.1.0"
        metadata = {
            "packages": [
                {"id": CORE_ID, "name": "simumonde-core", "version": version, "source": None,
                 "targets": [{"name": "simumonde-scenario", "kind": ["bin"]}]},
                {"id": unrelated, "name": "simumonde-agents", "version": version,
                 "source": None, "targets": []},
            ],
            "resolve": {
                "root": CORE_ID,
                "nodes": [
                    {"id": CORE_ID, "features": [], "deps": []},
                    {"id": unrelated, "features": ["economy"], "deps": []},
                ],
            },
        }

        def inventory(document):
            with patch.dict(check.__globals__, {"run": lambda *args, **kwargs: json.dumps(document)}):
                return check(SELECTION, "x86_64-unknown-linux-gnu", {}, CORE_ID, ["bin"])

        self.assertEqual(inventory(metadata), [{
            "name": "simumonde-core", "version": version, "origin": "workspace",
            "features": [], "dependencies": [],
        }])
        for label in ("reachable optional domain", "extra core feature", "non-workspace origin",
                      "renamed target", "wrong root"):
            with self.subTest(label=label):
                altered = deepcopy(metadata)
                if label == "reachable optional domain":
                    altered["resolve"]["nodes"][0]["deps"] = [{"pkg": unrelated}]
                elif label == "extra core feature":
                    altered["resolve"]["nodes"][0]["features"] = ["physiology"]
                elif label == "non-workspace origin":
                    altered["packages"][0]["source"] = "registry+synthetic"
                elif label == "renamed target":
                    altered["packages"][0]["targets"][0]["name"] = "other"
                else:
                    altered["resolve"]["root"] = unrelated
                with self.assertRaises(ValueError):
                    inventory(altered)


class NativeProgramHeaders(unittest.TestCase):
    def setUp(self):
        self.verify = runpy.run_path(str(SCRIPTS / "verify-native-core-scenario-bundle.py"))

    def test_native_target_must_match_local_os_and_architecture(self):
        check = self.verify["native_target"]
        self.assertEqual(check("x86_64-pc-windows-msvc", "Windows", "AMD64"), ("Windows", "x86_64"))
        self.assertEqual(check("aarch64-apple-darwin", "Darwin", "arm64"), ("Darwin", "aarch64"))
        self.assertEqual(check("x86_64-unknown-linux-gnu", "Linux", "x86_64"), ("Linux", "x86_64"))
        for target, system, cpu in [
            ("aarch64-pc-windows-msvc", "Windows", "AMD64"),
            ("x86_64-apple-darwin", "Darwin", "arm64"),
            ("x86_64-pc-windows-msvc", "Linux", "x86_64"),
            ("x86_64-pc-windows-gnu", "Windows", "AMD64"),
            ("x86_64-apple-darwin/other", "Darwin", "x86_64"),
        ]:
            with self.subTest(target=target, system=system), self.assertRaisesRegex(ValueError, "native"):
                check(target, system, cpu)

    def test_pe_elf_and_macho_headers_are_checked_but_never_executed(self):
        # Only header-shaped test bytes; these are not valid runnable binaries.
        elf = bytearray(64)
        elf[:7] = b"\x7fELF\x02\x01\x01"
        struct.pack_into("<HH", elf, 16, 3, 62)
        macho = bytearray(64)
        struct.pack_into("<4sIII", macho, 0, b"\xcf\xfa\xed\xfe", 0x100000C, 0, 2)
        pe = bytearray(90)
        pe[:2] = b"MZ"
        struct.pack_into("<I", pe, 60, 64)
        struct.pack_into("<4sHHIIIHHH", pe, 64, b"PE\0\0", 0x8664, 1, 0, 0, 0, 240, 2, 0x020B)
        match = self.verify["executable_header"]
        with tempfile.TemporaryDirectory() as directory:
            for system, arch, valid, replacements in [
                ("Linux", "x86_64", elf, [(18, b"\xb7"), (16, b"\x01")]),
                ("Darwin", "aarch64", macho, [(4, b"\x07"), (12, b"\x01")]),
                ("Windows", "x86_64", pe, [(68, b"\x64\xaa"), (60, b"\xff\xff\xff\xff"),
                                            (88, b"\x0b\x01"), (86, b"\x02\x20")]),
            ]:
                with self.subTest(system=system), patch.dict(
                    match.__globals__, {"native_target": lambda target: (system, arch)}
                ):
                    path = Path(directory) / "synthetic-program"
                    path.write_bytes(valid)
                    match(path, "synthetic")
                    for offset, raw in replacements:
                        sample = bytearray(valid)
                        sample[offset:offset + len(raw)] = raw
                        path.write_bytes(sample)
                        with self.assertRaisesRegex(ValueError, "scenario executable"):
                            match(path, "synthetic")
                    path.write_bytes(valid[:32])
                    with self.assertRaisesRegex(ValueError, "truncated"):
                        match(path, "synthetic")
class PinnedRecipientArchive(unittest.TestCase):
    def setUp(self):
        self.stage = runpy.run_path(str(SCRIPTS / "verify-native-core-scenario-bundle.py"))[
            "stage_pinned_archive"]
        self.files = {
            "QUICKSTART.md": b"demo",
            "plans/smoke.plan": b"add 0 2\n",
            "bin/simumonde-scenario": b"test bytes are staged, not executed",
        }

    def write_tar(self, path, *, change=None):
        def row(name, old):
            return f"{hashlib.sha256(old).hexdigest()}  {name}\n".encode("ascii")
        manifest = b"".join(row(name, old) for name, old in self.files.items())
        entries = [(name, data, tarfile.REGTYPE) for name, data in self.files.items()]
        entries.append(("SHA256SUMS", manifest, tarfile.REGTYPE))
        if change:
            change(entries)
        with tarfile.open(path, "w:", format=tarfile.USTAR_FORMAT) as writer:
            for name, data, kind in entries:
                member = tarfile.TarInfo(name)
                member.type = kind
                member.size = len(data)
                member.linkname = "plans/smoke.plan" if kind == tarfile.SYMTYPE else ""
                writer.addfile(member, io.BytesIO(data))
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def test_pinned_recipient_archive_stages_only_exact_fixed_members(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            archive, output = root / "input.tar", root / "staging"
            sha = self.write_tar(archive)
            with self.assertRaisesRegex(ValueError, "digest mismatch"):
                self.stage(archive, "0" * 64, output, "simumonde-scenario")
            self.assertFalse(output.exists())
            self.stage(archive, sha, output, "simumonde-scenario")
            self.assertEqual({p.relative_to(output).as_posix(): p.read_bytes()
                              for p in output.rglob("*") if p.is_file()}, self.files)
            self.assertEqual(hashlib.sha256(archive.read_bytes()).hexdigest(), sha)

    def test_pinned_recipient_archive_refuses_unexpected_links_duplicates_and_bad_members(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            cases = {
                "traversal": lambda rows: rows.append(("../outside", b"x", tarfile.REGTYPE)),
                "duplicate": lambda rows: rows.append(rows[0]),
                "symlink": lambda rows: rows.__setitem__(2, (rows[2][0], b"", tarfile.SYMTYPE)),
                "wrong manifest": lambda rows: rows.__setitem__(0, (rows[0][0], b"changed", tarfile.REGTYPE)),
                "oversize": lambda rows: rows.__setitem__(0, (rows[0][0], b"x" * (128 * 1024 + 1), tarfile.REGTYPE)),
            }
            for case, change in cases.items():
                with self.subTest(case=case):
                    archive, output = root / "input.tar", root / "staging"
                    sha = self.write_tar(archive, change=change)
                    with self.assertRaises(ValueError):
                        self.stage(archive, sha, output, "simumonde-scenario")
                    self.assertFalse(output.exists())
                    self.assertFalse((root / "outside").exists())
