"""Prove two-layer inventory without executing any packaged file."""

import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]
OUTER = runpy.run_path(str(SCRIPTS / "unpack-p01-recipient-kit.py"))
INNER = runpy.run_path(str(SCRIPTS / "install-p01-runtime.py"))
REV = "7" * 40
TARGET = "x86_64-pc-windows-msvc"
PROGRAM = "simumonde-medical.exe"
sha = lambda raw: hashlib.sha256(raw).hexdigest()


def encode(manifest):
    return (json.dumps(manifest, separators=(",", ":"), sort_keys=True) + "\n").encode("ascii")


def fixture(broken=False, *, target=TARGET, installer=b"raise RuntimeError('must never be run')\n",
            image=b"not an executable; must never be loaded"):
    program = "simumonde-medical.exe" if target.endswith("-windows-msvc") else "simumonde-medical"
    inner = {"README.txt": b"offline test fixture", program: image}
    inner["RUNTIME.json"] = encode({"schema": 1, "package": "simumonde-p01-runtime", "revision": REV,
                                   "target": target, "compiler": "rustc 1.100.1 (20ddd0171 2026-11-25)",
                                   "profile": "release", "executable": program,
                                   "executable_size": len(inner[program]), "executable_sha256": sha(inner[program]),
                                   "intended_use": "fictional-simulation"})
    inner["SHA256SUMS"] = "".join(f"{sha(data)}  {name}\n" for name, data in sorted(inner.items())).encode()
    if broken:
        inner[program] += b"tampered but outer package correctly rehashed"
    outer = {"INSTALL.txt": b"offline README", "runtime.tar": INNER["canonical_archive"](inner, program),
             "install-p01-runtime.py": installer}
    outer["KIT.json"] = encode({"schema": OUTER["SCHEMA"], "revision": REV, "target": target,
                               **{field: sha(outer[name]) for name, field in OUTER["DIGESTS"].items()}})
    return OUTER["canonical_zip"](outer), outer, inner


class StandaloneBomTests(unittest.TestCase):
    def invoke(self, kit, pin, target=TARGET, optional=()):
        cmd = (sys.executable, "-B", str(SCRIPTS / "p01-standalone-sbom.py"), str(kit),
               "--kit-sha256", pin, "--expect-revision", REV, "--expect-target", target, *optional)
        return subprocess.run(cmd, check=False, capture_output=True, timeout=15)

    def test_p01_bom_pins_both_archive_layers_without_executing_a_member(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            kit, bom = folder / "kit.zip", folder / "inventory.cdx.json"
            raw, outer, inner = fixture()
            kit.write_bytes(raw)
            result = self.invoke(kit, sha(raw))
            self.assertEqual(result.returncode, 0, result.stderr)
            actual = json.loads(result.stdout)
            self.assertEqual(actual["bomFormat"], "CycloneDX")
            self.assertEqual(actual["specVersion"], "1.6")
            self.assertEqual(actual["compositions"][0]["aggregate"], "incomplete")
            self.assertEqual({row["bom-ref"]: row["hashes"][0]["content"] for row in actual["components"]},
                             {f"{layer}:{name}": sha(data)
                              for layer, rows in (("kit", outer), ("runtime", inner)) for name, data in rows.items()})
            self.assertNotIn("licenses", actual["metadata"]["component"])
            self.assertNotIn("dependencies", actual)
            self.assertEqual(self.invoke(kit, sha(raw)).stdout, result.stdout)
            bom.write_bytes(result.stdout)
            check = self.invoke(kit, sha(raw), optional=("--verify-bom", str(bom)))
            self.assertEqual(check.returncode, 0, check.stderr)
            self.assertFalse(json.loads(check.stdout)["executed"])
            bom.write_bytes(result.stdout + b"\n")
            rejected = self.invoke(kit, sha(raw), optional=("--verify-bom", str(bom)))
            self.assertEqual(rejected.returncode, 2)
            self.assertEqual(rejected.stdout, b"")

    def test_p01_bom_does_not_promote_a_rehashed_invalid_inner_archive(self):
        with tempfile.TemporaryDirectory() as work:
            kit = Path(work) / "kit.zip"
            raw, _, _ = fixture(broken=True)
            kit.write_bytes(raw)
            result = self.invoke(kit, sha(raw))
            self.assertEqual(result.returncode, 2)
            self.assertIn(b"runtime manifest differs", result.stderr)
            self.assertFalse(result.stdout)
            wrong = self.invoke(kit, sha(raw), "aarch64-apple-darwin")
            self.assertEqual(wrong.returncode, 2)
            self.assertIn(b"requested inventory target", wrong.stderr)
