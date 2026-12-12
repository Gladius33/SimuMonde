"""The neutral migration publishes only a verified native projection."""
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import signal
import stat
import struct
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SCRIPT = HERE.parent / "migrate-pinned-legacy-neutral-admission.py"
AUDIT = HERE.parent / "audit-legacy-capture.py"
NODE = shutil.which("node")


def invoke(*args, cwd=None, env=None):
    return subprocess.run(args, cwd=cwd, env=env, capture_output=True, check=False, timeout=30)


def dump(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=True).encode("ascii")


def pin(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fixture():
    support = runpy.run_path(str(HERE / "test_export_legacy_game_queue.py"))
    doc = support["fixture"]()
    doc["time"] = 28801
    doc["arrays"]["x"] = [832, 827, 825]
    doc["arrays"]["y"] = [853, 853, 852]
    doc["capacityOverrides"] = [["market", 1]]
    doc["admissionWaiting"] = [["market", [[2, 28800], [1, 28800.5, 28801]]]]
    return doc


@unittest.skipUnless(sys.platform.startswith("linux") and os.environ.get("SIMUMONDE_NEUTRAL_ADMISSION_BIN"),
                     "actual standalone native Linux venue binary required")
class MigratePinnedAdmission(unittest.TestCase):
    def test_exact_reviewed_venue_plan_rejects_re_pinned_changed_projection(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "source.json", folder / "new.bin"
            expected = fixture()
            initial = dump(expected)
            source.write_bytes(initial)

            def command(*args):
                return invoke(sys.executable, SCRIPT, source, *args, "--known-layout", "v0.4.126-base",
                              "--place", "market", "--source-sha256", pin(source),
                              "--native-bin", binary, "--native-sha256", pin(binary), cwd=folder)

            received = command("--preflight")
            self.assertEqual(received.returncode, 0, received.stderr)
            plan_sha = hashlib.sha256(received.stdout).hexdigest()
            changed = dump(expected | {"capacityOverrides": [["market", 2]]})
            source.write_bytes(changed)
            another = command("--preflight")
            self.assertEqual(another.returncode, 0, another.stderr)
            self.assertNotEqual(another.stdout, received.stdout)
            refused = command(out, "--expect-plan-sha256", plan_sha)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertEqual(list(folder.iterdir()), [source])
            self.assertEqual(source.read_bytes(), changed)
            source.write_bytes(initial)
            result = command(out, "--expect-plan-sha256", plan_sha)
            self.assertEqual(result.returncode, 0, result.stderr)
            checkpoint = out.read_bytes()
            self.assertEqual(invoke(binary, "status", out).stdout, result.stdout)
            repeated = command(out, "--expect-plan-sha256", plan_sha)
            self.assertEqual((repeated.returncode, repeated.stdout), (2, b""))
            self.assertEqual(out.read_bytes(), checkpoint)
            self.assertEqual(source.read_bytes(), initial)

    def test_native_venue_preflight_is_pinned_and_creates_no_checkpoint(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "private-v3.json", folder / "unexpected.bin"
            raw = dump(fixture())
            source.write_bytes(raw)
            command = [sys.executable, SCRIPT, source, "--known-layout", "v0.4.126-base",
                       "--place", "market", "--source-sha256", pin(source),
                       "--native-bin", binary, "--preflight"]
            good = invoke(*command, "--native-sha256", pin(binary), cwd=folder)
            self.assertEqual(good.returncode, 0, good.stderr)
            body = json.loads(good.stdout)
            self.assertEqual((body["scope"], body["places"], body["residents"], body["waiting"]),
                             ("neutral-admission-venue-preflight-v1", 1, 3, 2))
            self.assertIs(body["published"], False)
            self.assertEqual(body["native_sha256"], pin(binary))
            self.assertEqual(len(body["projection_sha256"]), 64)
            self.assertGreater(body["payload_bytes"], 0)
            for args in (["--native-sha256", "0" * 64], ["--native-sha256", pin(binary), out]):
                bad = invoke(*command, *args, cwd=folder)
                self.assertEqual((bad.returncode, bad.stdout), (2, b""))
            self.assertEqual(list(folder.iterdir()), [source])
            self.assertEqual(source.read_bytes(), raw)

    def test_pinned_venue_migrations_reopen_and_never_clobber_the_original(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_BIN"]).resolve()
        expected_bin = pin(binary)
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "private-v3.json", folder / "new.bin"
            raw = json.dumps(fixture()).encode()
            source.write_bytes(raw)

            def migrate(target, source_sha=pin(source), native_sha=expected_bin):
                return subprocess.run(
                    [sys.executable, SCRIPT, source, target, "--known-layout", "v0.4.126-base",
                     "--place", "market", "--source-sha256", source_sha,
                     "--native-bin", binary, "--native-sha256", native_sha],
                    capture_output=True, check=False, timeout=30,
                )

            for args in ((out, "0" * 64), (out, pin(source), "1" * 64)):
                denied = migrate(*args)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertNotIn(source.name.encode(), denied.stderr)
                self.assertFalse(out.exists())
            staged = migrate(out)
            self.assertEqual(staged.returncode, 0, staged.stderr)
            reopened = subprocess.check_output([binary, "status", out], timeout=10)
            self.assertEqual(reopened, staged.stdout)
            self.assertEqual(reopened.decode().splitlines(), [
                "scope\tneutral-admission-venue", "time\t28801", "load\t1\t1\t0\t2",
                "resident\t0\t832\t853", "resident\t1\t827\t853", "resident\t2\t825\t852",
                "wait\t2\t28800\t28800", "wait\t1\t28800.5\t28801",
            ])
            before = out.read_bytes()
            self.assertEqual(stat.S_IMODE(out.stat().st_mode), 0o600)
            self.assertEqual(migrate(out).returncode, 2)
            self.assertEqual(migrate(source).returncode, 2)
            self.assertEqual(out.read_bytes(), before)
            self.assertEqual(source.read_bytes(), raw)
            self.assertEqual(set(folder.iterdir()), {source, out})
            subprocess.check_output([binary, "set-limit", out, "2"], timeout=10)
            late = subprocess.check_output([binary, "attempt", out, "1", "832", "853", "28802"], timeout=10)
            head = subprocess.check_output([binary, "attempt", out, "2", "832", "852", "28802"], timeout=10)
            self.assertIn(b"movement\t0", late)
            self.assertIn(b"movement\t1", head)
            self.assertEqual(pin(binary), expected_bin)

    def assert_capture_matches_bare(self, folder, base, expected, *, intent=None, predecessor=None):
        journal = base.with_name(base.name + ".journal")
        evidence_args = ["--legacy-journal", journal]
        if intent is not None:
            evidence_args += ["--legacy-compaction-intent", intent]
        if predecessor is not None:
            evidence_args += ["--legacy-compaction-predecessor", predecessor]
        audit = invoke(sys.executable, AUDIT, base, "--expect-materialized", expected,
                       "--emit-audit-pins", *evidence_args)
        self.assertEqual(audit.returncode, 0, audit.stderr or audit.stdout)
        observed = json.loads(audit.stdout)
        self.assertTrue(observed["expected_bytes_matched"])
        pins = folder / "trusted-cut.json"
        pins.write_bytes(dump(observed["pins"]))
        originals = [base, journal, expected, pins]
        originals += [path for path in (intent, predecessor) if path is not None]
        before = {path: (path.read_bytes(), path.stat().st_mtime_ns) for path in originals}
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_BIN"]).resolve()
        common = ("--known-layout", "v0.4.126-base", "--place", "market",
                  "--native-bin", binary, "--native-sha256", pin(binary))
        frozen, bare, refused = [folder / f"{name}.bin" for name in ("frozen", "bare", "refused")]
        recovered = invoke(sys.executable, SCRIPT, base, frozen, *common,
                           "--capture-pins", pins, *evidence_args)
        reference = invoke(sys.executable, SCRIPT, expected, bare, *common,
                           "--source-sha256", pin(expected))
        self.assertEqual(recovered.returncode, 0, recovered.stderr)
        self.assertEqual(reference.returncode, 0, reference.stderr)
        self.assertEqual(recovered.stdout, reference.stdout)
        self.assertEqual(frozen.read_bytes(), bare.read_bytes())
        self.assertEqual(invoke(binary, "status", frozen).stdout, reference.stdout)
        for incomplete in (("--capture-pins", pins), ("--source-sha256", pin(base), *evidence_args)):
            response = invoke(sys.executable, SCRIPT, base, refused, *common, *incomplete)
            self.assertEqual((response.returncode, response.stdout), (2, b""))
            self.assertFalse(refused.exists())
        self.assertEqual({path: (path.read_bytes(), path.stat().st_mtime_ns) for path in originals}, before)
        journal.write_bytes(b" " + before[journal][0])
        tampered = invoke(sys.executable, SCRIPT, base, refused, *common,
                          "--capture-pins", pins, *evidence_args)
        self.assertEqual((tampered.returncode, tampered.stdout), (2, b""))
        self.assertFalse(refused.exists())
        return binary, frozen, bare, recovered.stdout

    def test_pinned_admission_journal_handoff_matches_bare_checkpoint(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            base, expected = folder / "base.json", folder / "expected.json"
            initial = fixture()
            initial["admissionWaiting"] = [["market", [[2, 28800]]]]
            changed = {"admissionWaiting": fixture()["admissionWaiting"]}
            base.write_bytes(dump(initial))
            expected.write_bytes(dump(initial | changed))
            previous = pin(base)
            delta = {"fields": changed, "arrays": {}}
            record = {"seq": 1, "prev": previous, "delta": delta,
                      "hash": hashlib.sha256(dump([1, previous, delta])).hexdigest()}
            base.with_name(base.name + ".journal").write_bytes(dump(record) + b"\n")
            _, _, _, status = self.assert_capture_matches_bare(folder, base, expected)
            self.assertEqual(status.splitlines()[-2:], [b"wait\t2\t28800\t28800", b"wait\t1\t28800.5\t28801"])

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_176_admission_captures_resume_native_fifo(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(HERE.parent / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            env = {k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")}
            authored = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                const world = new World(4,91);
                const venue = PLACES.find(p=>p.id==='market');
                const inside = [venue.x+1,venue.y+1], outside = [venue.x-1,venue.y+1];
                world.x.fill(outside[0]); world.y.fill(outside[1]);
                [world.x[0],world.y[0]]=inside;
                world.setBuildingCapacity(venue.id,1);
                const occupancy = world._occupancy = new Occupancy(world.occupancyPlaces());
                occupancy.moved(...outside,...inside);
                assert.equal(occupancy.admit(3,...outside,...inside,world.time),false);
                await writeFile('initial-admission.json',JSON.stringify(world.serialize()));
                world.time+=1;
                assert.equal(occupancy.admit(1,...outside,...inside,world.time),false);
                world.time+=1;
                assert.equal(occupancy.admit(3,...outside,...inside,world.time),false);
                const expected = world.serialize();
                assert.deepEqual(World.deserialize(expected).serialize().admissionWaiting,
                                 [['market',[[3,28800,28802],[1,28801]]]]);
                occupancy.moved(...inside,...outside);
                assert.equal(occupancy.admit(1,...outside,...inside,world.time+1),false);
                assert.equal(occupancy.admit(3,...outside,...inside,world.time+1),true);
                await writeFile('expected-admission.json',JSON.stringify(expected));
            """, cwd=ref, env=env)
            self.assertEqual(authored.returncode, 0, authored.stderr)
            expected = ref / "expected-admission.json"
            for phase in ("journal-synced", "intent-synced", "checkpoint-synced"):
                with self.subTest(phase=phase):
                    cut = folder / phase
                    cut.mkdir()
                    base, predecessor = cut / "base.json", cut / "old.json"
                    stopped = invoke(NODE, "--input-type=module", "-e", """
                        import {copyFile,readFile} from 'node:fs/promises';
                        import {openPersistence} from './outils/persistence.mjs';
                        import {lockSave} from './outils/save-lock.mjs';
                        const [base,old,phase]=process.argv.slice(1);
                        const lock=await lockSave(base);
                        try {
                          const disk=await openPersistence(base,{compactAfter:1,onPhase: current=>{
                            if(current===phase)process.kill(process.pid,'SIGKILL');
                          }});
                          await disk.save(JSON.parse(await readFile('initial-admission.json','utf8')));
                          await copyFile(base,old);
                          await disk.save(JSON.parse(await readFile('expected-admission.json','utf8')));
                        } finally { await lock.close(); }
                    """, base, predecessor, phase, cwd=ref, env=env)
                    self.assertEqual(stopped.returncode, -signal.SIGKILL, stopped.stderr)
                    marker = None if phase == "journal-synced" else base.with_name(base.name + ".compact")
                    binary, native, control, status = self.assert_capture_matches_bare(
                        cut, base, expected, intent=marker,
                        predecessor=predecessor if phase == "checkpoint-synced" else None,
                    )
                    self.assertEqual(status.splitlines()[-2:], [b"wait\t3\t28800\t28802", b"wait\t1\t28801\t28801"])
                    for path in (native, control):
                        for slot, x, allowed in ((0, 829, b"1"), (1, 831, b"0"), (3, 831, b"1")):
                            reply = invoke(binary, "attempt", path, str(slot), str(x), "851", "28803")
                            self.assertEqual(reply.returncode, 0, reply.stderr)
                            self.assertIn(b"movement\t" + allowed + b"\n", reply.stdout)
                    self.assertEqual(native.read_bytes(), control.read_bytes())


@unittest.skipUnless(sys.platform.startswith("linux") and os.environ.get("SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"),
                     "actual standalone native Linux map binary required")
class MigratePinnedAdmissionMap(unittest.TestCase):
    def test_named_catalogue_binds_aliases_to_geometry_and_observes_committed_limits(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out, timed = folder / "source.json", folder / "map.bin", folder / "map.clocked"
            source.write_bytes(dump(fixture()))
            migrated = invoke(sys.executable, SCRIPT, source, out, "--known-layout", "v0.4.126-base",
                              "--map-place", "market", "--map-place", "clinic", "--source-sha256", pin(source),
                              "--native-bin", binary, "--native-sha256", pin(binary), cwd=folder)
            self.assertEqual(migrated.returncode, 0, migrated.stderr)
            manifest = (b"SM-NEUTRAL-PLACE-ALIASES-V1\n"
                        b"alias\t0\tnorth-gate\t830\t850\t190\t120\t5700\n"
                        b"alias\t1\tsouth-gate\t1290\t770\t190\t130\t2470\n")
            def named(mode, path, data=manifest):
                return subprocess.run([binary, mode, path], input=data, capture_output=True,
                                      check=False, timeout=30, cwd=folder)
            before = out.read_bytes()
            first = named("catalogue-named", out)
            self.assertEqual(first.returncode, 0, first.stderr)
            self.assertIn(b"identity\tcaller-alias-not-saved\n", first.stdout)
            self.assertIn(b"place\t0\tnorth-gate\t830\t850\t190\t120\t5700\t1\n", first.stdout)
            self.assertNotIn(b"resident", first.stdout)
            self.assertNotIn(b"wait", first.stdout)
            for bad in (manifest.replace(b"830", b"831"), manifest.replace(b"5700", b"1"),
                        manifest.replace(b"south-gate", b"north-gate"),
                        manifest.replace(b"alias\t1", b"alias\t2"),
                        manifest.split(b"alias\t1")[0], manifest + b"a"*4096):
                refused = named("catalogue-named", out, bad)
                self.assertNotEqual(refused.returncode, 0)
                self.assertEqual(refused.stdout, b"")
                self.assertEqual(out.read_bytes(), before)
            self.assertEqual(out.read_bytes(), before)
            resized = invoke(binary, "set-limit", out, "0", "2")
            self.assertEqual(resized.returncode, 0, resized.stderr)
            update = out.read_bytes()
            self.assertIn(b"5700\t2\n", named("catalogue-named", out).stdout)
            seed = invoke(binary, "clock-seed", out, timed, "4")
            self.assertEqual(seed.returncode, 0, seed.stderr)
            advanced = invoke(binary, "clock-advance", timed, "named-catalogue-proof-001", "0", "1000", "running")
            self.assertEqual(advanced.returncode, 0, advanced.stderr)
            clock = timed.read_bytes()
            reread = named("clock-catalogue-named", timed)
            self.assertEqual(reread.returncode, 0, reread.stderr)
            self.assertIn(b"revision\t1\n", reread.stdout)
            self.assertIn(b"place\t0\tnorth-gate\t830\t850\t190\t120\t5700\t2\n", reread.stdout)
            self.assertEqual((out.read_bytes(), timed.read_bytes()), (update, clock))

    def test_clock_phase_preflight_preserves_both_origin_formats_and_never_publishes(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source = folder / "source.json"
            original = fixture()
            source.write_bytes(dump(original))
            def command(*args):
                return invoke(sys.executable, SCRIPT, source, *args, "--known-layout", "v0.4.126-base",
                              "--map-place", "market", "--map-place", "clinic", "--source-sha256", pin(source),
                              "--native-bin", binary, "--native-sha256", pin(binary), cwd=folder)
            check = command("--clock-preflight", "--clock-ttl", "30")
            self.assertEqual(check.returncode, 0, check.stderr)
            report = json.loads(check.stdout)
            self.assertEqual((report["origin_seconds"], report["ttl_seconds"], report["places"]), (28801, 30, 2))
            self.assertIs(report["advanced"], False)
            self.assertIs(report["published"], False)
            self.assertEqual(list(folder.iterdir()), [source])
            for args in (("--clock-preflight",), ("--clock-preflight", "--clock-ttl", "86401"),
                         (folder / "should-not-exist", "--clock-preflight", "--clock-ttl", "30")):
                denied = command(*args)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertEqual(list(folder.iterdir()), [source])
            altered = dump(original | {"time": 28801.5})
            source.write_bytes(altered)
            self.assertEqual(command("--preflight").returncode, 0)
            preflight = command("--clock-source-preflight", "--clock-ttl", "30")
            self.assertEqual(preflight.returncode, 0, preflight.stderr)
            typed = json.loads(preflight.stdout)
            self.assertEqual(typed["scope"], "neutral-clocked-admission-preflight-v2")
            self.assertEqual(typed["origin_seconds"], 28801.5)
            self.assertEqual(typed["origin_seconds_f64_be"], struct.pack(">d", 28801.5).hex())
            self.assertEqual(list(folder.iterdir()), [source])
            self.assertEqual(source.read_bytes(), altered)
            out = folder / "fraction.bin"
            plan = hashlib.sha256(preflight.stdout).hexdigest()
            source.write_bytes(dump(original | {"time": 28801.25}))
            refused = command(out, "--expect-clock-source-plan-sha256", plan, "--clock-ttl", "30")
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertFalse(out.exists())
            source.write_bytes(altered)
            published = command(out, "--expect-clock-source-plan-sha256", plan, "--clock-ttl", "30")
            self.assertEqual(published.returncode, 0, published.stderr)
            self.assertIn(b"time\t28801.5\n", published.stdout)
            self.assertEqual(source.read_bytes(), altered)

    def test_reviewed_clock_plan_binds_ttl_and_reopens_exact_clocked_map(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "source.json", folder / "map.clocked"
            original = dump(fixture())
            source.write_bytes(original)
            def command(*args):
                return invoke(sys.executable, SCRIPT, source, *args, "--known-layout", "v0.4.126-base",
                              "--map-place", "market", "--map-place", "clinic", "--source-sha256", pin(source),
                              "--native-bin", binary, "--native-sha256", pin(binary), cwd=folder)
            check = command("--clock-preflight", "--clock-ttl", "30")
            self.assertEqual(check.returncode, 0, check.stderr)
            sha = hashlib.sha256(check.stdout).hexdigest()
            for args in ((out, "--clock-ttl", "31", "--expect-clock-plan-sha256", sha),
                         (out, "--expect-clock-plan-sha256", sha),
                         (out, "--clock-ttl", "30", "--expect-plan-sha256", sha)):
                denied = command(*args)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertEqual(list(folder.iterdir()), [source])
            args=(out,"--clock-ttl","30","--expect-clock-plan-sha256",sha)
            done=command(*args)
            self.assertEqual(done.returncode,0,done.stderr)
            self.assertIn(b"clock\t0\t0\t0\t30\n",done.stdout)
            self.assertEqual(invoke(binary,"clock-status",out).stdout,done.stdout)
            saved=out.read_bytes()
            self.assertEqual(command(*args).returncode,2)
            self.assertEqual((source.read_bytes(),out.read_bytes()),(original,saved))

    def test_full_geometry_clock_plan_retains_all_five_venues_after_publication(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "source.json", folder / "full.clocked"
            original = dump(fixture())
            source.write_bytes(original)
            options = ["--known-layout", "v0.4.126-base-full"]
            for place in ("market", "clinic", "farm", "homes", "depot"):
                options.extend(["--map-place", place])
            def command(*args):
                return invoke(sys.executable, SCRIPT, source, *args, *options,
                              "--source-sha256", pin(source), "--native-bin", binary,
                              "--native-sha256", pin(binary), "--clock-ttl", "30", cwd=folder)
            check = command("--clock-preflight")
            self.assertEqual(check.returncode, 0, check.stderr)
            report = json.loads(check.stdout)
            self.assertEqual((report["origin_seconds"], report["places"], report["waiting"]), (28801, 5, 2))
            self.assertEqual(set(folder.iterdir()), {source})
            result = command(out, "--expect-clock-plan-sha256", hashlib.sha256(check.stdout).hexdigest())
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, invoke(binary, "clock-status", out).stdout)
            active = invoke(binary, "clock-advance", out, "full-geometry-clock-step-01", "0", "1000", "running")
            self.assertEqual(active.returncode, 0, active.stderr)
            catalogue = invoke(binary, "clock-catalogue", out)
            self.assertEqual(catalogue.returncode, 0, catalogue.stderr)
            self.assertEqual(sum(row.startswith(b"place\t") for row in catalogue.stdout.splitlines()), 5)
            self.assertEqual(source.read_bytes(), original)

    def test_received_clock_seed_refuses_same_tick_but_altered_receipts(self):
        binary, options = self.arguments()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out, receipt = (folder / name for name in ("source.json", "untouched.bin", "receipted.bin"))
            raw = dump(fixture())
            source.write_bytes(raw)
            def command(*args):
                return invoke(sys.executable, SCRIPT, source, *args, *options,
                              "--source-sha256", pin(source), "--clock-ttl", "30", cwd=folder)
            check = command("--clock-preflight")
            self.assertEqual(check.returncode, 0, check.stderr)
            review = ("--expect-clock-plan-sha256", hashlib.sha256(check.stdout).hexdigest())
            self.assertEqual(command(out, "--verify-clock-seed", *review).returncode, 2)
            self.assertFalse(out.exists())
            self.assertEqual(command(out, *review).returncode, 0)
            good = command(out, "--verify-clock-seed", *review)
            self.assertEqual(good.returncode, 0, good.stderr)
            report = json.loads(good.stdout)
            self.assertTrue(report["exact"])
            self.assertFalse(report["written"])
            self.assertEqual(report["checkpoint_sha256"], pin(out))
            original = out.read_bytes()
            receipt.write_bytes(original)
            changed = invoke(binary, "clock-advance", receipt, "clock-zero-elapsed-receipt", "0", "0", "paused")
            self.assertEqual(changed.returncode, 0, changed.stderr)
            altered = receipt.read_bytes()
            self.assertNotEqual(altered, original)
            rejected = command(receipt, "--verify-clock-seed", *review)
            self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
            self.assertEqual((source.read_bytes(), out.read_bytes(), receipt.read_bytes()), (raw, original, altered))

    def test_full_registry_bundle_binds_review_and_restores_exact_clock_without_rewriting(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        native_pin = pin(binary)
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "source.json", folder / "reviewed.bundle"
            original = dump(fixture())
            source.write_bytes(original)
            options = ["--known-layout", "v0.4.126-base-full", "--clock-ttl", "30",
                       "--native-bin", binary, "--native-sha256", native_pin]
            for place in ("market", "clinic", "farm", "homes", "depot"):
                options.extend(["--map-place", place])

            def command(*args):
                return invoke(sys.executable, SCRIPT, source, *args, *options,
                              "--source-sha256", pin(source), cwd=folder)

            plain = command("--clock-source-preflight")
            review = command("--clock-source-preflight", "--clock-bundle")
            self.assertEqual((plain.returncode, review.returncode), (0, 0), (plain.stderr, review.stderr))
            report = json.loads(review.stdout)
            self.assertEqual(report["plan_schema"], "simumonde-source-bound-clocked-admission-registry-v1")
            self.assertEqual(report["places"], 5)
            self.assertEqual(len(report["registry_sha256"]), 64)
            self.assertEqual(set(folder.iterdir()), {source})
            plain_trust = ("--expect-clock-source-plan-sha256", hashlib.sha256(plain.stdout).hexdigest())
            bundle_trust = ("--expect-clock-source-plan-sha256", hashlib.sha256(review.stdout).hexdigest())
            wrong = command(out, "--clock-bundle", *plain_trust)
            self.assertEqual((wrong.returncode, wrong.stdout), (2, b""))
            self.assertFalse(out.exists())

            passed = command(out, "--clock-bundle", *bundle_trust)
            self.assertEqual(passed.returncode, 0, passed.stderr)
            archived = out.read_bytes()
            self.assertEqual(set(folder.iterdir()), {source, out})
            self.assertIn(b"park", passed.stdout)
            self.assertEqual(invoke(binary, "bundle-catalogue", out).stdout, passed.stdout)
            self.assertEqual(command(out, "--clock-bundle", *bundle_trust).returncode, 2)
            observed = command(out, "--verify-clock-bundle", *bundle_trust)
            self.assertEqual(observed.returncode, 0, observed.stderr)
            body = json.loads(observed.stdout)
            self.assertEqual(body["bundle_sha256"], pin(out))
            self.assertEqual(body["registry_sha256"], report["registry_sha256"])
            self.assertIs(body["written"], False)
            source.write_bytes(original + b"\n")
            self.assertEqual(command(out, "--verify-clock-bundle", *bundle_trust).returncode, 2)
            source.write_bytes(original)

            restored, direct = folder / "restored.bin", folder / "direct.bin"
            self.assertEqual(invoke(binary, "bundle-restore-clock", out, restored).returncode, 0)
            self.assertEqual(command(direct, *plain_trust).returncode, 0)
            self.assertEqual(restored.read_bytes(), direct.read_bytes())
            altered = folder / "altered.bundle"
            broken = bytearray(archived)
            broken[-1] ^= 1
            altered.write_bytes(broken)
            denied = command(altered, "--verify-clock-bundle", *bundle_trust)
            self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            self.assertEqual(altered.read_bytes(), broken)
            self.assertEqual(out.read_bytes(), archived)
            self.assertEqual(source.read_bytes(), original)

    def test_exact_frozen_suspension_stays_closed_in_the_neutral_bundle(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "source.json", folder / "reviewed.bundle"
            doc = fixture() | {"centralSuspended": True, "admissionWaiting": [],
                               "capacityOverrides": [["market", 3], ["clinic", 2]]}
            archive = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
            if archive:
                self.assertIsNotNone(NODE)
                archive = Path(archive).resolve()
                self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
                extract = runpy.run_path(str(HERE.parent / "verify-reference-browser.py"))["extract_reference"]
                ref = extract(archive, folder)
                measured = invoke(NODE, "--input-type=module", "-e", """
                    import assert from 'node:assert/strict';
                    import {World} from './src/core.mjs';
                    const w=new World(4,79);
                    w.setBuildingCapacity('market',3);
                    w.setBuildingCapacity('clinic',2);
                    w.setCentralSuspended(true);
                    assert.equal(w.capacityOverrides.get('market'), 3);
                    assert.equal(w.effectiveCapacityOverride('market'), 0);
                    assert.equal(w.effectiveCapacityOverride('clinic'), 2);
                    process.stdout.write(JSON.stringify(w.serialize()));
                """, cwd=ref)
                self.assertEqual((measured.returncode, measured.stderr), (0, b""))
                doc = json.loads(measured.stdout)

            original = dump(doc)
            source.write_bytes(original)
            options = ["--known-layout", "v0.4.126-base-full", "--clock-ttl", "30",
                       "--native-bin", binary, "--native-sha256", pin(binary)]
            for place in ("market", "clinic", "farm", "homes", "depot"):
                options.extend(["--map-place", place])

            def command(*args):
                return invoke(sys.executable, SCRIPT, source, *args, *options,
                              "--source-sha256", pin(source), cwd=folder)

            freeze = "--freeze-effective-capacity"
            review_args = ("--clock-source-preflight", "--clock-bundle")
            for refused in (command(*review_args),
                            command("--clock-preflight", "--clock-bundle", freeze),
                            command("--clock-source-preflight", freeze)):
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            review = command(*review_args, freeze)
            self.assertEqual((review.returncode, review.stderr), (0, b""))
            self.assertEqual(json.loads(review.stdout)["places"], 5)
            self.assertFalse(out.exists())
            trust = ("--expect-clock-source-plan-sha256", hashlib.sha256(review.stdout).hexdigest())
            denied = command(out, "--clock-bundle", *trust)
            self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            self.assertFalse(out.exists())
            published = command(out, "--clock-bundle", freeze, *trust)
            self.assertEqual((published.returncode, published.stderr), (0, b""))
            expected = out.read_bytes()
            reopened = invoke(binary, "bundle-catalogue", out)
            self.assertEqual((reopened.returncode, reopened.stdout), (0, published.stdout))
            rows = {r.split(b"\t")[2]: r.split(b"\t")[-1] for r in reopened.stdout.splitlines()
                    if r.startswith(b"place\t")}
            self.assertEqual((rows[b"market"], rows[b"clinic"]), (b"0", b"2"))
            self.assertEqual(command(out, "--verify-clock-bundle", freeze, *trust).returncode, 0)
            for changed in (
                original + b"\n",
                dump(doc | {"centralSuspended": False}),
                dump(doc | {"centralSuspended": 1}),
                dump(doc | {"eastSuspended": True}),
                dump(doc | {"admissionWaiting": [["market", [[0, 0]]]]}),
                dump(doc | {"capacityOverrides": [["market", -1]]}),
            ):
                source.write_bytes(changed)
                refused = command(out, "--verify-clock-bundle", freeze, *trust)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertEqual(source.read_bytes(), changed)
                self.assertEqual(out.read_bytes(), expected)

    def test_clock_source_review_refuses_a_re_pinned_equivalent_source(self):
        binary, options = self.arguments()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out, refused = (folder / name for name in ("source.json", "map.bin", "rejected.bin"))
            raw = dump(fixture())
            variant = raw + b"\n"
            source.write_bytes(raw)

            def command(*args):
                return invoke(sys.executable, SCRIPT, source, *args, *options,
                              "--source-sha256", pin(source), "--clock-ttl", "30", cwd=folder)
            first = command("--clock-source-preflight")
            self.assertEqual(first.returncode, 0, first.stderr)
            typed_only = command("--clock-preflight")
            self.assertEqual(typed_only.returncode, 0, typed_only.stderr)
            review = ("--expect-clock-source-plan-sha256", hashlib.sha256(first.stdout).hexdigest())
            self.assertEqual(command(out, *review).returncode, 0)
            original = out.read_bytes()
            source.write_bytes(variant)
            other = command("--clock-source-preflight")
            self.assertEqual(other.returncode, 0, other.stderr)
            self.assertNotEqual(other.stdout, first.stdout)
            self.assertEqual(command("--clock-preflight").stdout, typed_only.stdout)
            self.assertEqual(command(refused, *review).returncode, 2)
            self.assertEqual(command(out, "--verify-clock-seed", *review).returncode, 2)
            self.assertEqual(command(out, "--verify-clock-seed", "--expect-clock-plan-sha256", review[1]).returncode, 2)
            self.assertFalse(refused.exists())
            self.assertEqual(out.read_bytes(), original)
            self.assertEqual(source.read_bytes(), variant)
            source.write_bytes(raw)
            self.assertEqual(command(out, "--verify-clock-seed", *review).returncode, 0)

    def test_exact_reviewed_map_plan_refuses_clock_and_reopens_unclocked_cut(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "source.json", folder / "new-map.bin"
            raw = dump(fixture())
            source.write_bytes(raw)

            def command(*args):
                return invoke(sys.executable, SCRIPT, source, *args, "--known-layout", "v0.4.126-base",
                              "--map-place", "market", "--map-place", "clinic", "--source-sha256", pin(source),
                              "--native-bin", binary, "--native-sha256", pin(binary), cwd=folder)

            planned = command("--preflight")
            self.assertEqual(planned.returncode, 0, planned.stderr)
            sha = hashlib.sha256(planned.stdout).hexdigest()
            for args in ((out, "--clock-ttl", "30", "--expect-plan-sha256", sha),
                         (out, "--expect-plan-sha256", "0" * 64),
                         ("--preflight", "--expect-plan-sha256", sha)):
                denied = command(*args)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertEqual(list(folder.iterdir()), [source])
            published = command(out, "--expect-plan-sha256", sha)
            self.assertEqual(published.returncode, 0, published.stderr)
            inspected = invoke(binary, "status", out)
            self.assertEqual((inspected.returncode, inspected.stdout), (0, published.stdout))
            self.assertEqual(source.read_bytes(), raw)

    def test_native_admission_map_preflight_checks_both_venues_without_a_clock_or_file(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source = folder / "private-v3.json"
            raw = dump(fixture())
            source.write_bytes(raw)
            command = [sys.executable, SCRIPT, source, "--known-layout", "v0.4.126-base",
                       "--map-place", "market", "--map-place", "clinic", "--source-sha256", pin(source),
                       "--native-bin", binary, "--native-sha256", pin(binary), "--preflight"]
            good = invoke(*command, cwd=folder)
            self.assertEqual(good.returncode, 0, good.stderr)
            body = json.loads(good.stdout)
            self.assertEqual((body["scope"], body["places"], body["residents"], body["waiting"]),
                             ("neutral-admission-map-preflight-v1", 2, 3, 2))
            self.assertIs(body["published"], False)
            self.assertEqual(body["native_sha256"], pin(binary))
            self.assertGreater(body["payload_bytes"], 0)
            bad = invoke(*command, "--clock-ttl", "30", cwd=folder)
            self.assertEqual((bad.returncode, bad.stdout), (2, b""))
            self.assertEqual(list(folder.iterdir()), [source])
            self.assertEqual(source.read_bytes(), raw)

    def arguments(self):
        binary = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        return binary, ("--known-layout", "v0.4.126-base", "--map-place", "clinic", "--map-place", "market",
                        "--native-bin", binary, "--native-sha256", pin(binary))

    def test_map_projection_rejects_mixed_profile_bad_place_and_tampered_pins(self):
        binary, options = self.arguments()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "state.json", folder / "map.bin"
            doc = fixture()
            doc["capacityOverrides"].append(["clinic", 2])
            doc["admissionWaiting"].append(["clinic", [[1, 28800]]])
            raw = dump(doc)
            source.write_bytes(raw)

            def migrate(choices=options, trusted=pin(source), target=out):
                return invoke(sys.executable, SCRIPT, source, target, *choices,
                              "--source-sha256", trusted)

            for opts, expected in ((options[:4] + options[6:], pin(source)),
                                   (options + ("--place", "market"), pin(source)),
                                   (options, "0" * 64)):
                refused = migrate(opts, expected)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertFalse(out.exists())

            repeated = options[:5] + ("clinic",) + options[6:]
            self.assertEqual(migrate(repeated).returncode, 2)
            doc["admissionWaiting"][1][0] = "fair"
            source.write_bytes(dump(doc))
            self.assertEqual(migrate(trusted=pin(source)).returncode, 2)
            source.write_bytes(raw)
            accepted = migrate()
            self.assertEqual(accepted.returncode, 0, accepted.stderr)
            self.assertEqual(invoke(binary, "status", out).stdout, accepted.stdout)
            self.assertIn(b"wait\t0\t1\t28800.5\t28801\n", accepted.stdout)
            self.assertIn(b"wait\t1\t1\t28800\t28800\n", accepted.stdout)
            before = out.read_bytes()
            self.assertEqual(migrate().returncode, 2)
            self.assertEqual(out.read_bytes(), before)
            cancelled = invoke(binary, "cancel", out, "1", "28802")
            self.assertEqual(cancelled.returncode, 0, cancelled.stderr)
            self.assertIn(b"cancelled\t0\ncancelled\t1\n", cancelled.stdout)
            self.assertEqual(source.read_bytes(), raw)

    def test_clocked_handoff_does_not_publish_partial_map(self):
        binary, options = self.arguments()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, out = folder / "source.json", folder / "clocked.bin"
            doc = fixture()
            doc["capacityOverrides"].append(["clinic", 1])
            doc["admissionWaiting"].append(["clinic", [[1, 28800]]])

            def migrate(clock_ttl, argv=options):
                return invoke(sys.executable, SCRIPT, source, out, *argv,
                              "--source-sha256", pin(source), "--clock-ttl", clock_ttl)

            fraction = dump(doc | {"time": (1 << 40) + 0.5})
            source.write_bytes(fraction)
            late = migrate("1")
            self.assertEqual((late.returncode, late.stdout), (2, b""))
            self.assertEqual(set(folder.iterdir()), {source})
            self.assertEqual(source.read_bytes(), fraction)

            raw = dump(doc)
            source.write_bytes(raw)
            single = options[:2] + ("--place", "market") + options[6:]
            for ttl, argv in (("-1", options), ("86401", options), ("1", single)):
                denied = migrate(ttl, argv)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertFalse(out.exists())

            result = migrate("1")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, invoke(binary, "clock-status", out).stdout)
            self.assertTrue(result.stdout.startswith(b"scope\tneutral-clocked-admission-map\nclock\t0\t0\t0\t1\n"))
            self.assertEqual(set(folder.iterdir()), {source, out})
            self.assertEqual(stat.S_IMODE(out.stat().st_mode), 0o600)
            before = out.read_bytes()
            self.assertEqual(migrate("1").returncode, 2)
            self.assertEqual(out.read_bytes(), before)
            self.assertEqual(source.read_bytes(), raw)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_first_tick_keeps_exact_admission_origin_across_native_reopens(self):
        binary, options = self.arguments()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(HERE.parent / "verify-reference-browser.py"))
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = support["extract_reference"](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                const world = new World(4,91);
                world.step();
                assert.equal(world.tickCount, 1);
                assert.equal(world.time, 28801.2);
                const places = ['market','clinic'].map(id => PLACES.find(p=>p.id===id));
                const occupancy = world._occupancy = new Occupancy(world.occupancyPlaces());
                for(const [index,venue] of places.entries()) {
                  const inside = [venue.x+1,venue.y+1], outside = [venue.x-1,venue.y+1];
                  [world.x[2*index],world.y[2*index]] = inside;
                  [world.x[2*index+1],world.y[2*index+1]] = outside;
                  world.setBuildingCapacity(venue.id,1);
                  occupancy.moved(...outside,...inside);
                  assert.equal(occupancy.admit(2*index+1,...outside,...inside,world.time),false);
                }
                const saved = world.serialize();
                assert.deepEqual(Object.fromEntries(World.deserialize(saved).serialize().admissionWaiting),
                                 {market:[[1,28801.2]],clinic:[[3,28801.2]]});
                await writeFile('fractional-cut.json', JSON.stringify(saved));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            source, out = ref / "fractional-cut.json", folder / "fractional.native"
            original = source.read_bytes()
            args = (*options, "--source-sha256", pin(source), "--clock-ttl", "1")
            review = invoke(sys.executable, SCRIPT, source, *args, "--clock-source-preflight")
            self.assertEqual(review.returncode, 0, review.stderr)
            bits = lambda seconds: struct.pack(">d", seconds).hex()
            self.assertEqual(json.loads(review.stdout)["origin_seconds_f64_be"], bits(28801.2))
            plan = hashlib.sha256(review.stdout).hexdigest()
            result = invoke(sys.executable, SCRIPT, source, out, *args, "--expect-clock-source-plan-sha256", plan)
            self.assertEqual(result.returncode, 0, result.stderr)
            for tick in range(3):
                raw = out.read_bytes()
                observed = invoke(binary, "clock-origin", out)
                self.assertEqual(observed.returncode, 0, observed.stderr)
                self.assertEqual(json.loads(observed.stdout), {
                    "scope": "neutral-admission-clock-origin-v1", "origin_seconds_f64_be": bits(28801.2),
                    "committed_seconds_f64_be": bits(28801.2 + tick), "native_ticks": tick, "revision": tick,
                })
                self.assertEqual(out.read_bytes(), raw)
                if tick < 2:
                    advance = invoke(binary, "clock-advance", out, f"archived-fraction-{tick}", str(tick), "1000", "running")
                    self.assertEqual(advance.returncode, 0, advance.stderr)
                    self.assertEqual(advance.stdout.count(b"wait\t"), 2 if tick == 0 else 0)
            self.assertEqual(source.read_bytes(), original)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_actual_archived_two_venue_pair_matches_materialized_native_map(self):
        binary, options = self.arguments()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(HERE.parent / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                const world = new World(4,91);
                const places = ['market','clinic'].map(id => PLACES.find(p=>p.id===id));
                const occupancy = world._occupancy = new Occupancy(world.occupancyPlaces());
                for(const [index,venue] of places.entries()) {
                  const inside = [venue.x+1,venue.y+1], outside = [venue.x-1,venue.y+1];
                  [world.x[2*index],world.y[2*index]] = inside;
                  [world.x[2*index+1],world.y[2*index+1]] = outside;
                  world.setBuildingCapacity(venue.id,1);
                  occupancy.moved(...outside,...inside);
                }
                const disk = await openPersistence('frozen.json',{compactAfter:32});
                await disk.save(world.serialize());
                for(const [index,venue] of places.entries()) {
                  const inside = [venue.x+1,venue.y+1], outside = [venue.x-1,venue.y+1];
                  assert.equal(occupancy.admit(2*index+1,...outside,...inside,world.time),false);
                  world.time++;
                }
                const expected = world.serialize();
                assert.deepEqual(Object.fromEntries(World.deserialize(expected).serialize().admissionWaiting),
                                 {market:[[1,28800]],clinic:[[3,28801]]});
                await disk.save(expected);
                await writeFile('expected.json',JSON.stringify(expected));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            frozen, journal, expected = [ref / name for name in ("frozen.json", "frozen.json.journal", "expected.json")]
            audit = invoke(sys.executable, AUDIT, frozen, "--legacy-journal", journal,
                           "--expect-materialized", expected, "--emit-audit-pins")
            self.assertEqual(audit.returncode, 0, audit.stderr or audit.stdout)
            observed = json.loads(audit.stdout)
            self.assertTrue(observed["expected_bytes_matched"])
            pins = folder / "verified-evidence.json"
            pins.write_bytes(dump(observed["pins"]))
            raw = {path: path.read_bytes() for path in (frozen, journal, expected, pins)}
            paired, bare = folder / "paired.bin", folder / "bare.bin"
            recovered = invoke(sys.executable, SCRIPT, frozen, paired, *options,
                               "--legacy-journal", journal, "--capture-pins", pins)
            known = invoke(sys.executable, SCRIPT, expected, bare, *options, "--source-sha256", pin(expected))
            self.assertEqual(recovered.returncode, 0, recovered.stderr)
            self.assertEqual(known.returncode, 0, known.stderr)
            self.assertEqual(recovered.stdout, known.stdout)
            self.assertEqual(paired.read_bytes(), bare.read_bytes())
            self.assertEqual(raw, {path: path.read_bytes() for path in raw})
            clocked, control = folder / "clocked.bin", folder / "clock-control.bin"
            direct = invoke(sys.executable, SCRIPT, frozen, clocked, *options, "--clock-ttl", "2",
                            "--legacy-journal", journal, "--capture-pins", pins)
            separately = invoke(binary, "clock-seed", bare, control, "2")
            self.assertEqual(direct.returncode, 0, direct.stderr)
            self.assertEqual(separately.returncode, 0, separately.stderr)
            self.assertEqual(direct.stdout, separately.stdout)
            self.assertEqual(clocked.read_bytes(), control.read_bytes())
            self.assertEqual(raw, {path: path.read_bytes() for path in raw})
            for path in (paired, bare):
                closed = invoke(binary, "set-limit", path, "0", "0")
                self.assertEqual(closed.returncode, 0, closed.stderr)
                self.assertIn(b"load\t0\t0\t1\t1\t0\n", closed.stdout)
                self.assertIn(b"wait\t1\t3\t28801\t28801\n", closed.stdout)
            self.assertEqual(paired.read_bytes(), bare.read_bytes())

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_211_two_capped_places_preserve_catalogue_after_native_reopen(self):
        binary, options = self.arguments()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(HERE.parent / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            baseline = invoke(NODE, "--test", "tests/place-registry.test.mjs", cwd=ref)
            self.assertEqual(baseline.returncode, 0, baseline.stderr or baseline.stdout)
            self.assertIn(b"pass 3", baseline.stdout)
            archived = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world = new World(10);
                const initial = world.placeCatalogue();
                world.setBuildingCapacity('market',0);
                const source = world.serialize();
                const catalog = world.placeCatalogue();
                assert.equal(catalog.find(p=>p.id==='market').capacity,0);
                assert.equal(catalog.find(p=>p.id==='park').capacity,null);
                assert.deepEqual(World.deserialize(source).placeCatalogue(),catalog);
                await writeFile('comparison-input.json',JSON.stringify(source));
                await writeFile('comparison-oracle.json',JSON.stringify({initial,catalog}));
            """, cwd=ref)
            self.assertEqual(archived.returncode, 0, archived.stderr or archived.stdout)
            source = ref / "comparison-input.json"
            record = json.loads((ref / "comparison-oracle.json").read_bytes())
            saved = source.read_bytes()
            out = folder / "neutral-map"
            migrated = invoke(sys.executable, SCRIPT, source, out, *options, "--source-sha256", pin(source))
            self.assertEqual(migrated.returncode, 0, migrated.stderr or migrated.stdout)
            expected = []
            for n, key in enumerate(("market","clinic")):
                later = next(row for row in record["catalog"] if row["id"] == key)
                earlier = next(row for row in record["initial"] if row["id"] == key)
                expected.append((n,key,*(later[k] for k in ("x","y","w","h")),
                                 earlier["capacity"],later["capacity"]))
            lines = ["SM-NEUTRAL-PLACE-ALIASES-V1"]
            lines.extend("\t".join(map(str,("alias",*row[:-1]))) for row in expected)
            manifest = ("\n".join(lines)+"\n").encode("ascii")
            def catalogue(data):
                return subprocess.run([binary, "catalogue-named", out], input=data, capture_output=True,
                                      check=False, timeout=30, cwd=folder)
            before = out.read_bytes()
            first, second = catalogue(manifest), catalogue(manifest)
            self.assertEqual((first.returncode,second.returncode), (0,0), first.stderr or second.stderr)
            self.assertEqual(first.stdout, second.stdout)
            self.assertIn(b"caller-alias-not-saved", first.stdout)
            view = [line.split("\t")[1:] for line in first.stdout.decode("ascii").splitlines()
                    if line.startswith("place\t")]
            self.assertEqual(view, [list(map(str,row)) for row in expected])
            self.assertEqual(expected[0][-1], 0)
            self.assertNotIn(b"park", first.stdout)
            wrong = manifest.replace(b"830",b"831",1)
            self.assertNotEqual(wrong, manifest)
            refused = catalogue(wrong)
            self.assertNotEqual(refused.returncode, 0)
            self.assertFalse(refused.stdout)
            self.assertEqual(out.read_bytes(), before)
            self.assertEqual(source.read_bytes(), saved)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_182_admission_report_survives_native_reopen_read_only(self):
        binary, options = self.arguments()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(HERE.parent / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            original = invoke(NODE, "--test", "--test-name-pattern",
                              "world admission diagnostics survive save and restore",
                              "tests/occupancy.test.mjs", cwd=ref)
            self.assertEqual(original.returncode, 0, original.stderr or original.stdout)
            self.assertIn(b"pass 1", original.stdout)
            archive_run = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                const world = new World(3,91);
                const venue = PLACES.find(p=>p.id==='market');
                const inside = [venue.x+1,venue.y+1], outside = [venue.x-1,venue.y+1];
                world.x.fill(outside[0]); world.y.fill(outside[1]);
                [world.x[0],world.y[0]]=inside;
                world.setBuildingCapacity(venue.id,1);
                const occupancy = world._occupancy = new Occupancy(world.occupancyPlaces());
                occupancy.moved(...outside,...inside);
                assert.equal(occupancy.admit(1,...outside,...inside,world.time-100),false);
                const saved = world.serialize();
                const recreated = World.deserialize(saved);
                const report = recreated.admissionDiagnostics(50).find(row=>row.id===venue.id);
                assert.deepEqual(recreated.serialize(), saved);
                await writeFile('observation.json',JSON.stringify(saved));
                console.log(JSON.stringify([report.waiting, report.oldestSeconds,
                                            report.meanSeconds, report.overdue, report.available]));
            """, cwd=ref)
            self.assertEqual(archive_run.returncode, 0, archive_run.stderr)
            archived = json.loads(archive_run.stdout)
            self.assertEqual(archived, [1, 100, 100, 1, 0])
            source, native = ref / "observation.json", folder / "native.bin"
            source_before = source.read_bytes()
            migrated = invoke(sys.executable, SCRIPT, source, native, *options,
                              "--source-sha256", pin(source))
            self.assertEqual(migrated.returncode, 0, migrated.stderr)
            before = native.read_bytes()
            report = invoke(binary, "report", native, "50")
            self.assertEqual(report.returncode, 0, report.stderr)
            numbers = report.stdout.splitlines()[1].decode().split("\t")
            self.assertEqual((numbers[:2], list(map(int, numbers[2:]))), (["waiting", "0"], archived))
            age = invoke(binary, "age", native, "0", "1")
            self.assertEqual((age.returncode, age.stdout), (0, b"age\t100\n"))
            self.assertEqual((source.read_bytes(), native.read_bytes()), (source_before, before))
