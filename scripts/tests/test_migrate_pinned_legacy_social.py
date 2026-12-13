"""Exact stationary household resume using the pinned legacy serializer and native social owner."""

import csv
import hashlib
import io
import json
import os
import runpy
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile

ARCHIVE = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
BINARY = os.environ.get("SIMUMONDE_SOCIAL_BIN")
NODE = shutil.which("node")
SCRIPT = Path(__file__).resolve().parents[1] / "migrate-pinned-legacy-social.py"
ZIP_PIN = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
NODE_CASE = r"""
import assert from 'node:assert/strict';
import {writeFileSync} from 'node:fs';
import {World} from './src/core.mjs';
for (const [label, partnerX, expected] of [['contact',110,75],['separation',500,74]]) {
  const w=new World(2);
  assert.equal(w.time,28800);
  w.speed=8;w.playerX=100;w.playerY=100;w.jobs.fill(0);w.employer.fill(0);w.health.fill(100);w.energy.fill(100);w.hunger.fill(0);
  w.x.set([100,partnerX]);w.y.fill(100);w.goalX.set([100,partnerX]);w.goalY.fill(100);
  w.nextDecision.fill(w.time+1000);w.lastUpdate.fill(w.time);
  w.homeX.set([101,partnerX+1]);w.homeY.fill(101);
  w.routeCount.fill(0);w.routeCursor.fill(0);w.routeNodes.fill(0);w.state.fill(0);
  w.activity.set([6,0]);w.social.set([50,55]);w.socialAcc.set([0.75,-0.125]);
  w.adjustHouseholdBond(0,14);
  const bytes=JSON.stringify(w.serialize());
  const saved=JSON.parse(bytes);
  const reopened=World.deserialize(saved);
  assert.equal(reopened.householdBond(1),74);
  assert.deepEqual([...reopened.socialAcc],[0.75,-0.125]);
  // One selected contact update, not an ordinary full-World tick.
  reopened._agentStep(0,28848);
  assert.equal(reopened.householdBond(0),expected);
  const bits=new Uint32Array(new Float32Array([reopened.socialAcc[0]]).buffer)[0];
  writeFileSync(label+'.json',bytes,{flag:'wx'});
  writeFileSync(label+'.expected.json',JSON.stringify({expected,bits,social:reopened.social[0]}),{flag:'wx'});
}
"""


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def call(*args, **kwargs):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, **kwargs)


@unittest.skipUnless(sys.platform.startswith("linux") and ARCHIVE and NODE and BINARY,
                     "pinned legacy archive and isolated Linux social executable required")
class ExactSocialCut(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory(prefix="simumonde-social-cut-test-")
        self.addCleanup(work.cleanup)
        self.work = Path(work.name)
        self.binary = Path(BINARY).resolve()
        self.native_sha = sha(self.binary.read_bytes())
        raw = Path(ARCHIVE).read_bytes()
        self.assertEqual(sha(raw), ZIP_PIN)
        (self.work / "src").mkdir()
        with zipfile.ZipFile(io.BytesIO(raw)) as archive:
            for entry in archive.namelist():
                parts = entry.split("/")
                if len(parts) == 3 and parts[:2] == ["SimuMonde-v0.4.126", "src"] and parts[-1].endswith(".mjs"):
                    self.assertRegex(parts[-1], r"^[a-zA-Z0-9._-]+$")
                    (self.work / "src" / parts[-1]).write_bytes(archive.read(entry))
        (self.work / "produce.mjs").write_text(NODE_CASE, encoding="utf-8")
        self.checked(call(NODE, self.work / "produce.mjs", cwd=self.work))

    def checked(self, result):
        self.assertEqual((result.returncode, result.stderr), (0, b""), result.stderr.decode())
        return result.stdout

    def request(self, source, *extra, pin=None, native=None):
        return call(sys.executable, "-B", SCRIPT, source, "--source-sha256",
                    pin or sha(source.read_bytes()), "--native-bin", self.binary, "--native-sha256",
                    native or self.native_sha, *extra)

    def test_exact_v3_household_contact_and_separation_reopen_and_continue(self):
        for label in ("contact", "separation"):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                expected = json.loads((self.work / (label + ".expected.json")).read_bytes())
                before = source.read_bytes(), source.stat().st_mtime_ns
                dst = self.work / (label + ".bin")
                review = self.checked(self.request(source))
                self.assertEqual(self.checked(self.request(source)), review)
                plan = json.loads(review)
                self.assertFalse(plan["full_world_import"])
                self.assertEqual(plan["residents"], 2)
                self.assertFalse(dst.exists())
                done = self.checked(self.request(source, "--publish", dst, "--expect-review-sha256", sha(review)))
                self.assertTrue(json.loads(done)["published"])
                original = dst.read_bytes()
                self.assertEqual(sha(original), plan["checkpoint_sha256"])
                status = self.checked(call(self.binary, "status", dst))
                self.assertEqual(sha(status), plan["status_sha256"])
                rows = list(csv.DictReader(io.StringIO(status.decode()), delimiter="\t"))
                self.assertEqual([r["bond"] for r in rows], ["74", "74"])
                self.assertEqual([r["deadline"] for r in rows], ["29800", "29800"])
                self.assertEqual([r["social_bits"] for r in rows], ["1061158912", "3187671040"])
                homes = self.checked(call(self.binary, "homes", dst)).decode().splitlines()
                self.assertEqual(homes[1], "1\t101\t101")
                refusal = self.request(source, "--publish", dst, "--expect-review-sha256", sha(review))
                self.assertEqual((refusal.returncode, refusal.stdout, dst.read_bytes()), (2, b"", original))
                replay = self.work / (label + ".next")
                self.checked(call(self.binary, "fork-advance", dst, replay, 1, 8, 1))
                advanced = self.checked(call(self.binary, "status", replay))
                rows = list(csv.DictReader(io.StringIO(advanced.decode()), delimiter="\t"))
                self.assertEqual(int(rows[0]["social"]), expected["social"])
                self.assertEqual(int(rows[0]["social_bits"]), expected["bits"])
                self.assertEqual([int(row["bond"]) for row in rows], [expected["expected"]] * 2)
                self.assertEqual([row["time"] for row in rows], ["28848", "28848"])
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), before)
                self.assertEqual(dst.read_bytes(), original)

    def test_v3_social_native_reader_refuses_malformed_projection_before_output(self):
        projected, _ = runpy.run_path(str(SCRIPT))["project"]((self.work / "contact.json").read_bytes())
        dst = self.work / "native-refused.bin"
        for raw in (
            projected.replace(b"bond\t0\t74", b"bond\t0\t101"),
            projected.replace(b"\t0.75\t6", b"\t0.1\t6"),
            projected.replace(b"resident\t2", b"resident\t1"),
            projected + b"unexpected\n",
            projected.rstrip(b"\n"),
            b"0" * (12 * 1024 + 1),
        ):
            self.assertNotEqual(raw, projected)
            result = call(self.binary, "migrate-v03-social", dst, input=raw)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, b"")
            self.assertFalse(dst.exists())

    def test_v3_social_review_refuses_unselected_activity_shapes_and_changed_pins(self):
        original = self.work / "contact.json"
        review = self.checked(self.request(original))
        dst = self.work / "refused.bin"
        mutated = self.work / "variant.json"
        for key in ("routeCount", "jobs", "activity", "hunger", "socialAcc", "state"):
            document = json.loads(original.read_bytes())
            document["arrays"][key][0] = 90 if key == "hunger" else 0.1 if key == "socialAcc" else 1
            mutated.write_text(json.dumps(document))
            result = self.request(mutated, "--publish", dst, "--expect-review-sha256", sha(review))
            self.assertEqual((result.returncode, result.stdout), (2, b""), key)
            self.assertFalse(dst.exists())
        for field, value in (("futureField", []), ("paused", True), ("speed", 1), ("commandReceipts", [{}])):
            document = json.loads(original.read_bytes())
            document[field] = value
            mutated.write_text(json.dumps(document))
            refused = self.request(mutated)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""), field)
        self.assertEqual(self.request(original, native="0" * 64).returncode, 2)
        self.assertEqual(self.request(original, pin="0" * 64).returncode, 2)
        valid_other = self.work / "separation.json"
        result = self.request(valid_other, "--publish", dst, "--expect-review-sha256", sha(review))
        self.assertEqual((result.returncode, result.stdout), (2, b""))
        self.assertFalse(dst.exists())
        original.with_name(original.name + ".journal").write_bytes(b"")
        self.assertEqual(self.request(original).returncode, 2)


if __name__ == "__main__":
    unittest.main()
