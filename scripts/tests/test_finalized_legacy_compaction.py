"""Use the pinned original writer to prove a finalized compaction lineage."""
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
NODE = shutil.which("node")
SCENARIO = os.environ.get("SIMUMONDE_NEUTRAL_SCENARIO_BIN")
BINS = [os.environ.get("SIMUMONDE_" + name) for name in
        ("HISTORICAL_NAVIGATION_BIN", "NEUTRAL_ADMISSION_MAP_BIN")]


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def call(*args, **kwargs):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, **kwargs)


@unittest.skipUnless(ARCHIVE and NODE and sys.platform.startswith("linux"),
                     "requires the pinned original writer on Linux")
class FinalizedLegacyCompaction(unittest.TestCase):
    def setUp(self):
        self.work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        extraction = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
        self.src = extraction["extract_reference"](Path(ARCHIVE).resolve(), self.work)
        self.make_captures()

    def make_captures(self, *, by_bytes=False, prefix=""):
        """Create two archived captures, one retaining the exact journal."""
        names = [f"{prefix}{stem}.json" for stem in ("prior", "final")]
        made = call(NODE, "--input-type=module", "-e", """
            import assert from 'node:assert/strict';
            import {World} from './src/core.mjs';
            import {openPersistence} from './outils/persistence.mjs';
            import {readFile} from 'node:fs/promises';
            import {lockSave} from './outils/save-lock.mjs';
            const [prior, final, kind] = process.argv.slice(1);
            const world = new World(12, 405);
            const useByteThreshold = kind === 'bytes';
            let firstBytes = 0, journalBytes = 0;
            for (const [file, threshold] of [[prior, 50], [final, 2]]) {
                world.setPlayer(1000,900);
                const isFinal = file === final;
                const countBound = useByteThreshold ? 50 : threshold;
                const byteBound = useByteThreshold && isFinal ? firstBytes + 1 : 32*1024*1024;
                if (useByteThreshold && isFinal) {
                    assert.ok(2 < countBound && firstBytes < byteBound && journalBytes >= byteBound);
                }
                const lease = await lockSave(file);
                try {
                    const disk = await openPersistence(file,{compactAfter:countBound,compactBytes:byteBound});
                    assert.equal((await disk.save(world.serialize())).mode,'checkpoint');
                    world.setPlayer(1040,940);
                    assert.equal((await disk.save(world.serialize())).mode,'delta');
                    const actualFirst = (await readFile(file+'.journal')).length;
                    if (isFinal) assert.equal(actualFirst, firstBytes);
                    else firstBytes = actualFirst;
                    world.setPlayer(1090,930);
                    assert.equal((await disk.save(world.serialize())).mode,isFinal?'compacted':'delta');
                    if (!isFinal) {
                        journalBytes = (await readFile(file+'.journal')).length;
                        assert.ok(journalBytes > firstBytes);
                    }
                } finally { await lease.close(); }
            }
            assert.equal(await readFile(final+'.journal','utf8'),'');
        """, *names, "bytes" if by_bytes else "count", cwd=self.src,
                    env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
        self.assertEqual((made.returncode, made.stderr), (0, b""))
        self.prior, self.journal, self.final, self.empty = (
            self.src / n for base in names for n in (base, base + ".journal")
        )
        self.final_pin = digest(self.final.read_bytes())
        self.prior_pins = self.work / f"{prefix}prior.pins"
        auditor = call(sys.executable, "-B", SCRIPTS / "audit-legacy-capture.py",
                       self.prior, "--legacy-journal", self.journal,
                       "--expect-materialized", self.final, "--emit-audit-pins")
        self.assertEqual((auditor.returncode, auditor.stderr), (0, b""))
        self.prior_pins.write_text(json.dumps(json.loads(auditor.stdout)["pins"]), encoding="ascii")

    def read(self, pin=None):
        return call(sys.executable, "-B", SCRIPTS / "review-finalized-legacy-compaction.py",
                    self.prior, "--predecessor-journal", self.journal,
                    "--predecessor-pins", self.prior_pins, self.final,
                    "--successor-journal", self.empty,
                    "--successor-sha256", pin or self.final_pin)

    def test_original_writer_finalized_compaction_reopens_from_exact_retained_lineage(self):
        files = [self.prior, self.journal, self.final, self.empty, self.prior_pins]
        before = {p: p.read_bytes() for p in files}
        result = self.read()
        self.assertEqual((result.returncode, result.stderr), (0, b""))
        accepted = json.loads(result.stdout)
        self.assertEqual(accepted["predecessor_records"], 2)
        self.assertEqual(accepted["remaining_records"], 0)
        self.assertEqual(accepted["source"]["sha256"]["materialized"], self.final_pin)
        self.assertEqual(accepted["successor_sha256"], self.final_pin)
        self.assertIs(accepted["published"], False)
        self.assertIs(accepted["world_state_migrated"], False)
        self.assertEqual({p: p.read_bytes() for p in files}, before)

    @unittest.skipUnless(SCENARIO, "requires the exact native neutral scenario executable")
    def test_finalized_compaction_preserves_archived_rng_continuation_across_reopen(self):
        verified = self.read()
        self.assertEqual((verified.returncode, verified.stderr), (0, b""))
        self.assertTrue(json.loads(verified.stdout)["same_materialized_bytes"])
        oracle = call(NODE, "--input-type=module", "-e", """
            import {World} from './src/core.mjs';
            import {readFile} from 'node:fs/promises';
            const save = JSON.parse(await readFile('final.json','utf8'));
            const world = World.deserialize(save);
            const states = [world.seed];
            for (let i=0; i<6; i++) {
                world.rand();
                states.push(world.seed);
            }
            process.stdout.write(JSON.stringify(states));
        """, cwd=self.src, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
        self.assertEqual((oracle.returncode, oracle.stderr), (0, b""))
        expected = json.loads(oracle.stdout)
        self.assertEqual(len(expected), 7)
        self.assertGreater(len(set(expected)), 1)
        cfg = call(sys.executable, "-B", SCRIPTS / "audit-legacy-capture.py",
                   self.final, "--legacy-journal", self.empty,
                   "--expect-materialized", self.final, "--emit-audit-pins")
        self.assertEqual((cfg.returncode, cfg.stderr), (0, b""))
        successor_pins = self.work / "compacted-rng.pins"
        successor_pins.write_text(json.dumps(json.loads(cfg.stdout)["pins"]), encoding="ascii")
        plan = self.work / "rng.plan"
        plan.write_bytes(b"draw 0 4294967295\n")
        binary = Path(SCENARIO).resolve()
        source_paths = (self.prior, self.journal, self.final, self.empty,
                        self.prior_pins, successor_pins, plan)
        before = {p: p.read_bytes() for p in source_paths}
        terminals = []
        reviewed_prior = None
        for label, base, journal, pins in [
                ("retained", self.prior, self.journal, self.prior_pins),
                ("compacted", self.final, self.empty, successor_pins)]:
            seed = (sys.executable, "-B", SCRIPTS / "seed-scenario-from-legacy-rng.py",
                    base, "--capture-pins", pins, "--journal", journal,
                    "--plan", plan, "--plan-sha256", digest(before[plan]), "--tick-ms", 25)
            prep = call(*seed)
            self.assertEqual((prep.returncode, prep.stderr), (0, b""))
            report = json.loads(prep.stdout)
            self.assertEqual(report["projection"]["state"], expected[0])
            self.assertEqual(report["projection"]["source"], json.loads(before[pins]))
            reviewed = digest(prep.stdout)
            checkpoint = self.work / f"{label}-rng.native"
            publish = (*seed, "--native", binary, "--native-sha256", digest(binary.read_bytes()),
                       "--destination", checkpoint, "--reviewed-seed-plan-sha256")
            if reviewed_prior is not None:
                refused = call(*publish, reviewed_prior)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertFalse(checkpoint.exists())
            staged = call(*publish, reviewed)
            self.assertEqual((staged.returncode, staged.stderr), (0, b""))
            for tick, state in enumerate(expected[1:], 1):
                advance = call(binary, "advance-guarded", checkpoint,
                               f"finalized-compaction-rng-{tick:02}", 25)
                self.assertEqual((advance.returncode, advance.stderr), (0, b""))
                reopen = call(binary, "status", checkpoint)
                self.assertEqual((reopen.returncode, reopen.stderr), (0, b""))
                observed = json.loads(reopen.stdout)
                self.assertEqual((observed["tick"], observed["rng_state"]), (tick, state))
            terminals.append(checkpoint.read_bytes())
            reviewed_prior = reviewed
        self.assertEqual(*terminals)
        self.assertEqual({p: p.read_bytes() for p in source_paths}, before)

    def test_different_successor_or_mismatched_pin_does_not_yield_a_compaction_receipt(self):
        wrong = self.read("0" * 64)
        self.assertEqual((wrong.returncode, wrong.stdout), (2, b""))
        prior = json.loads(self.final.read_bytes())
        prior["playerX"] += 1
        self.final.write_text(json.dumps(prior, separators=(",", ":")), encoding="utf-8")
        changed = self.final.read_bytes()
        result = self.read(digest(changed))
        self.assertEqual((result.returncode, result.stdout), (2, b""))
        self.assertEqual(self.final.read_bytes(), changed)

    def interrupted_rotation(self):
        made = call(NODE, "--input-type=module", "-e", """
            import assert from 'node:assert/strict';
            import {World} from './src/core.mjs';
            import {openPersistence} from './outils/persistence.mjs';
            import {lockSave} from './outils/save-lock.mjs';
            const world = new World(12, 405);
            const base = 'rotated.json';
            const lease = await lockSave(base);
            try {
                const disk = await openPersistence(base, {
                    compactAfter:2,
                    onPhase: phase => {
                        if (phase === 'journal-cleared') throw Error('rehearsal after rotation');
                    }
                });
                world.setPlayer(1000,900);
                assert.equal((await disk.save(world.serialize())).mode,'checkpoint');
                world.setPlayer(1040,940);
                assert.equal((await disk.save(world.serialize())).mode,'delta');
                world.setPlayer(1090,930);
                await assert.rejects(disk.save(world.serialize()), /rehearsal after rotation/);
            } finally { await lease.close(); }
        """, cwd=self.src, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
        self.assertEqual((made.returncode, made.stderr), (0, b""))
        return tuple(self.src / ("rotated.json" + suffix)
                     for suffix in ("", ".journal", ".compact", ".lock"))

    def rotation_review(self, case, *, intent=None, pin=None):
        base, journal, _, _ = case
        args = (sys.executable, "-B", SCRIPTS / "review-finalized-legacy-compaction.py",
                self.prior, "--predecessor-journal", self.journal,
                "--predecessor-pins", self.prior_pins, base,
                "--successor-journal", journal,
                "--successor-sha256", pin or self.final_pin)
        return call(*args, *(() if intent is None else ("--rotation-intent", intent)))

    def test_original_rotation_has_same_bytes_as_independent_legacy_reopen(self):
        case = self.interrupted_rotation()
        base, journal, intent, _ = case
        self.assertEqual(base.read_bytes(), self.final.read_bytes())
        self.assertEqual(journal.read_bytes(), b"")
        files = (*case, self.prior, self.journal, self.prior_pins)
        before = {p: p.read_bytes() for p in files}
        result = self.rotation_review(case, intent=intent)
        self.assertEqual((result.returncode, result.stderr), (0, b""))
        receipt = json.loads(result.stdout)
        self.assertEqual(receipt["rotation_intent_sha256"], digest(before[intent]))
        self.assertEqual(receipt["predecessor_records"], 2)
        self.assertIs(receipt["original_intent_removed"], False)
        self.assertIs(receipt["published"], False)
        self.assertIs(receipt["world_state_migrated"], False)
        oracle = self.src / "oracle.json"
        for item, suffix in zip(case[:3], ("", ".journal", ".compact")):
            shutil.copyfile(item, str(oracle) + suffix)
        recovered = call(NODE, "--input-type=module", "-e", """
            import {openPersistence} from './outils/persistence.mjs';
            import {lockSave} from './outils/save-lock.mjs';
            const lease = await lockSave('oracle.json');
            try {
                const disk = await openPersistence('oracle.json');
                process.stdout.write(JSON.stringify(disk.state));
            } finally { await lease.close(); }
        """, cwd=self.src, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
        self.assertEqual((recovered.returncode, recovered.stderr), (0, b""))
        self.assertEqual(digest(recovered.stdout), receipt["successor_sha256"])
        self.assertFalse(Path(str(oracle) + ".compact").exists())
        self.assertEqual({p: p.read_bytes() for p in files}, before)

    def test_rotation_refuses_unselected_busy_or_unproven_evidence(self):
        import fcntl

        case = self.interrupted_rotation()
        base, journal, intent, lock = case
        files = (*case, self.prior, self.journal, self.prior_pins)
        before = {p: p.read_bytes() for p in files}

        def refused(reply, expected):
            self.assertEqual((reply.returncode, reply.stdout), (2, b""))
            self.assertIn(expected, reply.stderr)

        refused(self.rotation_review(case), b"compaction intent pending")
        with lock.open("rb") as active_writer:
            fcntl.flock(active_writer.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
            refused(self.rotation_review(case, intent=intent), b"active writer")
        refused(self.rotation_review(case, intent=intent, pin="0" * 64), b"retained journal tip")
        substituted = self.src / "unrelated.compact"
        substituted.write_bytes(before[intent])
        refused(self.rotation_review(case, intent=substituted), b"exact sibling files")
        marker = json.loads(before[intent])
        marker["journal"] = "0" * 64
        intent.write_text(json.dumps(marker), encoding="utf-8")
        refused(self.rotation_review(case, intent=intent), b"retained full chain")
        intent.write_bytes(before[intent])
        journal.write_bytes(before[self.journal])
        refused(self.rotation_review(case, intent=intent), b"retained full chain")
        journal.write_bytes(before[journal])
        self.assertEqual((self.rotation_review(case, intent=intent).returncode,
                          base.read_bytes()), (0, before[base]))
        self.assertEqual({p: p.read_bytes() for p in files}, before)

    @unittest.skipUnless(SCENARIO and all(BINS), "requires all three pinned native runtimes")
    def test_exact_native_overlays_match_but_review_receipts_are_not_interchangeable(self):
        def checked(*args):
            result = call(sys.executable, "-B", *args)
            self.assertEqual((result.returncode, result.stderr), (0, b""))
            return result.stdout

        comparison = self.work / "compaction.receipt"
        receipt = self.read()
        self.assertEqual((receipt.returncode, receipt.stderr), (0, b""))
        comparison.write_bytes(receipt.stdout)
        final_pins = self.work / "compacted-three.pins"
        captured = checked(SCRIPTS / "audit-legacy-capture.py", self.final,
                           "--legacy-journal", self.empty,
                           "--expect-materialized", self.final, "--emit-audit-pins")
        final_pins.write_text(json.dumps(json.loads(captured)["pins"]), encoding="ascii")
        nav, adm, rng = (Path(p).resolve() for p in (*BINS, SCENARIO))
        owners = ("--navigation-bin", nav, "--navigation-sha256", digest(nav.read_bytes()),
                  "--admission-bin", adm, "--admission-sha256", digest(adm.read_bytes()))
        items, provenance = [], []
        for label, src, journal, pins in [("prior", self.prior, self.journal, self.prior_pins),
                                           ("final", self.final, self.empty, final_pins)]:
            source = (src, "--legacy-journal", journal, "--capture-pins", pins)
            cut_tool = (SCRIPTS / "review-neutral-world-cut.py", *source, *owners, "--ttl-seconds", 0)
            cut_plan = checked(*cut_tool)
            cut = self.work / f"{label}-pair.native"
            checked(*cut_tool, "--publish", cut, "--expect-review-sha256", digest(cut_plan))
            extend = SCRIPTS / "extend-neutral-cut-rng.py"
            opts = (*source, cut, "--cut-sha256", digest(cut.read_bytes()),
                    "--cut-review-sha256", digest(cut_plan), "--scenario-sha256", digest(rng.read_bytes()))
            plan = checked(extend, "check", *opts)
            dest = self.work / f"{label}-overlay.native"
            checked(extend, "publish", *opts, "--scenario-bin", rng,
                    "--expect-overlay-plan-sha256", digest(plan), dest)
            items.append((dest, digest(dest.read_bytes()), digest(plan)))
            provenance.append(json.loads(plan)["seed_plan"]["projection"]["source"])

        self.assertNotEqual(provenance[0], provenance[1])
        self.assertNotEqual(items[0][1], items[1][1])
        compare = (SCRIPTS / "compare-finalized-neutral-cuts.py", comparison)
        paths = (comparison, self.prior, self.journal, self.final, self.empty, self.prior_pins,
                 final_pins, items[0][0], items[1][0])
        frozen = {f: f.read_bytes() for f in paths}

        def opts(prior, final):
            return (prior[0], final[0], "--receipt-sha256", digest(frozen[comparison]),
                    "--predecessor-sha256", prior[1], "--predecessor-plan-sha256", prior[2],
                    "--successor-sha256", final[1], "--successor-plan-sha256", final[2])

        report = json.loads(checked(*compare, *opts(*items)))
        self.assertEqual(set(report["equal_members"]), {"navigation", "admission", "rng"})
        self.assertEqual(report["source_sha256"], self.final_pin)
        self.assertIs(report["checked_checkpoint_bytes_only"], True)
        self.assertIs(report["published"], False)
        self.assertIs(report["replayed"], False)
        self.assertIs(report["world_state_migrated"], False)
        overlay = runpy.run_path(str(SCRIPTS / "extend-neutral-cut-rng.py"))
        after, pair, rng_bytes = overlay["decode"](frozen[items[1][0]], *items[1][1:])
        edited = self.work / "different-repinned-rng.native"
        edited.write_bytes(overlay["bundle"](after, pair, rng_bytes[:-1] + bytes([rng_bytes[-1] ^ 1])))
        for args in (opts(items[1], items[0]),
                     opts(items[0], (edited, digest(edited.read_bytes()), items[1][2])),
                     opts(items[0], (items[1][0], items[1][1], items[0][2]))):
            denied = call(sys.executable, "-B", *compare, *args)
            self.assertEqual((denied.returncode, denied.stdout), (2, b""))
        self.assertEqual({f: f.read_bytes() for f in paths}, frozen)

    @unittest.skipUnless(all(BINS), "requires exact native navigation and admission executables")
    def test_archived_predecessor_and_compacted_successor_reopen_the_same_native_members(self):
        self.expect_equal_native_members()

    @unittest.skipUnless(all(BINS), "requires exact native navigation and admission executables")
    def test_archived_case_244_byte_threshold_recovers_equivalent_neutral_members(self):
        suite = call(NODE, "--test", "--test-reporter=tap", "--test-name-pattern",
                     "^byte threshold compacts before count threshold$",
                     "tests/save-lock.test.mjs", cwd=self.src)
        self.assertEqual((suite.returncode, suite.stderr), (0, b""))
        self.assertIn(b"ok 1 - byte threshold compacts before count threshold", suite.stdout)
        self.assertIn(b"# pass 1\n", suite.stdout)
        self.make_captures(by_bytes=True, prefix="byte-")
        checked = self.read()
        self.assertEqual((checked.returncode, checked.stderr), (0, b""))
        observed = json.loads(checked.stdout)
        self.assertEqual((observed["predecessor_records"], observed["remaining_records"]), (2, 0))
        self.assertTrue(observed["same_materialized_bytes"])
        self.assertFalse(observed["world_state_migrated"] or observed["published"])
        self.expect_equal_native_members()

    def expect_equal_native_members(self):
        successor_pins = self.work / "successor.pins"
        auditor = call(sys.executable, "-B", SCRIPTS / "audit-legacy-capture.py",
                       self.final, "--legacy-journal", self.empty,
                       "--expect-materialized", self.final, "--emit-audit-pins")
        self.assertEqual((auditor.returncode, auditor.stderr), (0, b""))
        successor_pins.write_text(json.dumps(json.loads(auditor.stdout)["pins"]), encoding="ascii")
        nav, adm = map(Path, BINS)
        project = (sys.executable, "-B", SCRIPTS / "review-neutral-world-cut.py")
        native = ("--navigation-bin", nav, "--navigation-sha256", digest(nav.read_bytes()),
                  "--admission-bin", adm, "--admission-sha256", digest(adm.read_bytes()),
                  "--ttl-seconds", 0)
        files = [self.prior, self.journal, self.final, self.empty, self.prior_pins, successor_pins]
        before = {p: p.read_bytes() for p in files}
        views = []
        for label, base, journal, pins in [
                ("prior", self.prior, self.journal, self.prior_pins),
                ("final", self.final, self.empty, successor_pins)]:
            args = (*project, base, "--capture-pins", pins, "--legacy-journal", journal, *native)
            reviewed = call(*args)
            self.assertEqual((reviewed.returncode, reviewed.stderr), (0, b""))
            report = json.loads(reviewed.stdout)
            self.assertEqual(report["source_sha256"], self.final_pin)
            self.assertIs(report["world_state_migrated"], False)
            cut = self.work / f"{label}.native"
            published = call(*args, "--publish", cut, "--expect-review-sha256", digest(reviewed.stdout))
            self.assertEqual((published.returncode, published.stderr), (0, b""))
            raw = cut.read_bytes()
            self.assertEqual(raw[:8], b"SMCUT001")
            header_size, nav_size, adm_size = struct.unpack_from("<III", raw, 8)
            header_end = 20 + header_size
            self.assertEqual(header_end + nav_size + adm_size, len(raw))
            views.append((report["navigation"]["source"], raw[header_end:header_end + nav_size],
                          raw[header_end + nav_size:]))
        self.assertNotEqual(views[0][0], views[1][0])
        self.assertEqual(views[0][1:], views[1][1:])
        self.assertEqual({p: p.read_bytes() for p in files}, before)
