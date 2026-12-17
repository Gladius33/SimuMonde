"""A native joint cut and overlay bind the same immutable historical capture."""
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
ARCHIVE = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
BINS = [os.environ.get("SIMUMONDE_" + name) for name in
        ("HISTORICAL_NAVIGATION_BIN", "NEUTRAL_ADMISSION_MAP_BIN", "NEUTRAL_SCENARIO_BIN")]
NODE = shutil.which("node")


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def call(*args, **kwargs):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, **kwargs)


@unittest.skipUnless(sys.platform.startswith("linux") and ARCHIVE and NODE and all(BINS),
                     "archived producer and three real Linux executables required")
class NeutralJournalCut(unittest.TestCase):
    def checked(self, *args):
        r = call(sys.executable, "-B", *args)
        self.assertEqual((r.returncode, r.stderr), (0, b""))
        return r.stdout, json.loads(r.stdout)

    def test_native_neutral_cut_and_rng_refuse_a_bare_copy_of_the_same_journal_tip(self):
        self.check_cut(east=False)

    def test_east_journal_restores_post_checkpoint_road_and_admission_state(self):
        self.check_cut(east=True)

    def test_east_pending_compaction_uses_only_the_verified_frozen_lineage(self):
        for phase in ("intent-synced", "checkpoint-synced", "journal-cleared"):
            with self.subTest(phase=phase):
                self.check_cut(east=True, compaction_phase=phase)

    def check_cut(self, *, east, compaction_phase=None):
        arc = Path(ARCHIVE).resolve()
        nav, adm, rng = [Path(p).resolve() for p in BINS]
        self.assertEqual(digest(arc.read_bytes()),
                         "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile,copyFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                import {lockSave} from './outils/save-lock.mjs';
                const world = new World(4,79);
                const east=process.argv[1]==='east';
                if(east) {
                    assert.ok(world.activateEastMarket(20));
                    [world.x[0],world.y[0]]=[1801,781];
                    [world.x[1],world.y[1]]=[1799,781];
                }
                const phase=process.argv[2];
                const base = 'capture.json', lease = await lockSave(base);
                try {
                    const disk = await openPersistence(base,phase ? {compactAfter:1,onPhase: current=>{
                        if(current===phase)process.kill(process.pid,'SIGKILL');
                    }} : undefined);
                    assert.equal((await disk.save(world.serialize())).mode,'checkpoint');
                    if(phase)await copyFile(base,'capture.predecessor');
                    world.setPlayer(1040,940);
                    if(east) {
                        world.setRoadClosed(0,1,true);
                        world._setDestination(1,1801,781);
                        world.setBuildingCapacity('market-east',1);
                        const o=world._occupancy=new Occupancy(world.occupancyPlaces());
                        o.moved(1799,781,1801,781);
                        assert.equal(o.admit(1,1799,781,1801,781,world.time),false);
                    }
                    world.rand();
                    const target=world.serialize();
                    await writeFile('exact-tip.json',JSON.stringify(target));
                    world.rand();
                    await writeFile('archived-rng.json',JSON.stringify({seed:target.seed,next:world.seed}));
                    assert.equal((await disk.save(target)).mode,'delta');
                } finally { await lease.close(); }
            """, "east" if east else "base", *((compaction_phase,) if compaction_phase else ()), cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual(made.returncode, -9 if compaction_phase else 0, made.stderr)
            archived = json.loads((ref / "archived-rng.json").read_bytes())
            base = ref / "capture.json"
            journal = ref / "capture.json.journal"
            tip = ref / "exact-tip.json"
            retained = ref / "capture.predecessor"
            intent = ref / "capture.json.compact"
            chain = ("--legacy-journal", journal)
            sources = [base, journal, tip]
            if compaction_phase:
                chain += ("--legacy-compaction-intent", intent)
                sources += [intent, retained]
                if compaction_phase != "intent-synced":
                    chain += ("--legacy-compaction-predecessor", retained)
            frozen = {f: f.read_bytes() for f in sources if f.exists()}
            audit_args = (SCRIPTS / "audit-legacy-capture.py", base, *chain,
                          "--expect-materialized", tip, "--emit-audit-pins")
            if compaction_phase == "journal-cleared":
                failed = call(sys.executable, "-B", *audit_args)
                self.assertNotEqual(failed.returncode, 0)
                self.assertNotIn("pins", json.loads(failed.stdout))
                self.assertEqual({f: f.read_bytes() for f in frozen}, frozen)
                return
            _, audit = self.checked(*audit_args)
            pins = folder / "independent.pins"
            pins.write_text(json.dumps(audit["pins"]), encoding="ascii")
            source = (base, "--capture-pins", pins, *chain)
            cut_tool = SCRIPTS / "review-neutral-world-cut.py"
            native = ("--navigation-bin", nav, "--navigation-sha256", digest(nav.read_bytes()),
                      "--admission-bin", adm, "--admission-sha256", digest(adm.read_bytes()),
                      "--ttl-seconds", 0)
            layout = ("--known-layout", "v0.4.126-east") if east else ()
            preflight, projected = self.checked(cut_tool, *source, *layout, "--verify-source-only")
            self.assertEqual(preflight, self.checked(
                cut_tool, *source, *layout, "--verify-source-only")[0])
            self.assertEqual(projected["schema"], "simumonde-neutral-source-projection-review-v2")
            self.assertEqual(projected["capture_evidence"], audit["pins"])
            self.assertEqual(projected["source_sha256"], digest(tip.read_bytes()))
            self.assertFalse(any(projected[key] for key in
                                 ("native_verified", "published", "world_state_migrated")))
            bare_raw, bare = self.checked(
                cut_tool, tip, "--source-sha256", digest(tip.read_bytes()), *layout,
                "--verify-source-only",
            )
            self.assertEqual(bare["schema"], "simumonde-neutral-source-projection-review-v1")
            self.assertNotIn("capture_evidence", bare)
            self.assertEqual(bare["projected_inputs"], projected["projected_inputs"])
            self.assertNotEqual(digest(bare_raw), digest(preflight))

            marker = folder / "must-not-run-native"
            trap = folder / "marker-program"
            trap.write_text("#!/bin/sh\nprintf ran > \"$0-ran\"\nexit 89\n", encoding="ascii")
            trap.chmod(0o700)
            trap_run = ("--navigation-bin", trap, "--navigation-sha256", digest(trap.read_bytes()),
                        "--admission-bin", trap, "--admission-sha256", digest(trap.read_bytes()),
                        "--ttl-seconds", 0)
            for unauthorized in (digest(bare_raw), digest(preflight+b"\n")):
                refused_review = call(
                    sys.executable, "-B", cut_tool, *source, *trap_run, *layout,
                    "--expect-source-review-sha256", unauthorized,
                    "--publish", marker, "--expect-review-sha256", "0"*64,
                )
                self.assertEqual((refused_review.returncode, refused_review.stdout), (2, b""))
                self.assertFalse(marker.exists())
                self.assertFalse(trap.with_name(trap.name+"-ran").exists())
            joined = (*source, "--expect-source-review-sha256", digest(preflight))
            raw, review = self.checked(cut_tool, *joined, *native, *layout)
            self.assertEqual(review["navigation"]["source"], audit["pins"])
            self.assertEqual(review["admission"]["source"], audit["pins"])
            self.assertEqual(review["source_sha256"], digest(tip.read_bytes()))
            cut = folder / "native-cut"
            self.checked(cut_tool, *joined, *native, *layout, "--publish", cut,
                         "--expect-review-sha256", digest(raw))
            receiver_tool = SCRIPTS / "receive-neutral-world-cut.py"
            readonly_pair = (receiver_tool, cut, "--bundle-sha256", digest(cut.read_bytes()),
                             "--expect-review-sha256", digest(raw), "--verify-both",
                             *native[:-2])
            _, pair = self.checked(*readonly_pair, "--expect-capture-pins", pins)
            self.assertTrue(pair["capture_pins_matched"])
            self.assertFalse(pair["published"])
            self.assertEqual(pair["source_sha256"], digest(tip.read_bytes()))

            unrelated = folder / "different-journal.pins"
            altered_pins = audit["pins"] | {"sha256": audit["pins"]["sha256"] | {"journal": "0"*64}}
            unrelated.write_text(json.dumps(altered_pins), encoding="ascii")
            pins_before = pins.read_bytes(), unrelated.read_bytes(), cut.read_bytes()
            r = call(sys.executable, "-B", *readonly_pair, "--expect-capture-pins", unrelated)
            self.assertEqual((r.returncode, r.stdout), (2, b""))
            _, unsigned_lineage = self.checked(*readonly_pair)
            self.assertNotIn("capture_pins_matched", unsigned_lineage)

            from types import SimpleNamespace
            receiver = runpy.run_path(str(receiver_tool))["verify_both"]
            arguments = SimpleNamespace(
                bundle=cut, bundle_sha256=digest(cut.read_bytes()), expect_review_sha256=digest(raw),
                expect_capture_pins=unrelated,
                navigation_bin=nav, navigation_sha256=digest(nav.read_bytes()),
                admission_bin=adm, admission_sha256=digest(adm.read_bytes()),
                verify_existing_navigation=None, verify_existing_admission=None,
            )
            # Detect any native callback regardless of how its tool would fail.
            def forbidden(*_unused):
                self.fail("mismatched lineage reached a native runner")
            receiver.__globals__["verify_member"] = forbidden
            with self.assertRaisesRegex(ValueError, "capture pins did not verify"):
                receiver(arguments)
            self.assertEqual((pins.read_bytes(), unrelated.read_bytes(), cut.read_bytes()), pins_before)
            if compaction_phase == "checkpoint-synced":
                refused = folder / "must-not-publish"
                command = (cut_tool, base, "--capture-pins", pins,
                           "--legacy-journal", journal, "--legacy-compaction-intent", intent,
                           *native, *layout, "--publish", refused,
                           "--expect-review-sha256", digest(raw))
                failure = call(sys.executable, "-B", *command)
                self.assertEqual((failure.returncode, failure.stdout), (2, b""))
                self.assertFalse(refused.exists())
            if east:
                self.assertEqual((review["layout"], review["navigation"]["geometry"]),
                                 ("v0.4.126-east", "east"))
                checkpoint_before = retained if compaction_phase else base
                self.assertNotEqual(checkpoint_before.read_bytes(), tip.read_bytes())
                receiver = (SCRIPTS / "receive-neutral-world-cut.py", cut,
                            "--bundle-sha256", digest(cut.read_bytes()),
                            "--expect-review-sha256", digest(raw))
                nav_cut, adm_cut = folder / "native-navigation", folder / "native-admission"
                for component, program, output in (("navigation", nav, nav_cut), ("admission", adm, adm_cut)):
                    _, received = self.checked(
                        *receiver, "--component", component, "--native-bin", program,
                        "--native-sha256", digest(program.read_bytes()), "--publish", output,
                        "--expect-capture-pins", pins,
                    )
                    self.assertTrue(received["capture_pins_matched"])
                observed = call(nav, "status", nav_cut, check=True).stdout
                self.assertIn(b"closed\t0\t1\n", observed)
                self.assertIn(b"wait\tmarket-east\t1\t28800\t28800\n", observed)
                catalogue = json.loads(call(adm, "bundle-catalogue-json", adm_cut, check=True).stdout)
                active = {r["id"]: r["capacity"] for r in catalogue["places"]}
                self.assertEqual((active["market-east"], active["market"]), (1, 5700))
                if compaction_phase is None:
                    # An integrity pin can faithfully identify a bad bundle. Recompute
                    # both envelopes, but leave the valid typed bodies at the old instant.
                    original = cut.read_bytes()
                    hlen, nlen, alen = struct.unpack_from("<III", original, 8)
                    advance = runpy.run_path(str(cut_tool))
                    wrapper = json.loads(original[20:20+hlen])
                    wrapper["review"]["admission"]["origin_seconds"] += 1
                    wrapper["review_sha256"] = digest(advance["wire"](wrapper["review"]))
                    rebuilt = advance["wire"](wrapper)
                    bad = folder / "valid-bytes-wrong-origin.cut"
                    bad.write_bytes(original[:8] + struct.pack("<III", len(rebuilt), nlen, alen)
                                    + rebuilt + original[20+hlen:])
                    for component, program in (("navigation", nav), ("admission", adm)):
                        output = folder / f"must-not-receive-{component}"
                        reply = call(sys.executable, "-B", SCRIPTS / "receive-neutral-world-cut.py",
                                     bad, "--bundle-sha256", digest(bad.read_bytes()),
                                     "--expect-review-sha256", wrapper["review_sha256"],
                                     "--component", component, "--native-bin", program,
                                     "--native-sha256", digest(program.read_bytes()), "--publish", output)
                        self.assertEqual((reply.returncode, reply.stdout), (2, b""))
                        self.assertFalse(output.exists())
            overlay_tool = SCRIPTS / "extend-neutral-cut-rng.py"
            cut_args = (cut, "--cut-sha256", digest(cut.read_bytes()),
                        "--cut-review-sha256", digest(raw), "--scenario-sha256", digest(rng.read_bytes()))
            refused = call(sys.executable, "-B", overlay_tool, "check", tip,
                           "--source-sha256", digest(tip.read_bytes()), *cut_args)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            reviewed, planned = self.checked(overlay_tool, "check", *source, *cut_args)
            self.assertEqual(planned["seed_plan"]["projection"]["state"], archived["seed"])
            self.assertEqual(planned["seed_plan"]["projection"]["source"], audit["pins"])
            overlay = folder / "native-overlay"
            self.checked(overlay_tool, "publish", *source, *cut_args, "--scenario-bin", rng,
                         "--expect-overlay-plan-sha256", digest(reviewed), overlay)
            resumed = folder / "native-rng"
            self.checked(overlay_tool, "receive", overlay, "--overlay-sha256", digest(overlay.read_bytes()),
                         "--expect-overlay-plan-sha256", digest(reviewed), "--component", "rng-scenario",
                         "--scenario-bin", rng, resumed)
            advance = call(rng, "advance-guarded", resumed, "journal-overlay-first-draw", 100)
            self.assertEqual(advance.returncode, 0, advance.stderr)
            state = json.loads(call(rng, "status", resumed, check=True).stdout)
            self.assertEqual((state["tick"], state["rng_state"]), (1, archived["next"]))
            self.assertEqual({f: f.read_bytes() for f in frozen}, frozen)


if __name__ == "__main__":
    unittest.main()
