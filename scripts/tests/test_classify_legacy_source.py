"""Actual historical World versions, compaction states and browser slot writer."""

import functools
import hashlib
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import importlib.util
import json
import os
import runpy
from pathlib import Path
from queue import Empty, Queue
import subprocess
import sys
import tempfile
from threading import Thread
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
SCRIPT = SCRIPTS / "import-legacy-economy.py"
BROWSER_PROBE = b"""<!doctype html><meta charset=utf-8>
<iframe id=view src="/index.html?auto"></iframe>
<script>
const frame = document.getElementById('view');
const deadline = Date.now()+12000;
async function until(get) {
  while(Date.now()<deadline) {
    const found=get();
    if(found) return found;
    await new Promise(resolve=>setTimeout(resolve,25));
  }
  throw Error('browser fixture timed out');
}
frame.addEventListener('load',async()=>{
  try {
    const view=frame.contentWindow;
    const slot='simumonde-save-v1';
    await until(()=>view.__simuTest?.snapshot());
    view.__simuTest.command('reset',{count:6});
    await until(()=>view.__simuTest.snapshot()?.capacity===6);
    view.document.getElementById('save').click();
    const raw=await until(()=>view.localStorage.getItem(slot));
    view.__simuTest.command('reset',{count:4});
    await until(()=>view.__simuTest.snapshot()?.capacity===4);
    view.document.getElementById('load').click();
    await until(()=>view.__simuTest.snapshot()?.capacity===6);
    await fetch('/__save_probe',{method:'POST',body:raw,redirect:'error'});
  } catch {
    await fetch('/__save_probe',{method:'POST',body:'error',redirect:'error'});
  }
});
</script>"""


def call(*args):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, check=False)


def classify(source, *args):
    result = call(sys.executable, SCRIPT, source, "--classify-legacy-source", *args)
    return result.returncode, json.loads(result.stdout)


def reference_support():
    spec = importlib.util.spec_from_file_location("archive_reference", SCRIPTS / "verify-reference-browser.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class ClassificationGuard(unittest.TestCase):
    def test_neutral_blocker_labels_never_export_active_mod_contents(self):
        reader = runpy.run_path(str(SCRIPTS / "legacy-source-reader.py"))
        blockers = reader["neutral_projection_blockers"]
        self.assertEqual(blockers({"farmYield": 1, "activeMod": None}), [])
        self.assertEqual(blockers({"farmYield": 1, "modName": "private name"}),
                         ["declared-historical-mod"])
        self.assertEqual(blockers({"farmYield": 1.5}),
                         ["nondefault-historical-domain-effect"])
        self.assertEqual(blockers({"farmYield": 1.5, "activeMod": {"x": "private"}}),
                         ["declared-historical-mod", "nondefault-historical-domain-effect"])

    def test_stationary_early_classifier_reports_only_the_narrow_next_check(self):
        reader = runpy.run_path(str(SCRIPTS / "legacy-source-reader.py"))
        fixture = runpy.run_path(str(SCRIPTS / "tests/test_migrate_pinned_legacy_navigation.py"))["fixture"]
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source = folder / "old.json"
            for version in (1, 2):
                doc = fixture()
                columns = reader["CLASSIC_COLUMNS"] | (reader["SOCIAL_COLUMNS"] if version == 2 else set())
                arrays = {key: value for key, value in doc["arrays"].items() if key in columns}
                arrays.update(goalX=list(arrays["x"]), goalY=list(arrays["y"]), state=[0, 0, 0])
                doc.update(v=version, arrays=arrays)
                source.write_text(json.dumps(doc))
                original = source.read_bytes()
                code, report = classify(source)
                self.assertEqual(code, 0)
                self.assertEqual(report["disposition"], "candidate_stationary_navigation_check")
                self.assertEqual(report["early_navigation_version"], version)
                self.assertFalse(report["full_world_import"])
                self.assertEqual(report["next_check"], "exact-source-preflight")
                self.assertEqual(classify(source, "--browser-slot-value")[1]["early_navigation_blockers"],
                                 ["declared-browser-slot"])
                journal = source.with_suffix(".json.journal")
                journal.write_bytes(b"")
                self.assertEqual(classify(source)[1]["early_navigation_blockers"], ["sibling-journal-present"])
                self.assertEqual(journal.read_bytes(), b"")
                journal.unlink()
                self.assertEqual(source.read_bytes(), original)
                source.write_text(json.dumps(doc | {"activeMod": {"label": "PRIVATE-TEST"}}))
                code, report = classify(source)
                self.assertEqual(code, 2)
                self.assertEqual(report["early_navigation_blockers"], ["declared-historical-mod"])
                self.assertNotIn("PRIVATE-TEST", str(report))
                if version == 2:
                    moving = doc | {"closedRoads": [], "capacityOverrides": [], "admissionWaiting": [],
                                    "arrays": arrays | {"state": [1, 0, 0],
                                    "goalX": [arrays["x"][0] + 1, *arrays["x"][1:]]}}
                    source.write_text(json.dumps(moving))
                    code, report = classify(source)
                    self.assertEqual(code, 0)
                    self.assertEqual(report["disposition"], "candidate_v2_reader_motion_check")
                    self.assertFalse(report["full_world_import"])
                    source.write_text(json.dumps(moving | {"closedRoads": [1]}))
                    code, report = classify(source)
                    self.assertEqual(code, 0)
                    self.assertEqual(report["disposition"], "candidate_v2_reader_road_cut")
                    self.assertFalse(report["full_world_import"])
                    for unsupported in ([0], [1, 1], [True]):
                        source.write_text(json.dumps(moving | {"closedRoads": unsupported}))
                        code, report = classify(source)
                        self.assertEqual(code, 2)
                        self.assertEqual(report["disposition"], "archived_reader_only")

    def test_refuses_unpublished_input_and_unknown_shape(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name, raw, expected in (
                ("save.new-12", b"{}", "not_a_published_save"),
                ("save.lock", b"", "not_a_save"),
                ("native", b"SMCMIT02", "use_native_owner"),
                ("invalid.json", b'{"v":4}', "refused"),
                ("duplicate.json", b'{"v":3,"v":3}', "refused"),
                ("bad.journal", b'{"seq":1}', "refused"),
            ):
                with self.subTest(name=name):
                    path = root / name
                    path.write_bytes(raw)
                    code, report = classify(path)
                    self.assertEqual(code, 2)
                    self.assertEqual(report["disposition"], expected)
                    self.assertEqual(path.read_bytes(), raw)


@unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private reference archive not supplied")
class ArchivedSourceClassification(unittest.TestCase):
    def setUp(self):
        self.temp = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.support = reference_support()
        self.reference = self.support.extract_reference(
            Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), self.temp
        )

    def test_real_archived_legacy_readers_and_pending_compaction(self):
        subprocess.run(
            ["node", "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                const world = new World(6,7341);
                world.step();
                const current = world.serialize();
                const v2 = structuredClone(current);
                for(const key of ['routeCount','routeCursor','routeNodes','workSeconds']) delete v2.arrays[key];
                v2.v = 2;
                const r2 = World.deserialize(v2);
                assert.equal(r2.serialize().v,3);
                assert.deepEqual(Array.from(r2.homeX),v2.arrays.homeX);
                assert(Array.from(r2.routeCount).every(n=>n===0));
                assert.throws(()=>World.deserialize({...v2,arrays:{...v2.arrays,employer:[]}}));
                const v1 = structuredClone(v2);
                v1.v=1;
                for(const key of ['homeX','homeY','social','activity','nextDecision','lastUpdate','employer',
                                  'hungerAcc','energyAcc','socialAcc']) delete v1.arrays[key];
                const r1=World.deserialize(v1);
                assert.equal(r1.serialize().v,3);
                assert(Array.from(r1.lastUpdate).every(t=>t===current.time));
                assert(Array.from(r1.nextDecision).every(t=>t===current.time));
                assert.throws(()=>World.deserialize({...v1,arrays:{...v1.arrays,jobs:[]}}));
                await writeFile('sample-v1.json',JSON.stringify(v1));
                await writeFile('sample-v2.json',JSON.stringify(v2));
                for(const early of [v1,v2]){
                  const stationary=structuredClone(early);
                  stationary.arrays.goalX=stationary.arrays.x.slice();
                  stationary.arrays.goalY=stationary.arrays.y.slice();
                  stationary.arrays.state.fill(0);
                  assert(World.deserialize(stationary).routeCount.every(n=>n===0));
                  await writeFile('stationary-v'+early.v+'.json',JSON.stringify(stationary));
                }
                await writeFile('sample-v3.json',JSON.stringify(current));

                for(const phase of ['intent-synced','checkpoint-synced']) {
                  const storage=await openPersistence(phase+'.json',{
                    compactAfter:1,onPhase:observed=>{if(observed===phase) throw Error('test interruption');}
                  });
                  assert.equal((await storage.save(current)).mode,'checkpoint');
                  world.setWeather('pluie');
                  world.setPlayer(123,456);
                  const next=world.serialize();
                  await assert.rejects(storage.save(next),/test interruption/);
                }
            """],
            cwd=self.reference, capture_output=True, timeout=20, check=True,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        def triage(path, expected_code, route):
            result = call(sys.executable, "-B", SCRIPTS / "inspect-neutral-legacy-source.py",
                          path, "--neutral-next-check")
            self.assertEqual(result.returncode, expected_code, result.stderr)
            report = json.loads(result.stdout)
            self.assertEqual(report["next_check"], route)
            self.assertFalse(report["source_authority_verified"])
            self.assertFalse(report["native_compatibility_verified"])
            self.assertFalse(report["full_world_import"])

        def pinned(path, expected_code, observed=None):
            data = path.read_bytes()
            result = call(sys.executable, "-B", SCRIPTS / "inspect-neutral-legacy-source.py",
                          path, "--require-v3-candidate",
                          hashlib.sha256(data).hexdigest() if observed is None else observed)
            self.assertEqual((result.returncode, result.stderr), (expected_code, b""))
            report = json.loads(result.stdout)
            self.assertEqual(report["pinned_bare_v3_candidate"], expected_code == 0)
            self.assertFalse(report["source_authority_verified"])
            self.assertFalse(report["native_compatibility_verified"])
            return report

        for version in (1, 2, 3):
            source = self.reference / f"sample-v{version}.json"
            before = source.read_bytes()
            code, report = classify(source)
            self.assertEqual(report["format"], f"legacy_world_v{version}")
            if version == 3:
                self.assertEqual(code, 0)
                self.assertEqual(report["disposition"], "candidate_typed_compatibility_check")
            else:
                if version == 2:
                    self.assertEqual(code, 0)
                    self.assertEqual(report["disposition"], "candidate_v2_reader_motion_check")
                else:
                    self.assertEqual(code, 2)
                    self.assertEqual(report["disposition"], "archived_reader_only")
                    self.assertIn("nonstationary-resident", report["early_navigation_blockers"])
                same = self.reference / f"stationary-v{version}.json"
                observed_code, observed = classify(same)
                self.assertEqual(observed_code, 0)
                self.assertEqual(observed["disposition"], "candidate_stationary_navigation_check")
                self.assertFalse(observed["full_world_import"])
            triage(source, code, {
                1: "no-neutral-path-selected",
                2: "v2-reader-motion-only",
                3: "exact-v3-neutral-cut-review",
            }[version])
            self.assertTrue(pinned(source, 0 if version == 3 else 2)["envelope"]["input_sha256_matched"])
            self.assertEqual(source.read_bytes(), before)
        source = self.reference / "sample-v3.json"
        original = source.read_bytes()
        self.assertNotIn("input_sha256_matched", pinned(source, 2, "0" * 64)["envelope"])
        altered = self.reference / "unknown-v3.json"
        altered.write_text(json.dumps(json.loads(original) | {"unknownFixtureField": "do not echo"}))
        report = pinned(altered, 2)
        self.assertEqual(report["next_check"], "unrecognized-world-structure-refused-for-neutral-projection")
        self.assertNotIn("do not echo", json.dumps(report))
        for phase, relation in (("intent-synced", "previous"), ("checkpoint-synced", "next")):
            source = self.reference / f"{phase}.json"
            intent = source.with_name(source.name + ".compact")
            journal = source.with_name(source.name + ".journal")
            originals = {path: (path.read_bytes(), path.stat().st_mtime_ns)
                         for path in (source, intent, journal)}
            code, report = classify(source)
            self.assertEqual(code, 2)
            self.assertEqual(report["disposition"], "pending_compaction")
            self.assertEqual(report["raw_base_matches"], relation)
            self.assertEqual(report["raw_journal_matches"], "matches")
            self.assertEqual(classify(intent)[1]["format"], "legacy_compaction_intent")
            self.assertEqual(classify(journal)[1]["disposition"], "requires_base_and_verified_replay")
            triage(source, 2, "frozen-compaction-companions-need-exact-replay-evidence")
            triage(journal, 2, "journal-fragment-needs-original-base")
            self.assertTrue(pinned(source, 2)["envelope"]["input_sha256_matched"])
            pinned(journal, 2)
            for path, state in originals.items():
                self.assertEqual((path.read_bytes(), path.stat().st_mtime_ns), state)

    @unittest.skipUnless(os.environ.get("SIMUMONDE_REFERENCE_BROWSER"), "sandboxed Chromium not supplied")
    def test_real_archived_browser_save_slot_name_is_not_world_version(self):
        received = Queue(1)
        browser = Path(os.environ["SIMUMONDE_REFERENCE_BROWSER"]).resolve()
        (self.reference / "source-probe.html").write_bytes(BROWSER_PROBE)

        class Handler(SimpleHTTPRequestHandler):
            def log_message(self, _format, *_args):
                pass

            def do_POST(self):
                size = int(self.headers.get("Content-Length", "0"))
                if (self.path != "/__save_probe"
                        or self.headers.get("Origin") != origin or not 1 <= size <= 100_000):
                    self.send_error(400)
                    return
                raw = self.rfile.read(size)
                self.send_response(204)
                self.end_headers()
                received.put_nowait(raw)

        with ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(
                Handler, directory=self.reference)) as server:
            origin = f"http://127.0.0.1:{server.server_port}"
            thread = Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                args = [str(browser), "--headless", "--disable-background-networking",
                        "--no-first-run", "--no-default-browser-check",
                        f"--user-data-dir={self.temp / 'profile'}", origin + "/source-probe.html"]
                with self.support.child(args, log=self.temp / "browser.log", cwd=self.temp):
                    try:
                        raw = received.get(timeout=20)
                    except Empty:
                        self.fail("archived browser Save/Load did not complete")
            finally:
                server.shutdown()
                thread.join(timeout=3)
        self.assertNotEqual(raw, b"error", "archived browser worker probe timed out")
        document = json.loads(raw)
        self.assertEqual(document["v"], 3)
        self.assertEqual(document["capacity"], 6)
        self.assertNotIn("commandReceipts", document)
        browser_value = self.temp / "exported-browser-value.json"
        browser_value.write_bytes(raw)
        ordinary = classify(browser_value)[1]
        self.assertNotIn("declared_browser_slot", ordinary)
        code, annotated = classify(browser_value, "--browser-slot-value")
        self.assertEqual(code, 0)
        self.assertEqual(annotated["format"], "legacy_world_v3")
        self.assertEqual(annotated["declared_browser_slot"], "simumonde-save-v1")
        wrapper = self.temp / "export-wrapper.json"
        wrapper.write_text(json.dumps({"simumonde-save-v1": raw.decode()}), encoding="utf-8")
        self.assertEqual(classify(wrapper)[1]["disposition"], "extract_slot_value")


if __name__ == "__main__":
    unittest.main()
