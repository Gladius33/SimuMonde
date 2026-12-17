"""Offline materialized handoff to two typed native receivers."""
import json
import os
from pathlib import Path
import runpy
import shutil
import signal
import sys
import tempfile
import unittest

from scripts.tests import test_export_frozen_legacy_checkpoint as frozen

SCRIPTS = frozen.SCRIPTS
BINS = [os.environ.get("SIMUMONDE_" + name) for name in
        ("HISTORICAL_NAVIGATION_BIN", "NEUTRAL_ADMISSION_MAP_BIN")]


class FrozenNeutralManifest(unittest.TestCase):
    def test_exact_frozen_plan_rejects_replaced_bytes_without_native_runtime(self):
        tool = runpy.run_path(str(SCRIPTS / "review-frozen-neutral-cut.py"))
        fixture = runpy.run_path(str(SCRIPTS / "tests/test_migrate_pinned_legacy_navigation.py"))["fixture"]()
        raw = json.dumps(fixture).encode("ascii")
        wire = tool["CUT"]["wire"]
        with tempfile.TemporaryDirectory() as directory:
            snapshot = Path(directory) / "frozen.json"
            plan = Path(directory) / "plan.json"
            snapshot.write_bytes(raw)
            evidence = {
                "schema": "simumonde-legacy-journal-pins-v1", "evidence": "verified_frozen_pair",
                "records": 1, "sha256": {"base": "1" * 64, "journal": "2" * 64,
                                         "materialized": frozen.sha(raw)}
            }
            record = {"schema": "simumonde-frozen-legacy-checkpoint-export-v1",
                      "source": evidence, "bytes": len(raw), "snapshot_sha256": frozen.sha(raw),
                      "historical_only": True, "world_state_migrated": False, "published": False}
            plan.write_bytes(wire(record))
            approved = frozen.sha(plan.read_bytes())
            self.assertEqual(tool["approved_snapshot"](snapshot, plan, approved), (raw, frozen.sha(raw)))
            pins = Path(directory) / "independent.pins"
            pins.write_bytes(wire(evidence))
            self.assertEqual(tool["approved_snapshot"](snapshot, plan, approved, pins),
                             (raw, frozen.sha(raw)))
            substitute = evidence | {"sha256": evidence["sha256"] | {"journal": "3" * 64}}
            forged = record | {"source": substitute}
            plan.write_bytes(wire(forged))
            with self.assertRaises(ValueError):
                tool["approved_snapshot"](snapshot, plan, frozen.sha(plan.read_bytes()), pins)
            plan.write_bytes(wire(record))
            snapshot.write_bytes(raw + b" ")
            with self.assertRaises(ValueError):
                tool["approved_snapshot"](snapshot, plan, approved)
            snapshot.write_bytes(raw)
            record["published"] = True
            plan.write_bytes(wire(record))
            for pin in (approved, frozen.sha(plan.read_bytes())):
                with self.assertRaises(ValueError):
                    tool["approved_snapshot"](snapshot, plan, pin)
            self.assertEqual(snapshot.read_bytes(), raw)


@unittest.skipUnless(frozen.ARCHIVE and frozen.NODE and all(BINS) and sys.platform.startswith("linux"),
                     "requires the pinned historical backend and native Linux receivers")
class FrozenNeutralCut(unittest.TestCase):
    stop = staticmethod(frozen.FrozenCheckpointExport.stop)

    def checked(self, *args, **kwargs):
        result = frozen.call(*args, **kwargs)
        self.assertEqual((result.returncode, result.stderr), (0, b""))
        return result.stdout

    def python(self, *args):
        return self.checked(sys.executable, "-B", *args)

    def test_detached_historical_backend_cut_reopens_both_native_receivers(self):
        self.exercise_detached_receivers(installed=False)

    @unittest.skipUnless(os.environ.get("SIMUMONDE_NEUTRAL_SCENARIO_BIN"),
                         "the installed kit also carries the pinned scenario executable")
    def test_installed_kit_opens_detached_historical_cut_without_path_tools(self):
        self.exercise_detached_receivers(installed=True)

    @unittest.skipUnless(os.environ.get("SIMUMONDE_NEUTRAL_SCENARIO_BIN"),
                         "the independently pinned native RNG executable is required")
    def test_installed_frozen_approval_keeps_three_native_members_linked_without_source(self):
        self.exercise_detached_receivers(installed=True, carry_rng=True)

    def exercise_detached_receivers(self, installed, carry_rng=False):
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")}
        self.env = env
        work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        ref = frozen.ARCHIVED["extract_reference"](Path(frozen.ARCHIVE).resolve(), work)
        source = ref / "world.json"
        journal = ref / "world.json.journal"
        writer = frozen.FrozenCheckpointExport.writer(self, ref, source, True)
        frozen.FrozenCheckpointExport.stop(writer)
        self.assertEqual(writer.returncode, -signal.SIGKILL)
        # Native receivers must see exactly the archive reader's committed cut.
        oracle = self.checked(frozen.NODE, "--input-type=module", "-e", """
            import assert from 'node:assert/strict';
            import {openPersistence} from './outils/persistence.mjs';
            const p=await openPersistence(process.argv[1]);
            assert.equal(p.state.tickCount,3);
            process.stdout.write(JSON.stringify(p.state));
        """, source, cwd=ref, env=env)
        exact, pins, plan, snapshot = [work / name for name in
                                     ("exact.json", "pins.json", "plan.json", "detached.json")]
        exact.write_bytes(oracle)
        observed = self.python(SCRIPTS / "audit-legacy-capture.py", source,
                               "--legacy-journal", journal, "--expect-materialized", exact,
                               "--emit-audit-pins")
        pins.write_text(json.dumps(json.loads(observed)["pins"]), encoding="ascii")
        export = (SCRIPTS / "export-frozen-legacy-checkpoint.py", source,
                  "--journal", journal, "--capture-pins", pins)
        plan.write_bytes(self.python(*export))
        plan_sha = frozen.sha(plan.read_bytes())
        self.python(*export, "--expect-plan-sha256", plan_sha, "--destination", snapshot)
        self.assertEqual(snapshot.read_bytes(), oracle)
        # Remove the extracted historical program and source family, not the
        # user's archive, before invoking the two native receivers.
        expected_draws = None
        if carry_rng:
            expected_draws = json.loads(self.checked(frozen.NODE, "--input-type=module", "-e", """
                import fs from 'node:fs';
                import {World} from './src/core.mjs';
                const world = World.deserialize(JSON.parse(fs.readFileSync(process.argv[1])));
                const result = [];
                for (let i=0;i<4;i++){world.rand();result.push(world.seed);}
                process.stdout.write(JSON.stringify(result));
            """, exact, cwd=ref, env=env))
        shutil.rmtree(ref)
        exact.unlink()
        retained_pins = pins
        nav, adm = map(Path, BINS)
        recipient_scripts = SCRIPTS
        invoke = self.python
        if installed:
            import platform
            scenario = Path(os.environ["SIMUMONDE_NEUTRAL_SCENARIO_BIN"]).resolve()
            original = {"navigation": nav, "admission": adm, "scenario": scenario}
            pins = {role: frozen.sha(path.read_bytes()) for role, path in original.items()}
            target = f"{platform.machine()}-unknown-linux-gnu"
            kit = runpy.run_path(str(SCRIPTS / "package-native-neutral-successor.py"))
            package = kit["build"](target, original, pins)
            self.assertEqual(package, kit["build"](target, original, pins))
            inbox = work / "recipient"
            inbox.mkdir()
            archive, setup, destination = inbox / "kit.tar", inbox / "setup.py", inbox / "installed"
            archive.write_bytes(package)
            shutil.copyfile(SCRIPTS / "install-native-neutral-successor.py", setup)

            def standalone(*args):
                return self.checked(sys.executable, "-I", "-B", *args, cwd=inbox,
                                    env={"PATH": "", "PYTHONDONTWRITEBYTECODE": "1"})

            receipt = json.loads(standalone(setup, archive, "--target", target,
                                             "--sha256", frozen.sha(package), "--destination", destination))
            self.assertEqual(receipt["schema"], "simumonde-neutral-successor-kit-v4")
            self.assertTrue(receipt["installed"])
            recipient_scripts = destination / "scripts"
            nav = destination / "bin/simumonde-historical-navigation"
            adm = destination / "bin/simumonde-admission-map"
            scenario = destination / "bin/simumonde-scenario"
            self.assertEqual((frozen.sha(nav.read_bytes()), frozen.sha(adm.read_bytes())),
                             (pins["navigation"], pins["admission"]))
            invoke = standalone
        review = (recipient_scripts / "review-frozen-neutral-cut.py", snapshot,
                  "--export-plan", plan, "--expect-export-plan-sha256", plan_sha,
                  "--navigation-bin", nav, "--navigation-sha256", frozen.sha(nav.read_bytes()),
                  "--admission-bin", adm, "--admission-sha256", frozen.sha(adm.read_bytes()),
                  "--ttl-seconds", 30)
        raw = invoke(*review)
        approved = json.loads(raw)
        self.assertEqual((approved["source_sha256"], approved["approved_export_plan_sha256"]),
                         (frozen.sha(oracle), plan_sha))
        self.assertFalse(approved["journal_replayed"] or approved["published"]
                         or approved["world_state_migrated"])
        self.assertEqual(approved["native_review"]["navigation"]["ticks"], 3)
        self.assertEqual(approved["native_review"]["population"], 10)
        before = snapshot.read_bytes(), snapshot.stat().st_mtime_ns
        bundle = work / "neutral.cut"
        published = json.loads(invoke(*review, "--publish", bundle,
                                           "--expect-review-sha256", frozen.sha(raw)))
        self.assertEqual((published["approved_review_sha256"], published["bundle_sha256"]),
                         (frozen.sha(raw), frozen.sha(bundle.read_bytes())))
        for component, binary in (("navigation", nav), ("admission", adm)):
            recipient = work / f"{component}.checkpoint"
            receive = (recipient_scripts / "receive-neutral-world-cut.py", bundle, "--component", component,
                       "--bundle-sha256", published["bundle_sha256"],
                       "--expect-review-sha256", published["native_review_sha256"],
                       "--native-bin", binary, "--native-sha256", frozen.sha(binary.read_bytes()))
            invoke(*receive, "--publish", recipient)
            invoke(*receive, "--verify-existing", recipient)
        self.assertEqual((snapshot.read_bytes(), snapshot.stat().st_mtime_ns), before)
        wrong = frozen.call(sys.executable, "-B", *review, "--publish", work / "not-created.cut",
                            "--expect-review-sha256", published["native_review_sha256"])
        self.assertEqual((wrong.returncode, wrong.stdout), (2, b""))
        self.assertFalse((work / "not-created.cut").exists())
        reviewed = work / "approved-review.json"
        reviewed.write_bytes(raw)
        if carry_rng:
            self.link_frozen_rng(invoke, work, recipient_scripts, scenario, plan, plan_sha,
                                 snapshot, bundle, published, reviewed, expected_draws, nav, adm)
        snapshot.unlink()
        self.assertFalse(ref.exists() or exact.exists() or snapshot.exists())
        saved = bundle.read_bytes(), bundle.stat().st_mtime_ns
        verify = (recipient_scripts / "review-frozen-neutral-cut.py", "--verify-existing", bundle,
                  "--bundle-sha256", published["bundle_sha256"], "--approved-review", reviewed,
                  "--expect-review-sha256", frozen.sha(raw))
        exact = json.loads(invoke(*verify))
        self.assertTrue(exact["existing_bundle_verified"])
        self.assertFalse(exact["native_executed"] or exact["journal_replayed"] or exact["published"])
        self.assertEqual(exact["approved_export_plan_sha256"], plan_sha)
        self.assertNotIn("capture_pins_matched", exact)
        retained = (*verify, "--export-plan", plan, "--expect-capture-pins", retained_pins)
        strict = json.loads(invoke(*retained))
        self.assertEqual(strict, exact | {"capture_pins_matched": True})
        wrong_pins = work / "wrong-capture-pins.json"
        wrong_record = json.loads(retained_pins.read_bytes())
        wrong_record["sha256"]["journal"] = "0" * 64
        wrong_pins.write_text(json.dumps(wrong_record), encoding="ascii")
        wrong_plan = work / "wrong-export-plan.json"
        wrong_plan.write_bytes(plan.read_bytes() + b" ")
        for bad in (retained[:-1] + (wrong_pins,),
                    retained[:-3] + (wrong_plan,) + retained[-2:],
                    retained[:-2], (*verify, *retained[-2:])):
            refused = frozen.call(sys.executable, "-B", *bad)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
        self.assertEqual((bundle.read_bytes(), bundle.stat().st_mtime_ns), saved)
        plan.unlink()
        retained_pins.unlink()
        for invalid in (verify[:-1] + ("0" * 64,), verify[:4] + ("0" * 64,) + verify[5:]):
            result = frozen.call(sys.executable, "-B", *invalid)
            self.assertEqual((result.returncode, result.stdout), (2, b""))
        modified = json.loads(raw)
        modified["native_review_sha256"] = "0" * 64
        reviewed.write_bytes(runpy.run_path(str(SCRIPTS / "review-neutral-world-cut.py"))["wire"](modified))
        changed = frozen.call(sys.executable, "-B", *verify[:-1], frozen.sha(reviewed.read_bytes()))
        self.assertEqual((changed.returncode, changed.stdout), (2, b""))
        self.assertEqual((bundle.read_bytes(), bundle.stat().st_mtime_ns), saved)

    def link_frozen_rng(self, invoke, work, scripts, scenario, plan, plan_sha,
                        snapshot, bundle, published, reviewed, expected_draws, nav, adm):
        tool = scripts / "extend-neutral-cut-rng.py"
        scenario_pin = frozen.sha(scenario.read_bytes())
        approved = frozen.sha(reviewed.read_bytes())
        common = (snapshot, bundle, "--source-sha256", frozen.sha(snapshot.read_bytes()),
                  "--cut-sha256", published["bundle_sha256"],
                  "--cut-review-sha256", published["native_review_sha256"],
                  "--scenario-sha256", scenario_pin,
                  "--frozen-export-plan", plan, "--expect-frozen-export-plan-sha256", plan_sha,
                  "--frozen-review", reviewed, "--expect-frozen-review-sha256", approved)
        reviewed_overlay = invoke(tool, "check", *common)
        overlay_plan = frozen.sha(reviewed_overlay)
        details = json.loads(reviewed_overlay)
        self.assertEqual(details["frozen_source_approval"]["review_sha256"], approved)
        self.assertFalse(details["world_state_migrated"] or details["shared_live_state"])
        other = work / "wrong-review.json"
        forged = json.loads(reviewed.read_bytes())
        forged["approved_export_plan_sha256"] = "0" * 64
        wire = runpy.run_path(str(SCRIPTS / "review-neutral-world-cut.py"))["wire"]
        other.write_bytes(wire(forged))
        denied = frozen.call(sys.executable, "-B", tool, "check", *common[:-3],
                             other, "--expect-frozen-review-sha256", frozen.sha(other.read_bytes()))
        self.assertEqual((denied.returncode, denied.stdout), (2, b""))
        overlay = work / "continuation"
        receipt = json.loads(invoke(tool, "publish", *common, overlay, "--scenario-bin", scenario,
                                   "--expect-overlay-plan-sha256", overlay_plan))
        self.assertEqual(receipt["overlay_sha256"], frozen.sha(overlay.read_bytes()))

        # The source inputs are not needed by either receiver. Move them
        # away while preserving the original fixture for the pair test.
        parked = work / "parked"
        parked.mkdir()
        sources = (snapshot, plan, bundle, reviewed)
        for source in sources:
            source.rename(parked / source.name)
        try:
            receive = (tool, "receive", overlay, "--overlay-sha256", receipt["overlay_sha256"],
                       "--expect-overlay-plan-sha256", overlay_plan, "--component")
            copied, rng = work / "received-pair", work / "rng.checkpoint"
            invoke(*receive, "neutral-cut", copied)
            self.assertEqual(frozen.sha(copied.read_bytes()), published["bundle_sha256"])
            invoke(*receive, "rng-scenario", rng, "--scenario-bin", scenario)
            for name, existing in (("neutral-cut", copied), ("rng-scenario", rng)):
                before = existing.read_bytes(), existing.stat().st_mtime_ns
                check = json.loads(invoke(*receive, name, "--verify-existing", existing))
                self.assertEqual(check["component_sha256"], frozen.sha(before[0]))
                self.assertTrue(check["existing_output_matches"])
                self.assertFalse(check["native_executed"] or check["published"])
                self.assertEqual((existing.read_bytes(), existing.stat().st_mtime_ns), before)
            actual = []
            for i in range(len(expected_draws)):
                raw = self.checked(scenario, "advance-guarded", rng, f"approved-frozen-rng-draw-{i:02}", "100",
                                   env={"PATH": ""})
                actual.append(json.loads(raw)["result"]["state"]["rng_state"])
            self.assertEqual(actual, expected_draws)
            alias = work / "pair-alias"
            alias.symlink_to(copied)
            absent = work / "missing-member"
            for name, wrong in (("neutral-cut", alias), ("rng-scenario", copied),
                                ("rng-scenario", rng), ("rng-scenario", absent)):
                refused = frozen.call(sys.executable, "-B", *receive, name, "--verify-existing", wrong)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertFalse(absent.exists())
            next_step = (scripts / "continue-neutral-rng-cut.py", overlay, "--same-elapsed",
                         "--overlay-sha256", receipt["overlay_sha256"],
                         "--review-sha256", overlay_plan,
                         "--navigation-sha256", frozen.sha(nav.read_bytes()),
                         "--admission-sha256", frozen.sha(adm.read_bytes()))
            plan_bytes = invoke(*next_step)
            successor = work / "detached-successor"
            completed = json.loads(invoke(*next_step, "--destination", successor,
                "--navigation-bin", nav, "--admission-bin", adm, "--scenario-bin", scenario,
                "--expect-plan-sha256", frozen.sha(plan_bytes)))
            self.assertEqual(completed["successor_sha256"], frozen.sha(successor.read_bytes()))
            self.assertEqual((completed["generation"], completed["rng"]["state"]), (1, expected_draws[0]))
            raw = successor.read_bytes()
            stat = successor.stat()
            verify = (*next_step, "--verify-existing", "--parent", successor,
                      "--parent-sha256", completed["successor_sha256"])
            inspection = json.loads(invoke(*verify, "--expect-generation", "1"))
            self.assertEqual(inspection["generation"], 1)
            self.assertEqual(inspection["successor_sha256"], completed["successor_sha256"])
            self.assertEqual(set(inspection["members"]), {"navigation", "admission", "rng-scenario"})
            self.assertFalse(inspection["published"] or inspection["replayed"]
                             or inspection["verified_against_genesis"])
            for flags in (("--expect-generation", "2"),
                          ("--expect-generation", "1", "--scenario-bin", scenario)):
                refused = frozen.call(sys.executable, "-I", "-B", *verify, *flags,
                                     env={"PATH": "", "PYTHONDONTWRITEBYTECODE": "1"})
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertEqual(successor.read_bytes(), raw)
            self.assertEqual(successor.stat().st_mtime_ns, stat.st_mtime_ns)
            for role in ("navigation", "admission"):
                self.assertIn("from_tick", completed[role])
                self.assertIn("to_tick", completed[role])
            self.assertFalse(completed["world_state_migrated"] or completed["shared_live_state"])
            self.assertEqual(frozen.sha(overlay.read_bytes()), receipt["overlay_sha256"])
        finally:
            for source in sources:
                (parked / source.name).rename(source)
