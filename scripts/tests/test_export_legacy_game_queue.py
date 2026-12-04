"""A frozen game-queue projection is pinned, bounded, and never modifies saves."""

import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
SCRIPT = SCRIPTS / "export-legacy-game-queue.py"
NODE = shutil.which("node")
HEADER = b"SM-LEGACY-GAME-QUEUE-V1\n"
COUNTED_HEADER = b"SM-LEGACY-GAME-QUEUE-V2\n"
LIMIT = 9_007_199_254_740_991


def invoke(*args, cwd=None):
    return subprocess.run(args, cwd=cwd, capture_output=True, check=False, timeout=30)


def project(path, pin=None, *, include_count=False):
    if pin is None:
        pin = hashlib.sha256(path.read_bytes()).hexdigest()
    flags = ("--include-count",) if include_count else ()
    return invoke(sys.executable, SCRIPT, path, "--require-base-sha256", pin, *flags)


def fixture(queue=()):
    importer = runpy.run_path(str(SCRIPTS / "import-legacy-economy.py"))
    fields = importer["CLASSIC_COLUMNS"] | importer["SOCIAL_COLUMNS"] | importer["ROUTE_COLUMNS"]
    return {
        "v": 3, "capacity": 3, "time": 25.25, "tickCount": 17,
        "playerX": 0, "playerY": 0, "treasury": 0, "food": 0, "medicine": 0,
        "production": 0, "treated": 0, "farmYield": 1,
        "arrays": {name: [0] * (36 if name == "routeNodes" else 3) for name in fields},
        "serviceWaiting": list(queue),
    }


class GameQueueExport(unittest.TestCase):
    def rejected(self, outcome, secret):
        self.assertEqual(outcome.returncode, 2)
        self.assertEqual(outcome.stdout, b"")
        self.assertNotIn(secret, outcome.stderr)
        self.assertIn(b"game queue export refused", outcome.stderr)

    def test_exact_sorted_projection_default_empty_and_bare_capture_guards(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "hidden-name.json"
            original = json.dumps(fixture([[4, 25.25], [0, 0], [2, 1.5]])).encode()
            source.write_bytes(original)
            before = source.stat().st_mtime_ns
            result = project(source)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, HEADER + b"3\t25.25\t17\n0\t0\n1\t1.5\n2\t25.25\n")
            self.assertEqual(result.stderr, b"")
            self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), (original, before))
            self.rejected(project(source, "0" * 64), source.name.encode())

            for suffix in (".journal", ".compact"):
                sidecar = source.with_suffix(source.suffix + suffix)
                sidecar.write_bytes(b"")
                self.rejected(project(source), source.name.encode())
                sidecar.unlink()

            empty = fixture()
            del empty["serviceWaiting"]
            source.write_bytes(json.dumps(empty).encode())
            self.assertEqual(project(source).stdout, HEADER + b"3\t25.25\t17\n")

    def test_opt_in_v2_counts_all_waits_and_default_v1_is_unchanged(self):
        module = runpy.run_path(str(SCRIPT))
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "frozen.json"
            for queue, rows in (([], b""), ([[4, 25.25], [0, 0]], b"0\t0\n2\t25.25\n")):
                with self.subTest(count=len(queue)):
                    raw = json.dumps(fixture(queue)).encode()
                    source.write_bytes(raw)
                    before = source.stat().st_mtime_ns
                    pin = hashlib.sha256(raw).hexdigest()
                    expected = COUNTED_HEADER + f"3\t25.25\t17\t{len(queue)}\n".encode() + rows
                    counted = project(source, include_count=True)
                    self.assertEqual(counted.returncode, 0, counted.stderr)
                    self.assertEqual(counted.stdout, expected)
                    self.assertEqual(module["export"](source, pin, include_count=True), expected)
                    previous = project(source)
                    self.assertEqual(previous.returncode, 0, previous.stderr)
                    self.assertEqual(previous.stdout, HEADER + b"3\t25.25\t17\n" + rows)
                    self.assertEqual(module["export"](source, pin), previous.stdout)
                    self.rejected(project(source, "0" * 64, include_count=True), source.name.encode())
                    self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), (raw, before))

    def test_foreign_malformed_receipted_and_negative_zero_inputs_are_all_or_nothing(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "hidden-name.json"
            variants = [
                fixture([[0, 2], [3, 5]]), fixture([[0, 2], [0, 5]]),
                fixture([[6, 2]]), fixture([[0, 25.5]]), fixture([[0, -0.0]]),
                fixture([[0, 2], [False, 5]]), fixture([[0, 2], [4, True]]),
                fixture() | {"v": 2}, fixture() | {"capacity": 4097},
                fixture() | {"tickCount": LIMIT + 1}, fixture() | {"tickCount": 2.0},
                fixture() | {"time": LIMIT / 4 + 0.25},
                fixture() | {"commandReceipts": [["sensitive-command-001", "f" * 64, {"ok": True}]]},
            ]
            raws = [json.dumps(value).encode() for value in variants]
            raws.extend([
                json.dumps(fixture()).encode().replace(b'"time": 25.25', b'"time": -0'),
                json.dumps(fixture()).encode().replace(b'"tickCount": 17', b'"tickCount": -0'),
                json.dumps(fixture([[0, 1]])).encode().replace(b"[0, 1]", b"[0, -0]"),
            ])
            for index, raw in enumerate(raws):
                with self.subTest(index=index):
                    source.write_bytes(raw)
                    self.rejected(project(source), source.name.encode())
                    self.assertEqual(source.read_bytes(), raw)

    @unittest.skipUnless(os.environ.get("SIMUMONDE_LEGACY_GAME_QUEUE_BIN"),
                         "actual standalone native executable required")
    def test_public_pinned_v3_queue_exports_to_real_native_process(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            source, native = root / "synthetic-v3.json", root / "native.bin"
            raw = json.dumps(fixture([[4, 25.25], [0, 20]])).encode()
            source.write_bytes(raw)
            binary = Path(os.environ["SIMUMONDE_LEGACY_GAME_QUEUE_BIN"]).resolve()
            self.assertTrue(binary.is_file())
            projected = project(source)
            self.assertEqual(projected.returncode, 0, projected.stderr)
            migrated = subprocess.run([binary, "migrate-wait", native], input=projected.stdout,
                                      capture_output=True, check=False, timeout=20)
            self.assertEqual(migrated.returncode, 0, migrated.stderr)
            self.assertEqual(migrated.stdout.decode().splitlines(), [
                "scope\tlegacy-gameplay-service-queue", "frontier\t25.25\t17\t3",
                "waiting\t0\t20", "waiting\t2\t25.25",
            ])
            advanced = subprocess.run([binary, "advance", native, "25.75", "17", "1"],
                                      input=b"2\t40\n0\t40\n", capture_output=True,
                                      check=False, timeout=20)
            self.assertEqual(advanced.returncode, 0, advanced.stderr)
            self.assertEqual(advanced.stdout.decode().splitlines()[2:], [
                "result\t0\t1\t5.75\t0\t0", "served\t0", "waiting\t2\t25.25",
            ])
            self.assertEqual(source.read_bytes(), raw)

    def test_exact_clock_upper_endpoint_and_roundtrip_fraction(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "max.json"
            now = LIMIT / 4
            source.write_bytes(json.dumps(fixture([[0, 1e-12], [4, now]]) | {
                "time": now, "tickCount": LIMIT,
            }).encode())
            outcome = project(source)
            self.assertEqual(outcome.returncode, 0, outcome.stderr)
            self.assertEqual(outcome.stdout, HEADER +
                             b"3\t2251799813685247.8\t9007199254740991\n0\t1e-12\n2\t2251799813685247.8\n")


@unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private reference archive and Node required")
class ArchivedGameQueue(unittest.TestCase):
    def test_actual_archived_game_queue_serializer_and_absent_queue_default(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), root)
            source, absent = root / "archived.json", root / "archived-absent.json"
            generated = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world = new World(3,91);
                world.time = 28805.25;
                world.tickCount = 7;
                world.serviceWaiting = new Map([[4,28800.25],[0,28801]]);
                const snapshot = world.serialize();
                assert.deepEqual([...World.deserialize(snapshot).serviceWaiting],
                                 [[0,28801],[4,28800.25]]);
                await writeFile(process.argv[1], JSON.stringify(snapshot));
                delete snapshot.serviceWaiting;
                assert.equal(World.deserialize(snapshot).serviceWaiting.size, 0);
                await writeFile(process.argv[2], JSON.stringify(snapshot));
            """, source, absent, cwd=ref)
            self.assertEqual(generated.returncode, 0, generated.stderr)
            before = {path: (path.read_bytes(), path.stat().st_mtime_ns) for path in (source, absent)}
            self.assertEqual(project(source).stdout, HEADER + b"3\t28805.25\t7\n0\t28801\n2\t28800.25\n")
            self.assertEqual(project(absent).stdout, HEADER + b"3\t28805.25\t7\n")
            self.assertEqual(project(source, include_count=True).stdout,
                             COUNTED_HEADER + b"3\t28805.25\t7\t2\n0\t28801\n2\t28800.25\n")
            self.assertEqual(project(absent, include_count=True).stdout,
                             COUNTED_HEADER + b"3\t28805.25\t7\t0\n")
            self.assertEqual({path: (path.read_bytes(), path.stat().st_mtime_ns) for path in before}, before)

    @unittest.skipUnless(os.environ.get("SIMUMONDE_LEGACY_GAME_QUEUE_BIN"),
                         "actual standalone native executable required")
    def test_archived_v3_projection_reopens_in_rust_and_preserves_service_order(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), root)
            source = root / "archived-cut.json"
            expected = root / "observed-next.json"
            archived = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                const world = new World(3,91);
                const place = PLACES[1];
                for (const i of [0,2]) {
                    world.activity[i]=5; world.health[i]=40;
                    world.x[i]=world.goalX[i]=place.x+20;
                    world.y[i]=world.goalY[i]=place.y+20;
                }
                world.time=28800.25; world.tickCount=7; world.medicine=0;
                world.activity[0]=0;
                world._serveDestinations(world.time,world.time);
                world.activity[0]=5; world.time=28801;
                world._serveDestinations(world.time,world.time);
                world.time=28805.25;
                assert.deepEqual([...world.serviceWaiting].sort((a,b)=>a[0]-b[0]),
                                 [[0,28801],[4,28800.25]]);
                const snapshot=world.serialize();
                await writeFile(process.argv[1],JSON.stringify(snapshot));
                const resumed=World.deserialize(snapshot);
                resumed.medicine=1; resumed.time=28805.75;
                resumed._serveDestinations(resumed.time,28805.25);
                assert.equal(resumed.health[0],40); assert.equal(resumed.health[2],60);
                await writeFile(process.argv[2],JSON.stringify({
                    served:2, stock:resumed.medicine, waiting:[...resumed.serviceWaiting],
                }));
            """, source, expected, cwd=ref)
            self.assertEqual(archived.returncode, 0, archived.stderr)
            start = (source.read_bytes(), source.stat().st_mtime_ns)
            projected = project(source)
            self.assertEqual(projected.returncode, 0, projected.stderr)
            self.assertEqual(projected.stdout, HEADER + b"3\t28805.25\t7\n0\t28801\n2\t28800.25\n")
            binary = Path(os.environ["SIMUMONDE_LEGACY_GAME_QUEUE_BIN"]).resolve()
            native = root / "new-native.bin"
            migrated = subprocess.run([binary, "migrate-wait", native], input=projected.stdout,
                                      capture_output=True, check=False, timeout=20)
            self.assertEqual(migrated.returncode, 0, migrated.stderr)
            status = invoke(binary, "status", native)
            self.assertEqual(status.returncode, 0, status.stderr)
            self.assertEqual(status.stdout, migrated.stdout)
            advanced = subprocess.run([binary, "advance", native, "28805.75", "7", "1"],
                                      input=b"0\t40\n2\t40\n", capture_output=True,
                                      check=False, timeout=20)
            self.assertEqual(advanced.returncode, 0, advanced.stderr)
            reference = json.loads(expected.read_bytes())
            self.assertEqual(reference, {"served": 2, "stock": 0, "waiting": [[0, 28801]]})
            self.assertEqual(advanced.stdout.decode().splitlines(), [
                "scope\tlegacy-gameplay-service-queue",
                "frontier\t28805.75\t7\t3",
                f"result\t{reference['stock']}\t1\t5.5\t0\t0",
                f"served\t{reference['served']}",
                f"waiting\t{reference['waiting'][0][0] // 2}\t{reference['waiting'][0][1]}",
            ])
            self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), start)
