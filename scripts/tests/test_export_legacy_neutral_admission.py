"""A pinned bare historical save can yield only one explicit neutral venue."""

import copy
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
SCRIPT = SCRIPTS / "export-legacy-neutral-admission.py"
READER = runpy.run_path(str(SCRIPTS / "legacy-source-reader.py"))
NODE = shutil.which("node")
LAYOUT = "v0.4.126-base"
EXPECTED = (
    b"SM-NEUTRAL-ADMISSION-V1\nvenue\t830\t850\t190\t120\t5700\t1\t28802\n"
    b"resident\t0\t831\t851\nresident\t1\t829\t851\nresident\t2\t829\t851\nresident\t3\t829\t851\n"
    b"wait\t3\t28800\t28802\nwait\t1\t28800\t28800\n"
)


def run(*args, cwd=None):
    return subprocess.run(args, cwd=cwd, capture_output=True, check=False, timeout=30)


def project(path, *, trusted=None, layout=LAYOUT, place="market"):
    if trusted is None:
        trusted = hashlib.sha256(path.read_bytes()).hexdigest()
    return run(sys.executable, SCRIPT, path, "--require-base-sha256", trusted,
               "--known-layout", layout, "--place", place)


def fixture():
    columns = READER["CLASSIC_COLUMNS"] | READER["SOCIAL_COLUMNS"] | READER["ROUTE_COLUMNS"]
    arrays = {name: [0] * (48 if name == "routeNodes" else 4) for name in sorted(columns)}
    arrays.update(x=[831, 829, 829, 829], y=[851] * 4)
    return {
        "v": 3, "capacity": 4, "time": 28802, "tickCount": 1,
        "playerX": 0, "playerY": 0, "treasury": 0, "food": 0, "medicine": 0,
        "production": 0, "treated": 0, "farmYield": 1, "arrays": arrays,
        "capacityOverrides": [["market", 1]],
        "admissionWaiting": [["market", [[3, 28800, 28802], [1, 28800]]]],
    }


class PublicNeutralProjection(unittest.TestCase):
    def test_explicit_and_scalar_only_mods_cannot_enter_either_neutral_admission_projection(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "frozen.json"
            for fields in ({"activeMod": {"name": "untransferred"}},
                           {"modName": "untransferred"}, {"farmYield": 1.5}):
                with self.subTest(fields=fields):
                    raw = json.dumps(fixture() | fields).encode()
                    source.write_bytes(raw)
                    sha = hashlib.sha256(raw).hexdigest()
                    for command in (("--place", "market"), ("--map-place", "market", "--map-place", "clinic")):
                        refused = run(sys.executable, SCRIPT, source, "--require-base-sha256", sha,
                                      "--known-layout", LAYOUT, *command)
                        self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                        self.assertNotIn(b"untransferred", refused.stderr)
                    self.assertEqual(source.read_bytes(), raw)

    def test_fifo_rows_and_layout_defaults_are_exact_and_read_only(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "private-neutral.json"
            raw = json.dumps(fixture()).encode()
            source.write_bytes(raw)
            before = source.stat().st_mtime_ns
            result = project(source)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, EXPECTED)
            self.assertEqual(result.stderr, b"")
            self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), (raw, before))

            defaults = fixture()
            del defaults["capacityOverrides"], defaults["admissionWaiting"]
            source.write_bytes(json.dumps(defaults).encode())
            result = project(source, place="clinic")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, EXPECTED.replace(
                b"830\t850\t190\t120\t5700\t1", b"1290\t770\t190\t130\t2470\t2470",
            ).split(b"wait\t", 1)[0])

    def test_unsupported_rows_malformed_normals_or_capture_emit_no_projection(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "private-neutral.json"
            values = (
                ("capacityOverrides", [["clinic", 1]]),
                ("capacityOverrides", [["market", 0]]),
                ("capacityOverrides", [["market", 2**32]]),
                ("capacityOverrides", [["market", 1], ["market", 1]]),
                ("admissionWaiting", [["clinic", []]]),
                ("admissionWaiting", [["market", [[1, 0], [1, 0]]]]),
                ("admissionWaiting", [["market", [[0, 0]]]]),  # already inside
                ("admissionWaiting", [["market", [[4, 0]]]]),
                ("admissionWaiting", [["market", [[1, 5, 4]]]]),
                ("admissionWaiting", [["market", [[1, 5, 30_000]]]]),
                ("time", -0.0),
                ("commandReceipts", [["sensitive-command-001", "f" * 64, {"ok": True}]]),
                ("layout", "altered"),
                ("centralSuspended", True),
                ("eastSuspended", True),
                ("centralSuspended", 0),
            )
            malformed = [fixture() | {key: value} for key, value in values]
            for coordinate in (831.1, 1_000_001, -0.0):
                changed = copy.deepcopy(fixture())
                changed["arrays"]["x"][2] = coordinate
                malformed.append(changed)
            for document in malformed:
                raw = json.dumps(document).encode()
                source.write_bytes(raw)
                result = project(source)
                self.assertEqual(result.returncode, 2)
                self.assertEqual(result.stdout, b"")
                self.assertNotIn(source.name.encode(), result.stderr)
                self.assertNotIn(hashlib.sha256(raw).hexdigest().encode(), result.stderr)
                self.assertEqual(source.read_bytes(), raw)

            raw = json.dumps(fixture()).encode().replace(b'"time": 28802', b'"time": -0')
            source.write_bytes(raw)
            self.assertEqual(project(source).returncode, 2)
            source.write_bytes(json.dumps(fixture()).encode())
            for options in ({"trusted": "0"*64}, {"layout": "foreign"}, {"place": "park"}):
                result = project(source, **options)
                self.assertEqual(result.returncode, 2)
                self.assertEqual(result.stdout, b"")
            for suffix in (".journal", ".compact"):
                sidecar = source.with_suffix(source.suffix + suffix)
                sidecar.write_bytes(b"")
                result = project(source)
                self.assertEqual(result.returncode, 2)
                self.assertEqual(result.stdout, b"")
                sidecar.unlink()


@unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "private reference archive and Node required")
class ArchivedNeutralProjection(unittest.TestCase):
    def test_actual_archived_serialization_yields_fifo_and_exact_geometry(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), root)
            source = root / "archived.json"
            result = run(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy,capacityFor} from './src/occupancy.mjs';
                import {SpatialGrid} from './src/spatial.mjs';
                const world = new World(4,91);
                const venue = PLACES.find(p=>p.id==='market');
                const other = PLACES.find(p=>p.id==='clinic');
                const geometry = p => [p.x,p.y,p.w,p.h,capacityFor(p)];
                assert.deepEqual(geometry(venue),[830,850,190,120,5700]);
                assert.deepEqual(geometry(other),[1290,770,190,130,2470]);
                const inside=[venue.x+1,venue.y+1], outside=[venue.x-1,venue.y+1];
                world.x.fill(outside[0]);world.y.fill(outside[1]);
                [world.x[0],world.y[0]]=inside;
                world.setBuildingCapacity(venue.id,1);
                const grid=new SpatialGrid(2400,1600,world.capacity);
                grid.rebuild(world.x,world.y);
                world._occupancy=new Occupancy(world.occupancyPlaces());
                world._occupancy.rebuild(grid,world.x,world.y);
                for(const slot of [3,1]) assert.equal(world._occupancy.admit(slot,...outside,...inside,world.time),false);
                world.time+=2;
                assert.equal(world._occupancy.admit(3,...outside,...inside,world.time),false);
                const recovered=World.deserialize(JSON.parse(JSON.stringify(world.serialize())));
                assert.deepEqual(recovered.serialize().admissionWaiting,[['market',[[3,28800,28802],[1,28800]]]]);
                await writeFile(process.argv[1],JSON.stringify(recovered.serialize()));
            """, source, cwd=ref)
            self.assertEqual(result.returncode, 0, result.stderr or result.stdout)
            before = source.read_bytes()
            output = project(source)
            self.assertEqual(output.returncode, 0, output.stderr)
            self.assertEqual(output.stdout, EXPECTED)
            self.assertEqual(source.read_bytes(), before)

    def test_real_archived_mod_and_invalid_columns_are_not_a_neutral_handoff(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), root)
            result = run(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {join} from 'node:path';
                import {World} from './src/core.mjs';
                const world = new World(4,91);
                const base = world.serialize();
                world.plugin({api:1,name:'historical-private-marker',
                              economy:{farm_yield_multiplier:1.5}});
                const active = world.serialize();
                assert.equal(World.deserialize(active).farmYield, 1.5);
                const scalar = {...active, modName:''};
                delete scalar.activeMod;
                assert.equal(World.deserialize(scalar).farmYield, 1.5);
                const narrow = structuredClone(base);
                narrow.arrays.health = [];
                const nonfinite = structuredClone(base);
                nonfinite.arrays.social[0] = Number.POSITIVE_INFINITY;
                assert.throws(()=>World.deserialize(narrow));
                assert.throws(()=>World.deserialize(nonfinite));
                for (const [label,doc] of Object.entries({active,scalar,narrow,nonfinite})) {
                    let bytes = JSON.stringify(doc);
                    if (label === 'nonfinite') bytes = bytes.replace('"social":[null', '"social":[1e999');
                    await writeFile(join(process.argv[1],label+'.json'),bytes);
                }
            """, root, cwd=ref)
            self.assertEqual(result.returncode, 0, result.stderr)
            for name in ("active", "scalar", "narrow", "nonfinite"):
                with self.subTest(name=name):
                    source = root / (name + ".json")
                    before = source.read_bytes()
                    info = run(sys.executable, SCRIPTS / "import-legacy-economy.py", source,
                               "--classify-legacy-source")
                    report = json.loads(info.stdout)
                    expected = {
                        "active": ["declared-historical-mod", "nondefault-historical-domain-effect"],
                        "scalar": ["nondefault-historical-domain-effect"],
                    }
                    if name in expected:
                        self.assertEqual(info.returncode, 0)
                        self.assertEqual(report["neutral_projection_blockers"], expected[name])
                        self.assertNotIn(b"historical-private-marker", info.stdout)
                    else:
                        self.assertEqual((info.returncode, report["disposition"]), (2, "refused"))
                    admission = project(source)
                    nav = run(sys.executable, SCRIPTS / "migrate-pinned-legacy-navigation.py", source,
                              "--source-sha256", hashlib.sha256(before).hexdigest(),
                              "--known-layout", LAYOUT)
                    for denied in (admission, nav):
                        self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                        self.assertNotIn(b"historical-private-marker", denied.stderr)
                    self.assertEqual(source.read_bytes(), before)


class FullNeutralBaseProjection(unittest.TestCase):
    def test_explicit_full_base_exports_five_capped_places_and_a_distinct_passive_registry(self):
        names=("depot","market","homes","clinic","farm")
        args=[item for n in names for item in ("--map-place",n)]
        with tempfile.TemporaryDirectory() as work:
            source=Path(work)/"neutral.json"
            doc=fixture()
            doc["capacityOverrides"].append(["homes",0])
            source.write_bytes(json.dumps(doc).encode())

            def call(*extra, scope="v0.4.126-base-full", selectors=args):
                return run(sys.executable,SCRIPT,source,
                           "--require-base-sha256",hashlib.sha256(source.read_bytes()).hexdigest(),
                           "--known-layout",scope,*selectors,*extra)

            original=source.read_bytes()
            projected=call()
            self.assertEqual(projected.returncode,0,projected.stderr)
            rows=projected.stdout.splitlines()
            places=[r for r in rows if r.startswith(b"place\t")]
            self.assertEqual(len(places),5)
            self.assertIn(b"place\t3\t1650\t280\t215\t150\t1612\t0",places)
            self.assertNotIn(b"park",projected.stdout)
            self.assertEqual(call(selectors=[item for n in reversed(names) for item in ("--map-place",n)]).stdout,projected.stdout)

            result=call("--emit-registry-manifest")
            self.assertEqual(result.returncode,0,result.stderr)
            self.assertIn(b"place\tpark\tpark\t950\t265\t205\t160\tunmetered\n",result.stdout)
            self.assertIn(b"place\thomes\thomes\t1650\t280\t215\t150\tmetered\t3\t1612\n",result.stdout)
            self.assertNotIn(b"resident",result.stdout)
            self.assertNotIn(b"wait",result.stdout)
            self.assertEqual(len(result.stdout.splitlines()),8)

            for out in (
                call(selectors=args[:-2]),
                call(selectors=args+["--map-place","market"]),
                call(scope=LAYOUT),
                call("--emit-registry-manifest",selectors=["--place","market"]),
            ):
                self.assertEqual((out.returncode,out.stdout),(2,b""))
            self.assertEqual(source.read_bytes(),original)
            source.write_bytes(json.dumps(doc|{"farmYield":1.5}).encode())
            self.assertEqual(call().returncode,2)
            self.assertEqual(call("--emit-registry-manifest").stdout,b"")
