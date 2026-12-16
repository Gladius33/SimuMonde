"""Archived East geometry, with no imported accounting or domain logic."""
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tarfile
import tempfile
from types import SimpleNamespace
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
ARCHIVE = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
BINS = [os.environ.get("SIMUMONDE_" + name) for name in
        ("HISTORICAL_NAVIGATION_BIN", "NEUTRAL_ADMISSION_MAP_BIN", "NEUTRAL_SCENARIO_BIN")]
NODE = shutil.which("node")


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def pin(path):
    return digest(path.read_bytes())


def call(*args, **kwargs):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, **kwargs)


@unittest.skipUnless(sys.platform.startswith("linux") and ARCHIVE and NODE and all(BINS),
                     "archived producer and three real Linux executables required")
class NeutralEastCut(unittest.TestCase):
    def checked(self, *args):
        r = call(sys.executable, "-B", *args)
        self.assertEqual((r.returncode, r.stderr), (0, b""))
        return r.stdout, json.loads(r.stdout)

    def test_exact_archived_east_geometry_reopens_three_independent_neutral_members(self):
        self.check_archived_east(paused=False)

    def test_paused_east_genesis_resumes_once_and_receiver_replays_the_three_exact_members(self):
        self.check_archived_east(paused=True)

    def test_joint_base_cut_reopens_the_same_frozen_capacity_in_each_member(self):
        arc = Path(ARCHIVE).resolve()
        nav, adm, _ = [Path(p).resolve() for p in BINS]
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {World} from './src/core.mjs';
                const world = new World(4,79);
                world.setBuildingCapacity('market',3);
                world.setBuildingCapacity('clinic',2);
                world.setCentralSuspended(true);
                assert.equal(world.capacityOverrides.get('market'), 3);
                assert.equal(world.effectiveCapacityOverride('market'), 0);
                assert.equal(world.effectiveCapacityOverride('clinic'), 2);
                process.stdout.write(JSON.stringify(world.serialize()));
            """, cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            source = folder / "base.json"
            source.write_bytes(made.stdout)
            cut = folder / "base.cut"
            freeze = "--freeze-effective-capacity"
            review = (SCRIPTS / "review-neutral-world-cut.py", source,
                      "--navigation-bin", nav, "--navigation-sha256", pin(nav),
                      "--admission-bin", adm, "--admission-sha256", pin(adm), "--ttl-seconds", 30)

            def refused(*args):
                result = call(sys.executable, "-B", *args)
                self.assertEqual((result.returncode, result.stdout), (2, b""))

            original_pin = ("--source-sha256", pin(source))
            refused(*review, *original_pin)
            refused(*review, *original_pin, freeze, "--known-layout", "v0.4.126-east")
            report, state = self.checked(*review, *original_pin, freeze)
            self.assertEqual(state["frozen_effective_capacity"], {"market": 0})
            self.assertFalse(state["world_state_migrated"] or state["shared_live_state"])
            output = ("--publish", cut, "--expect-review-sha256", digest(report))
            refused(*review, *original_pin, *output)
            self.assertFalse(cut.exists())
            self.checked(*review, *original_pin, freeze, *output)
            bundle = cut.read_bytes()
            for component, program in (("navigation", nav), ("admission", adm)):
                member = folder / component
                self.checked(SCRIPTS / "receive-neutral-world-cut.py", cut, "--bundle-sha256", pin(cut),
                             "--expect-review-sha256", digest(report), "--component", component,
                             "--native-bin", program, "--native-sha256", pin(program), "--publish", member)
                before = member.read_bytes()
                if component == "navigation":
                    rows = call(nav, "status", member, check=True).stdout.splitlines()
                    self.assertIn(b"limit\tmarket\t0", rows)
                    self.assertIn(b"limit\tclinic\t2", rows)
                else:
                    rows = call(adm, "bundle-catalogue", member, check=True).stdout.splitlines()
                    limits = {row.split(b"\t")[1]: row.split(b"\t")[-1] for row in rows
                              if row.startswith(b"place\t")}
                    self.assertEqual((limits[b"market"], limits[b"clinic"]), (b"0", b"2"))
                self.assertEqual(member.read_bytes(), before)
            self.assertEqual(source.read_bytes(), made.stdout)
            source.write_bytes(made.stdout + b"\n")
            other = folder / "other.cut"
            refused(*review, "--source-sha256", pin(source), freeze,
                    "--publish", other, "--expect-review-sha256", digest(report))
            self.assertFalse(other.exists())
            self.assertEqual(cut.read_bytes(), bundle)

    def test_archived_case_52_malformed_resident_columns_cannot_enter_either_projection(self):
        arc = Path(ARCHIVE).resolve()
        nav, adm, _ = [Path(p).resolve() for p in BINS]
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {World} from './src/core.mjs';
                const world = new World(20);
                const clean = world.serialize();
                assert.deepEqual(World.deserialize(clean).serialize(), clean);
                const malformed = world.serialize();
                malformed.arrays.health = [];
                assert.throws(() => World.deserialize(malformed));
                const overflow = world.serialize();
                overflow.arrays.social[0] = '__VALUE__';
                const raw = JSON.stringify(overflow).replace('"__VALUE__"', '1e309');
                assert.throws(() => World.deserialize(JSON.parse(raw)));
                process.stdout.write([JSON.stringify(clean), JSON.stringify(malformed), raw].join('\\n'));
            """, cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            source = folder / "source.json"
            clean, malformed, overflowing = made.stdout.splitlines()
            program = SCRIPTS / "review-neutral-world-cut.py"
            native = ("--navigation-bin", nav, "--navigation-sha256", pin(nav), "--admission-bin", adm,
                      "--admission-sha256", pin(adm), "--ttl-seconds", 30)
            source.write_bytes(clean)
            selected = (program, source, "--source-sha256", pin(source))
            portable, _ = self.checked(*selected, "--verify-source-only")
            args = (*selected, *native, "--expect-source-review-sha256", digest(portable))
            wanted, _ = self.checked(*args)
            # Adding the portable binding does not change the native review wire.
            self.assertEqual(wanted, self.checked(*selected, *native)[0])
            dest = folder / "native.cut"
            self.checked(*args, "--publish", dest, "--expect-review-sha256", digest(wanted))
            sealed = dest.read_bytes()
            for component, executable in (("navigation", nav), ("admission", adm)):
                member = folder / ("copy-" + component)
                self.checked(SCRIPTS / "receive-neutral-world-cut.py", dest, "--bundle-sha256", pin(dest),
                             "--expect-review-sha256", digest(wanted), "--component", component,
                             "--native-bin", executable, "--native-sha256", pin(executable), "--publish", member)
                self.assertGreater(member.stat().st_size, 0)
            for body in (malformed, overflowing):
                source.write_bytes(body)
                pin_args = (program, source, "--source-sha256", pin(source))
                for flags in (("--verify-source-only",), native):
                    refused = call(sys.executable, "-B", *pin_args, *flags)
                    self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                    self.assertEqual(refused.stderr, b"joint neutral cut refused\n")
                other = folder / "refused.cut"
                refused = call(sys.executable, "-B", *pin_args, *native,
                               "--publish", other, "--expect-review-sha256", digest(wanted))
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertFalse(other.exists())
                self.assertEqual((source.read_bytes(), dest.read_bytes()), (body, sealed))
            source.write_bytes(clean + b" ")
            changed = (program, source, "--source-sha256", pin(source))
            refused = call(sys.executable, "-B", *changed, *native,
                           "--expect-source-review-sha256", digest(portable))
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))

    def test_explicit_base_clinic_capacity_reopens_and_continues_while_market_is_unchanged(self):
        arc = Path(ARCHIVE).resolve()
        nav, adm, _ = [Path(p).resolve() for p in BINS]
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import {World} from './src/core.mjs';
                const world = new World(4,79);
                world.setBuildingCapacity('market',3);
                world.setBuildingCapacity('clinic',2);
                process.stdout.write(JSON.stringify(world.serialize()));
            """, cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            source = folder / "base.json"
            source.write_bytes(made.stdout)
            cut = folder / "base.cut"
            binaries = ("--navigation-bin", nav, "--admission-bin", adm)
            pins = ("--navigation-sha256", pin(nav), "--admission-sha256", pin(adm))
            review = (SCRIPTS / "review-neutral-world-cut.py", source,
                      "--source-sha256", pin(source), *binaries, *pins, "--ttl-seconds", 30)
            report, state = self.checked(*review)
            self.assertNotIn("layout", state)
            self.checked(*review, "--publish", cut, "--expect-review-sha256", digest(report))
            saved = cut.read_bytes()
            base = (SCRIPTS / "fork-neutral-world-capacity.py", cut, "--parent-sha256", pin(cut),
                    "--review-sha256", digest(report), *pins, "--previous-capacity", 2, "--capacity", 1)
            for selection in ((), ("--geometry", "east", "--venue", "clinic"),
                              ("--geometry", "base", "--venue", "market-east")):
                refused = call(sys.executable, "-B", *base, *selection)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            args = (*base, "--geometry", "base", "--venue", "clinic")
            planned, plan = self.checked(*args)
            self.assertEqual(plan["schema"], "simumonde-neutral-capacity-plan-v2")
            self.assertEqual(plan["change"], {"venue": "clinic", "previous_capacity": 2, "capacity": 1})
            fork = folder / "clinic.fork"
            _, committed = self.checked(*args, *binaries, "--expect-plan-sha256", digest(planned),
                                        "--publish", fork)
            self.assertEqual(committed["schema"], "simumonde-neutral-capacity-fork-v2")
            self.assertEqual(committed["receipt"], {"navigation_tick": 0, "admission_tick": 0,
                                                    "admission_revision": 1})
            prior = ("--successor", fork, "--successor-sha256", pin(fork))
            for component in ("navigation", "admission"):
                part = folder / component
                _, received = self.checked(*args, *prior, *binaries, "--receive-component", component,
                                           "--expect-plan-sha256", digest(planned), "--publish", part)
                self.assertEqual(received["member_sha256"], pin(part))
                if component == "navigation":
                    rows = call(nav, "status", part, check=True).stdout.splitlines()
                    self.assertIn(b"limit\tmarket\t3", rows)
                    self.assertIn(b"limit\tclinic\t1", rows)
                else:
                    catalog = json.loads(call(adm, "bundle-catalogue-json", part, check=True).stdout)
                    limits = {entry["id"]: entry["capacity"] for entry in catalog["places"]}
                    self.assertEqual((limits["market"], limits["clinic"]), (3, 1))
            advancement = (*args, *prior, "--advance-after-capacity")
            preview, step = self.checked(*advancement)
            self.assertNotIn("regional_layout", step)
            _, advanced = self.checked(*advancement, *binaries, "--expect-plan-sha256", digest(preview),
                                       "--publish", folder / "clinic.advanced")
            self.assertEqual(advanced["capacity_fork_parent_sha256"], pin(fork))
            self.assertEqual(advanced["generation"], 1)
            self.assertEqual((source.read_bytes(), cut.read_bytes()), (made.stdout, saved))

    def test_explicit_mirrored_east_capacity_fork_reopens_both_members_without_clock_drift(self):
        self.exercise_mirrored_east_capacity(installed=False)

    def test_installed_capacity_kit_applies_and_recovers_both_venues_without_archive_tools(self):
        self.exercise_mirrored_east_capacity(installed=True)

    def exercise_mirrored_east_capacity(self, *, installed):
        arc = Path(ARCHIVE).resolve()
        nav, adm, scenario = [Path(p).resolve() for p in BINS]
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {World} from './src/core.mjs';
                const world = new World(4,79);
                assert.ok(world.activateEastMarket(20));
                world.setBuildingCapacity('market',3);
                world.setBuildingCapacity('market-east',2);
                process.stdout.write(JSON.stringify(world.serialize()));
            """, cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            source = folder / "east.json"
            source.write_bytes(made.stdout)
            cut = folder / "east.cut"
            successor = folder / "east.capacity"
            pins = ("--navigation-sha256", pin(nav), "--admission-sha256", pin(adm))
            binaries = ("--navigation-bin", nav, "--admission-bin", adm)
            review = (SCRIPTS / "review-neutral-world-cut.py", source, "--source-sha256", pin(source),
                      "--known-layout", "v0.4.126-east", *pins, *binaries, "--ttl-seconds", 30)
            report, _ = self.checked(*review)
            self.checked(*review, "--publish", cut, "--expect-review-sha256", digest(report))
            saved = (source.read_bytes(), cut.read_bytes())
            program = SCRIPTS / "fork-neutral-world-capacity.py"
            if installed:
                import platform
                inbox = folder / "recipient"
                inbox.mkdir()
                kit, replica, installer = (inbox / name for name in ("kit.tar", "replica.tar", "setup.py"))
                target = f"{platform.machine()}-unknown-linux-gnu"
                package = SCRIPTS / "package-native-neutral-successor.py"
                pack = (package, "--capacity-fork", "--target", target, *binaries, *pins,
                        "--scenario-bin", scenario, "--scenario-sha256", pin(scenario))
                _, packaged = self.checked(*pack, "--out", kit, "--recipient-installer", installer)
                self.checked(*pack, "--out", replica)
                self.assertEqual(kit.read_bytes(), replica.read_bytes())
                self.assertEqual(packaged["sha256"], pin(kit))
                self.assertFalse(packaged["contains_reference_data"])
                self.assertEqual(packaged["installer_sha256"], pin(installer))
                layouts = runpy.run_path(str(SCRIPTS / "install-native-neutral-successor.py"))["KIT_LAYOUTS"]
                with tarfile.open(kit, mode="r") as contents:
                    self.assertEqual(set(contents.getnames()), set(layouts[5]) | {"SHA256SUMS"})
                destination = inbox / "kit"
                fresh = call(sys.executable, "-I", "-B", installer, kit, "--sha256", pin(kit),
                             "--target", target, "--destination", destination, cwd=inbox,
                             env={"PATH": "", "PYTHONDONTWRITEBYTECODE": "1"})
                self.assertEqual((fresh.returncode, fresh.stderr), (0, b""))
                installed_receipt = json.loads(fresh.stdout)
                self.assertEqual(installed_receipt["schema"], "simumonde-neutral-successor-kit-v5")
                self.assertTrue(installed_receipt["installed"])
                nav, adm = (destination / "bin" / name for name in
                            ("simumonde-historical-navigation", "simumonde-admission-map"))
                self.assertEqual((pin(nav), pin(adm)),
                                 (installed_receipt["operators"]["navigation"],
                                  installed_receipt["operators"]["admission"]))
                binaries = ("--navigation-bin", nav, "--admission-bin", adm)
                program = destination / "scripts/fork-neutral-world-capacity.py"
                shutil.rmtree(ref)
                self.assertFalse(ref.exists())

            def invoke(*args):
                if installed:
                    return call(sys.executable, "-I", "-B", *args, cwd=inbox,
                                env={"PATH": "", "PYTHONDONTWRITEBYTECODE": "1"})
                return call(sys.executable, "-B", *args)

            def checked(*args):
                result = invoke(*args)
                self.assertEqual((result.returncode, result.stderr), (0, b""))
                return result.stdout, json.loads(result.stdout)

            common = (program, cut, "--parent-sha256", pin(cut), "--review-sha256", digest(report),
                      *pins, "--capacity", 0)
            wrong = common + ("--previous-capacity", 3)
            wrong_plan, _ = checked(*wrong)
            arguments = common + ("--previous-capacity", 2)
            plan, planned = checked(*arguments)
            self.assertFalse(planned["advances_time"] or planned["world_state_migrated"])
            self.assertEqual(planned["change"], {"venue": "market-east", "previous_capacity": 2, "capacity": 0})
            for attempt, approved in ((wrong, digest(wrong_plan)), (arguments, "0" * 64)):
                refused = invoke(*attempt, *binaries, "--publish", successor,
                               "--expect-plan-sha256", approved)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertFalse(successor.exists())
                self.assertEqual((source.read_bytes(), cut.read_bytes()), saved)
            commit = (*arguments, *binaries, "--expect-plan-sha256", digest(plan))
            _, published = checked(*commit, "--publish", successor)
            self.assertEqual(published["receipt"], {"navigation_tick": 0, "admission_tick": 0,
                                                    "admission_revision": 1})
            self.assertEqual(published["successor_sha256"], pin(successor))
            original_successor = successor.read_bytes()
            advance = (*arguments, "--advance-after-capacity", "--successor", successor,
                       "--successor-sha256", pin(successor))
            step_plan, preview = checked(*advance)
            self.assertEqual(preview["parent_sha256"], pin(successor))
            self.assertEqual(preview["members"], published["members"])
            self.assertFalse(preview["shared_live_state"])
            stepped = folder / "east-policy-advanced.cut"
            wrong_step = invoke(*advance, *binaries, "--expect-plan-sha256", digest(plan),
                                "--publish", stepped)
            self.assertEqual((wrong_step.returncode, wrong_step.stdout), (2, b""))
            self.assertFalse(stepped.exists())
            _, first_step = checked(*advance, *binaries, "--expect-plan-sha256", digest(step_plan),
                                    "--publish", stepped)
            self.assertEqual((first_step["generation"], first_step["capacity_fork_parent_sha256"]),
                             (1, pin(successor)))
            observed = first_step["independent_step_receipts"]
            self.assertEqual((observed["navigation"]["from_tick"], observed["navigation"]["to_tick"]),
                             (0, 1))
            self.assertEqual(observed["admission"],
                             {"from_tick": 0, "to_tick": 1, "from_revision": 1, "to_revision": 2})
            ordinary = program.with_name("continue-neutral-world-cut.py")
            _, ordinary_state = checked(ordinary, "--inspect-existing", stepped,
                                        "--successor-sha256", pin(stepped),
                                        "--original-review-sha256", digest(report), *pins)
            self.assertEqual(ordinary_state["parent_sha256"], pin(successor))
            self.assertEqual(ordinary_state["members"], first_step["members"])
            following = (ordinary, stepped, "--parent-sha256", pin(stepped),
                         "--original-review-sha256", digest(report), *pins)
            following_plan, preview = checked(*following)
            self.assertEqual(preview["generation"], 2)
            step_two = folder / "east-policy-next.cut"
            _, second_step = checked(*following, *binaries, "--expect-plan-sha256",
                                     digest(following_plan), "--publish", step_two)
            self.assertEqual(second_step["independent_step_receipts"]["admission"],
                             {"from_tick": 1, "to_tick": 2, "from_revision": 2, "to_revision": 3})
            if not installed:
                received = folder / "normal-successor-admission"
                _, saved_member = checked(SCRIPTS / "receive-neutral-successor-member.py", step_two,
                                          "--successor-sha256", pin(step_two),
                                          "--original-review-sha256", digest(report), *pins,
                                          "--native-bin", adm, "--component", "admission",
                                          "--publish", received)
                self.assertTrue(saved_member["typed_readback_verified"])
                resumed = call(adm, "bundle-catalogue-json", received)
                self.assertEqual((resumed.returncode, resumed.stderr), (0, b""))
                rows = {r["id"]: r["capacity"] for r in json.loads(resumed.stdout)["places"]}
                self.assertEqual((rows["market"], rows["market-east"]), (3, 0))

            copy = folder / "east-repeat.capacity"
            checked(*commit, "--publish", copy)
            self.assertEqual(copy.read_bytes(), original_successor)
            bad = folder / "corrupt.capacity"
            changed = bytearray(original_successor)
            changed[-1] ^= 1
            bad.write_bytes(changed)
            nav_member, adm_member = folder / "native-navigation", folder / "native-admission"
            failed = invoke(*commit, "--successor", bad,
                          "--successor-sha256", pin(bad), "--receive-component", "navigation",
                          "--publish", nav_member)
            self.assertEqual((failed.returncode, failed.stdout), (2, b""))
            self.assertFalse(nav_member.exists())
            # A caller who repins the wrapper still cannot substitute a mistyped
            # counter for a native receipt with the same Python numeric value.
            encoding = runpy.run_path(str(program))
            before, evidence = encoding["unpack"](original_successor, planned)
            mistyped = folder / "mistyped.capacity"
            mistyped.write_bytes(encoding["envelope"](planned, before, evidence | {"navigation_tick": False}))
            refused = invoke(*commit, "--successor", mistyped,
                           "--successor-sha256", pin(mistyped), "--receive-component", "navigation",
                           "--publish", nav_member)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertFalse(nav_member.exists())
            for kind, path in (("navigation", nav_member), ("admission", adm_member)):
                _, receipt = checked(*commit, "--successor", successor, "--successor-sha256", pin(successor),
                                          "--receive-component", kind, "--publish", path)
                self.assertEqual(receipt["member_sha256"], pin(path))
            nav_report = call(nav, "admission-report", "east", nav_member, 0)
            self.assertEqual((nav_report.returncode, nav_report.stderr), (0, b""))
            self.assertIn(b"frontier\t0\t28800\t0\n", nav_report.stdout)
            nav_limits = {row[1]: int(row[3]) for row in
                          (line.split("\t") for line in nav_report.stdout.decode().splitlines()[2:])}
            self.assertEqual((nav_limits["market"], nav_limits["market-east"]), (3, 0))
            later_nav = call(nav, "advance", nav_member, "after-east-policy-nav", 100)
            self.assertEqual((later_nav.returncode, later_nav.stderr), (0, b""))
            self.assertTrue(later_nav.stdout.startswith(b"receipt\tapplied\t1\t1\n"))
            self.assertIn(b"limit\tmarket\t3\n", later_nav.stdout)
            self.assertIn(b"limit\tmarket-east\t0\n", later_nav.stdout)
            later_admission = folder / "later-admission"
            progressed = call(adm, "bundle-fork-advance", adm_member, later_admission,
                              "after-east-policy-adm", 1, 1000, "running")
            self.assertEqual((progressed.returncode, progressed.stderr), (0, b""))
            self.assertEqual(json.loads(progressed.stdout)["receipt_ticks"], 1)
            catalogue = call(adm, "bundle-catalogue-json", later_admission)
            self.assertEqual((catalogue.returncode, catalogue.stderr), (0, b""))
            limits = {row["id"]: row["capacity"] for row in json.loads(catalogue.stdout)["places"]}
            self.assertEqual((limits["market"], limits["market-east"]), (3, 0))
            self.assertEqual((source.read_bytes(), cut.read_bytes(), successor.read_bytes()),
                             saved + (original_successor,))

    def test_joint_east_suspension_survives_a_native_successor_without_closing_centre(self):
        arc = Path(ARCHIVE).resolve()
        nav, adm, _ = [Path(p).resolve() for p in BINS]
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {World} from './src/core.mjs';
                const world = new World(4,79);
                assert.ok(world.activateEastMarket(20));
                world.setBuildingCapacity('market',3);
                world.setBuildingCapacity('market-east',2);
                world.setEastSuspended(true);
                assert.equal(world.capacityOverrides.get('market-east'), 2);
                assert.equal(world.effectiveCapacityOverride('market-east'), 0);
                assert.equal(world.effectiveCapacityOverride('market'), 3);
                process.stdout.write(JSON.stringify(world.serialize()));
            """, cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            source = folder / "east.json"
            source.write_bytes(made.stdout)
            cut = folder / "east.cut"
            operators = {"navigation": pin(nav), "admission": pin(adm)}
            pins = ("--navigation-sha256", operators["navigation"], "--admission-sha256", operators["admission"])
            binaries = ("--navigation-bin", nav, "--admission-bin", adm)
            review = (SCRIPTS / "review-neutral-world-cut.py", source,
                      "--source-sha256", pin(source), *pins, *binaries, "--ttl-seconds", 30)
            freeze = "--freeze-effective-capacity"
            east = ("--known-layout", "v0.4.126-east")
            for invalid in (review + east, review + (freeze,)):
                r = call(sys.executable, "-B", *invalid)
                self.assertEqual((r.returncode, r.stdout), (2, b""))
            report, state = self.checked(*review, *east, freeze)
            self.assertEqual(state["frozen_effective_capacity"], {"market-east": 0})
            self.checked(*review, *east, freeze, "--publish", cut, "--expect-review-sha256", digest(report))
            original = cut.read_bytes()
            for component, program in (("navigation", nav), ("admission", adm)):
                self.checked(SCRIPTS / "receive-neutral-world-cut.py", cut, "--bundle-sha256", pin(cut),
                             "--expect-review-sha256", digest(report), "--component", component,
                             "--native-bin", program, "--native-sha256", operators[component])
            command = SCRIPTS / "continue-neutral-world-cut.py"
            advance = (command, cut, "--parent-sha256", pin(cut),
                       "--original-review-sha256", digest(report), *pins, "--same-elapsed")
            intent, _ = self.checked(*advance)
            successor = folder / "successor"
            _, done = self.checked(*advance, *binaries, "--publish", successor,
                                   "--expect-plan-sha256", digest(intent))
            self.assertEqual((done["generation"], done["successor_sha256"]), (1, pin(successor)))
            step = runpy.run_path(str(command))
            actual_plan, bodies, receipts = step["decode_successor"](
                successor.read_bytes(), digest(report), operators)
            nav_member, adm_member = folder / "advanced.nav", folder / "advanced.adm"
            receiver = (SCRIPTS / "receive-neutral-successor-member.py", successor,
                        "--successor-sha256", pin(successor),
                        "--original-review-sha256", digest(report), *pins)
            saved_successor = successor.read_bytes()
            for component, program, output in (
                    ("navigation", nav, nav_member), ("admission", adm, adm_member)):
                get = (*receiver, "--component", component, "--native-bin", program)
                _, received = self.checked(*get, "--publish", output)
                self.assertEqual(received["generation"], 1)
                self.assertEqual(received["parent_sha256"], pin(cut))
                self.assertTrue(received["typed_readback_verified"])
                self.assertFalse(received["replayed"] or received["world_state_migrated"])
                self.assertEqual(output.read_bytes(), bodies[component])
                stamp = output.stat().st_mtime_ns
                _, checked = self.checked(*get, "--verify-existing", output)
                self.assertFalse(checked["published"])
                self.assertTrue(checked["existing_component_verified"])
                self.assertEqual(output.stat().st_mtime_ns, stamp)
            # A correct new file pin does not make an invented step key
            # match the receipts retained by the two actual native writers.
            repinned = folder / "repinned-successor"
            forged_plan = dict(actual_plan, parent_sha256="7" * 64)
            repinned.write_bytes(step["encode"](forged_plan, bodies, receipts))
            false_pair = (receiver[0], repinned, "--successor-sha256", pin(repinned),
                          *receiver[4:])
            for component, program, output in (
                    ("navigation", nav, nav_member), ("admission", adm, adm_member)):
                get = (*receiver, "--component", component, "--native-bin", program)
                before = output.read_bytes(), output.stat().st_mtime_ns
                busy = call(sys.executable, "-B", *get, "--publish", output)
                self.assertEqual((busy.returncode, busy.stdout), (2, b""))
                absent = folder / "never-created"
                denied = call(sys.executable, "-B", *false_pair, "--component", component,
                              "--native-bin", program, "--publish", absent)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertFalse(absent.exists())
                self.assertEqual((output.read_bytes(), output.stat().st_mtime_ns), before)
            self.assertEqual(successor.read_bytes(), saved_successor)
            rows = call(nav, "status", nav_member, check=True).stdout.splitlines()
            self.assertIn(b"limit\tmarket-east\t0", rows)
            self.assertIn(b"limit\tmarket\t3", rows)
            rows = call(adm, "bundle-catalogue", adm_member, check=True).stdout.splitlines()
            limits = {row.split(b"\t")[1]: row.split(b"\t")[-1] for row in rows
                      if row.startswith(b"place\t")}
            self.assertEqual((limits[b"market-east"], limits[b"market"]), (b"0", b"3"))
            self.assertEqual((source.read_bytes(), cut.read_bytes()), (made.stdout, original))

    def test_initial_cut_and_received_member_reconcile_directory_sync_failure_without_replay(self):
        arc = Path(ARCHIVE).resolve()
        nav, adm, _ = [Path(p).resolve() for p in BINS]
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import {World} from './src/core.mjs';
                process.stdout.write(JSON.stringify(new World(4,79).serialize()));
            """, cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            source = folder / "base.json"
            source.write_bytes(made.stdout)
            cut = folder / "base.cut"
            review = (SCRIPTS / "review-neutral-world-cut.py", source,
                      "--source-sha256", pin(source), "--navigation-bin", nav, "--navigation-sha256", pin(nav),
                      "--admission-bin", adm, "--admission-sha256", pin(adm), "--ttl-seconds", 30)
            report, _ = self.checked(*review)
            approved = digest(report)

            def linked_without_ack(destination, *args):
                result = call(sys.executable, "-B", "-c", """
import errno, os, runpy, stat, sys
dest, script, *args = sys.argv[1:]
original = os.fsync
def sync(fd):
    if stat.S_ISDIR(os.fstat(fd).st_mode) and os.path.lexists(dest):
        raise OSError(errno.EIO, "isolated post-link fault")
    original(fd)
os.fsync = sync
sys.argv = [script, *args]
runpy.run_path(script, run_name="__main__")
""", destination, *args)
                self.assertEqual((result.returncode, result.stdout), (3, b""))
                self.assertTrue(destination.is_file())
                return result.stderr

            publish = (*review, "--publish", cut, "--expect-review-sha256", approved)
            uncertain = linked_without_ack(cut, *publish)
            self.assertIn(f"bundle-sha256={pin(cut)} review-sha256={approved}".encode(), uncertain)
            original = cut.read_bytes()
            snapshot = folder / "received.nav"
            intake = (SCRIPTS / "receive-neutral-world-cut.py", cut, "--bundle-sha256", pin(cut),
                      "--expect-review-sha256", approved, "--component", "navigation", "--native-bin", nav,
                      "--native-sha256", pin(nav))
            _, observed = self.checked(*intake)
            self.assertFalse(observed["published"])
            loss = linked_without_ack(snapshot, *intake, "--publish", snapshot)
            self.assertIn(b"component=navigation", loss)
            saved = snapshot.read_bytes(), snapshot.stat().st_mtime_ns, cut.stat().st_mtime_ns
            _, checked = self.checked(*intake, "--verify-existing", snapshot)
            self.assertTrue(checked["existing_component_verified"] and checked["typed_readback_verified"])
            self.assertFalse(checked["published"])
            self.assertEqual(checked["component_sha256"], pin(snapshot))
            self.assertEqual((snapshot.read_bytes(), snapshot.stat().st_mtime_ns, cut.stat().st_mtime_ns), saved)
            already = call(sys.executable, "-B", *publish)
            self.assertEqual((already.returncode, already.stdout), (2, b""))
            wrong = folder / "wrong"
            wrong.write_bytes(saved[0] + b"\n")
            refused = call(sys.executable, "-B", *intake, "--verify-existing", wrong)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertEqual(wrong.read_bytes(), saved[0] + b"\n")
            self.assertEqual((source.read_bytes(), cut.read_bytes()), (made.stdout, original))

    def test_two_independent_native_frontiers_must_match_the_reviewed_initial_instant(self):
        arc = Path(ARCHIVE).resolve()
        nav, adm, _ = [Path(p).resolve() for p in BINS]
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world = new World(4,79);
                await writeFile('original.json', JSON.stringify(world.serialize()));
                const time = world.time;
                world.step();
                assert.ok(world.time > time);
                await writeFile('later.json', JSON.stringify(world.serialize()));
            """, cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            operators = {"navigation": pin(nav), "admission": pin(adm)}
            opts = ("--navigation-sha256", operators["navigation"], "--admission-sha256", operators["admission"])
            binaries = ("--navigation-bin", nav, "--admission-bin", adm)
            owner = SCRIPTS / "continue-neutral-world-cut.py"
            verification = runpy.run_path(str(owner))
            outputs = {}
            for name in ("original", "later"):
                source = ref / (name + ".json")
                cut = folder / (name + ".cut")
                review = (SCRIPTS / "review-neutral-world-cut.py", source,
                          "--source-sha256", pin(source), *opts, *binaries, "--ttl-seconds", 30)
                approved, manifest = self.checked(*review)
                approved_pin = digest(approved)
                self.checked(*review, "--publish", cut, "--expect-review-sha256", approved_pin)
                args = SimpleNamespace(parent_sha256=pin(cut), original_review_sha256=approved_pin,
                                       navigation_bin=nav, admission_bin=adm)
                plan, bodies, reopened = verification["initial_state"](args, cut.read_bytes(), operators)
                self.assertEqual(reopened, manifest)
                verification["verify_initial_members"](args, plan, bodies, reopened)
                outputs[name] = (cut, args, plan, bodies, reopened)
            original_cut, args, plan, initial_bodies, review = outputs["original"]
            before = {p.name: (p.read_bytes(), p.stat().st_mtime_ns) for p in (original_cut, outputs["later"][0])}
            for member in ("navigation", "admission"):
                candidate = initial_bodies | {member: outputs["later"][3][member]}
                mismatch = plan | {"members": verification["member_receipts"](candidate)}
                self.assertNotEqual(candidate[member], initial_bodies[member])
                with self.assertRaises(ValueError):
                    verification["verify_initial_members"](args, mismatch, candidate, review)
            for count in (1, 2):
                advance = (owner, original_cut, "--parent-sha256", pin(original_cut),
                           "--original-review-sha256", args.original_review_sha256, *opts, "--steps", count)
                intended, _ = self.checked(*advance)
                result = folder / f"step-{count}"
                _, saved = self.checked(*advance, *binaries, "--publish", result,
                                        "--expect-plan-sha256", digest(intended))
                self.assertEqual(saved["successor_sha256"], pin(result))
                self.assertEqual(saved.get("final_generation", saved.get("generation")), count)
            self.assertEqual({p.name: (p.read_bytes(), p.stat().st_mtime_ns) for p in
                              (original_cut, outputs["later"][0])}, before)

    def test_archived_v3_reopens_2048_neutral_residents_without_extending_early_reader(self):
        arc = Path(ARCHIVE).resolve()
        nav, adm, _ = [Path(p).resolve() for p in BINS]
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                for (const n of [2048,2049]){
                    const world = new World(n,73);
                    const save = world.serialize();
                    assert.equal(World.deserialize(save).serialize().capacity,n);
                    await writeFile('base-'+n+'.json',JSON.stringify(save));
                    if(n===2048){
                        for(const key of ['routeCount','routeCursor','routeNodes','workSeconds']) delete save.arrays[key];
                        save.v=2;
                        save.arrays.goalX=save.arrays.x.slice();
                        save.arrays.goalY=save.arrays.y.slice();
                        save.arrays.state.fill(0);
                        await writeFile('early.json', JSON.stringify(save));
                    }
                }
            """, cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual(made.returncode, 0, made.stderr)
            credentials = ("--navigation-bin", nav, "--navigation-sha256", pin(nav),
                           "--admission-bin", adm, "--admission-sha256", pin(adm), "--ttl-seconds", 0)
            source = ref / "base-2048.json"
            original = source.read_bytes()
            review = (SCRIPTS / "review-neutral-world-cut.py", source,
                      "--source-sha256", pin(source), *credentials)
            report, state = self.checked(*review)
            self.assertEqual((state["population"], state["admission"]["residents"],
                              state["navigation"]["population"]), (2048, 2048, 2048))
            self.assertFalse(state["world_state_migrated"] or state["shared_live_state"])
            cut = folder / "base.cut"
            self.checked(*review, "--publish", cut, "--expect-review-sha256", digest(report))
            for component, program in (("navigation", nav), ("admission", adm)):
                member = folder / component
                self.checked(SCRIPTS / "receive-neutral-world-cut.py", cut, "--bundle-sha256", pin(cut),
                             "--expect-review-sha256", digest(report), "--component", component,
                             "--native-bin", program, "--native-sha256", pin(program), "--publish", member)
                if component == "navigation":
                    observed = call(nav, "status", member, check=True).stdout.splitlines()
                    self.assertEqual(sum(row.startswith(b"resident\t") for row in observed), 2048)
                    self.assertTrue(any(row.startswith(b"resident\t2047\t") for row in observed))
                else:
                    clock = folder / "restored-clock"
                    call(adm, "bundle-restore-clock", member, clock, check=True)
                    self.assertIn(b"clock\t0\t0\t0", call(adm, "clock-status", clock, check=True).stdout)
            cut_before = cut.read_bytes()
            advance = (SCRIPTS / "continue-neutral-world-cut.py", cut, "--parent-sha256", pin(cut),
                       "--original-review-sha256", digest(report), "--navigation-sha256", pin(nav),
                       "--admission-sha256", pin(adm), "--same-elapsed")
            intent, _ = self.checked(*advance)
            successor = folder / "first-successor"
            _, stepped = self.checked(*advance, "--navigation-bin", nav, "--admission-bin", adm,
                                      "--expect-plan-sha256", digest(intent), "--publish", successor)
            self.assertEqual(stepped["independent_step_receipts"]["navigation"],
                             {"population": 2048, "from_tick": 0, "to_tick": 1})
            self.assertEqual(stepped["independent_step_receipts"]["admission"]["to_debt_ms"], 100)
            self.assertEqual(cut.read_bytes(), cut_before)
            for name in ("early.json", "base-2049.json"):
                incoming = ref / name
                options = ("--early-route-free-version", "2") if name == "early.json" else ()
                attempt = call(sys.executable, "-B", SCRIPTS / "migrate-pinned-legacy-navigation.py",
                               incoming, "--known-layout", "v0.4.126-base", "--source-sha256", pin(incoming),
                               *options)
                self.assertEqual((attempt.returncode, attempt.stdout), (2, b""))
            self.assertEqual(source.read_bytes(), original)

            batch_input = folder / "first-successor"
            parent = batch_input.read_bytes()
            arguments = (SCRIPTS / "continue-neutral-world-cut.py", batch_input,
                         "--parent-sha256", digest(parent), "--original-review-sha256", digest(report),
                         "--navigation-sha256", pin(nav), "--admission-sha256", pin(adm), "--same-elapsed")
            executables = ("--navigation-bin", nav, "--admission-bin", adm)
            plan_four, four = self.checked(*arguments, "--steps", 4)
            self.assertEqual((four["first"]["generation"], four["final_generation"]), (2, 5))
            self.assertTrue(four["publish_only_final"])
            plan_two, _ = self.checked(*arguments, "--steps", 2)
            missing = folder / "not-published"
            names = set(folder.iterdir())
            denied = call(sys.executable, "-B", *arguments, "--steps", 4, *executables,
                          "--expect-plan-sha256", digest(plan_two), "--publish", missing)
            self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            self.assertEqual(set(folder.iterdir()), names)

            final = folder / "batch-final"
            _, batched = self.checked(*arguments, "--steps", 4, *executables,
                                      "--expect-plan-sha256", digest(plan_four), "--publish", final)
            self.assertEqual(set(folder.iterdir()) - names, {final})
            self.assertEqual((batched["final_generation"], batched["published_count"]), (5, 1))
            self.assertEqual(batched["successor_sha256"], pin(final))
            self.assertFalse(batched["shared_live_state"] or batched["world_state_migrated"])

            previous = batch_input
            for generation, row in enumerate(batched["frontier"], 2):
                single = folder / f"sequential-{generation}"
                one = (SCRIPTS / "continue-neutral-world-cut.py", previous,
                       "--parent-sha256", pin(previous), *arguments[4:])
                plan_one, _ = self.checked(*one)
                _, result = self.checked(*one, *executables, "--expect-plan-sha256", digest(plan_one),
                                         "--publish", single)
                self.assertEqual(row, {"generation": generation, "sha256": pin(single),
                                       "independent_step_receipts": result["independent_step_receipts"]})
                previous = single
            self.assertEqual(len(batched["frontier"]), 4)
            self.assertEqual(final.read_bytes(), previous.read_bytes())
            confirm = (SCRIPTS / "continue-neutral-world-cut.py", "--inspect-existing", final,
                       "--successor-sha256", pin(final), "--original-review-sha256", digest(report),
                       "--navigation-sha256", pin(nav), "--admission-sha256", pin(adm))
            before = (final.read_bytes(), final.stat().st_mtime_ns, set(folder.iterdir()))
            _, inspected = self.checked(*confirm)
            self.assertEqual((inspected["generation"], inspected["parent_sha256"]),
                             (5, batched["frontier"][-2]["sha256"]))
            self.assertEqual(inspected["successor_sha256"], pin(final))
            self.assertFalse(inspected["published"] or inspected["replayed"])
            refused = (*confirm[:4], "0" * 64, *confirm[5:])
            invalid = call(sys.executable, "-B", *refused)
            self.assertEqual((invalid.returncode, invalid.stdout), (2, b""))
            self.assertEqual((final.read_bytes(), final.stat().st_mtime_ns, set(folder.iterdir())), before)
            verify_pair = (SCRIPTS / "receive-neutral-successor-member.py", final,
                           "--successor-sha256", pin(final), "--original-review-sha256", digest(report),
                           "--navigation-sha256", pin(nav), "--admission-sha256", pin(adm),
                           "--verify-both", "--navigation-bin", nav, "--admission-bin", adm)
            _, paired = self.checked(*verify_pair)
            self.assertTrue(paired["typed_readback_verified"])
            self.assertEqual(paired["independent_step_receipts"], batched["frontier"][-1]["independent_step_receipts"])
            self.assertFalse(paired["published"] or paired["replayed"])
            self.assertEqual(paired["independent_step_receipts"]["admission"]["to_debt_ms"], 500)
            self.assertEqual((final.read_bytes(), final.stat().st_mtime_ns, set(folder.iterdir())), before)
            # A booked debt survives receiving the advanced admission member,
            # without loading (or supplying) the navigation executable.
            member = folder / "generation-five-admission"
            _, member_receipt = self.checked(
                SCRIPTS / "receive-neutral-successor-member.py", final,
                "--successor-sha256", pin(final), "--original-review-sha256", digest(report),
                "--navigation-sha256", pin(nav), "--admission-sha256", pin(adm),
                "--component", "admission", "--native-bin", adm, "--publish", member)
            restored_member = folder / "generation-five-clock"
            self.assertEqual(member_receipt["generation"], 5)
            self.assertEqual(member_receipt["parent_sha256"], batched["frontier"][-2]["sha256"])
            self.assertEqual(member_receipt["component_sha256"], pin(member))
            call(adm, "bundle-restore-clock", member, restored_member, check=True)
            self.assertIn(b"clock\t5\t0\t500",
                          call(adm, "clock-status", restored_member, check=True).stdout)
            self.assertEqual(batched["frontier"][-1]["independent_step_receipts"]["admission"]["to_debt_ms"], 500)
            self.assertEqual(batch_input.read_bytes(), parent)
            self.assertEqual(cut.read_bytes(), cut_before)
            self.assertEqual(source.read_bytes(), original)

    def check_archived_east(self, *, paused):
        arc = Path(ARCHIVE).resolve()
        nav, adm, rng = [Path(p).resolve() for p in BINS]
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](arc, folder)
            made = call(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                const world = new World(3,73);
                assert.ok(world.activateEastMarket(20));
                const limit=world.occupancyPlaces().find(v=>v.id==='market-east');
                const inside=[limit.x+1,limit.y+1], outside=[limit.x-1,limit.y+1];
                assert.deepEqual(inside,[1801,781]);
                [world.x[0],world.y[0]]=inside;
                [world.x[1],world.y[1]]=outside;
                world.setRoadClosed(0,1,true);
                world._setDestination(1,...inside);
                world.setBuildingCapacity('market-east',1);
                const o=world._occupancy=new Occupancy(world.occupancyPlaces());
                o.moved(...outside,...inside);
                assert.equal(o.admit(1,...outside,...inside,world.time),false);
                world.paused=process.argv[1] === 'paused';
                const save=world.serialize();
                assert.deepEqual(World.deserialize(save).serialize().admissionWaiting,
                                 [['market-east',[[1,28800]]]]);
                await writeFile('east.json',JSON.stringify(save));
                const draws=[];
                for(let i=0;i<2;i++){world.rand();draws.push(world.seed);}
                process.stdout.write(JSON.stringify({draws}));
            """, "paused" if paused else "live", cwd=ref, env={k: v for k, v in os.environ.items() if not k.upper().startswith("NODE_")})
            self.assertEqual(made.returncode, 0, made.stderr)
            archived = json.loads(made.stdout)
            source = ref / "east.json"
            original = source.read_bytes()
            credentials = ("--navigation-bin", nav, "--navigation-sha256", pin(nav),
                           "--admission-bin", adm, "--admission-sha256", pin(adm), "--ttl-seconds", 0)
            review = (SCRIPTS / "review-neutral-world-cut.py", source,
                      "--source-sha256", pin(source), *credentials)
            refused = call(sys.executable, "-B", *review)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            east = (*review, "--known-layout", "v0.4.126-east")
            raw, proposed = self.checked(*east)
            self.assertEqual((proposed["layout"], proposed["navigation"]["geometry"],
                              proposed["admission"]["places"], proposed["population"]),
                             ("v0.4.126-east", "east", 6, 3))
            self.assertEqual(proposed["navigation"]["source"], proposed["admission"]["source"])
            cut = folder / "east.cut"
            self.checked(*east, "--publish", cut, "--expect-review-sha256", digest(raw))
            get = (SCRIPTS / "receive-neutral-world-cut.py", cut, "--bundle-sha256", pin(cut),
                   "--expect-review-sha256", digest(raw))
            n, a = folder / "nav", folder / "admission"
            for component, program, output in (("navigation", nav, n), ("admission", adm, a)):
                self.checked(*get, "--component", component, "--native-bin", program,
                             "--native-sha256", pin(program), "--publish", output)
            observed = call(nav, "status", n, check=True).stdout
            self.assertIn(b"scope\tlegacy-east-navigation-cut\n", observed)
            self.assertIn(b"wait\tmarket-east\t1\t28800\t28800\n", observed)
            self.assertIn(b"closed\t0\t1\n", observed)
            catalogue = json.loads(call(adm, "bundle-catalogue-json", a, check=True).stdout)
            active = {r["id"]: r["capacity"] for r in catalogue["places"]}
            self.assertEqual(len(active),7)
            self.assertEqual((active["market-east"], active["market"], active["park"]), (1,5700,None))
            if paused:
                pair_pins = ("--navigation-sha256", pin(nav), "--admission-sha256", pin(adm))
                pair = (SCRIPTS / "continue-neutral-world-cut.py", cut,
                        "--parent-sha256", pin(cut), "--original-review-sha256", digest(raw),
                        *pair_pins, "--same-elapsed", "--resume-paused-navigation")
                plan, _ = self.checked(*pair)
                successor = folder / "paused-pair-next"
                _, result = self.checked(*pair, "--navigation-bin", nav, "--admission-bin", adm,
                                         "--expect-plan-sha256", digest(plan), "--publish", successor)
                self.assertEqual(result["independent_step_receipts"]["navigation"]
                                 ["explicit_resume_receipt"], "matched")
                recovered = folder / "resumed-member"
                _, checked = self.checked(
                    SCRIPTS / "receive-neutral-successor-member.py", successor,
                    "--successor-sha256", pin(successor), "--original-review-sha256", digest(raw),
                    *pair_pins, "--component", "navigation", "--native-bin", nav, "--publish", recovered)
                self.assertFalse(checked["replayed"])
                row = call(nav, "status", recovered, check=True).stdout.splitlines()[1].split(b"\t")
                self.assertEqual(row[5:7], [b"1", b"0"])
            overlay_tool = SCRIPTS / "extend-neutral-cut-rng.py"
            opts = (source, cut, "--source-sha256", pin(source), "--cut-sha256", pin(cut),
                    "--cut-review-sha256", digest(raw), "--scenario-sha256", pin(rng))
            reviewed, _ = self.checked(overlay_tool, "check", *opts)
            overlay, restored = folder / "overlay", folder / "rng"
            self.checked(overlay_tool, "publish", *opts, "--scenario-bin", rng,
                         "--expect-overlay-plan-sha256", digest(reviewed), overlay)
            self.checked(overlay_tool, "receive", overlay, "--overlay-sha256", pin(overlay),
                         "--expect-overlay-plan-sha256", digest(reviewed), "--component",
                         "rng-scenario", "--scenario-bin", rng, restored)
            call(rng, "advance-guarded", restored, "east-original-first-draw", 100, check=True)
            after = json.loads(call(rng, "status", restored, check=True).stdout)
            self.assertEqual((after["tick"], after["rng_state"]), (1, archived["draws"][0]))
            self.check_east_successor(folder, overlay, digest(reviewed), nav, adm, rng,
                                      archived["draws"], paused=paused)
            self.assertEqual(source.read_bytes(), original)

    def check_east_successor(self, folder, overlay, review, nav, adm, rng, draws, *, paused):
        pins = ("--overlay-sha256", pin(overlay), "--review-sha256", review,
                "--navigation-sha256", pin(nav), "--admission-sha256", pin(adm))
        executables = ("--navigation-bin", nav, "--admission-bin", adm, "--scenario-bin", rng)
        default_producer = (SCRIPTS / "continue-neutral-rng-cut.py", overlay, *pins, "--same-elapsed")
        policy = ("--paused-genesis",) if paused else ()
        opposite = () if paused else ("--paused-genesis",)
        producer = (*default_producer, *policy)
        misplanned, _ = self.checked(*default_producer, *opposite)
        denied_out = folder / "wrong-genesis"
        denied = call(sys.executable, "-B", *default_producer, *opposite, *executables,
                      "--destination", denied_out, "--expect-plan-sha256", digest(misplanned))
        self.assertEqual((denied.returncode, denied.stdout, denied_out.exists()), (2, b"", False))
        root_bytes = overlay.read_bytes()
        from_parent = ()
        for tick in (1, 2):
            receipt, plan = self.checked(*producer, *from_parent)
            self.assertEqual((plan["regional_layout"], plan["generation"], plan["equal_elapsed_input_ms"]),
                             ("v0.4.126-east", tick, 100))
            self.assertEqual(plan.get("paused_navigation_genesis"), True if paused else None)
            destination = folder / f"next-east-{tick}"
            _, result = self.checked(*producer, *from_parent, *executables, "--destination", destination,
                                     "--expect-plan-sha256", digest(receipt))
            self.assertEqual((result["rng"]["state"], result["admission"]["to_tick"],
                              result["admission"]["to_debt_ms"]), (draws[tick-1], 0, tick*100))
            self.assertEqual(result["navigation"]["to_tick"], result["navigation"]["from_tick"] + 1)
            self.assertEqual(result["navigation"].get("explicit_resume_receipt"),
                             "matched" if paused and tick == 1 else None)
            from_parent = ("--parent", destination, "--parent-sha256", pin(destination))
        batch = (*producer, "--steps", "2")
        reviewed_batch, reviewed = self.checked(*batch)
        self.assertEqual((reviewed["count"], reviewed["final_generation"]), (2, 2))
        batch_output = folder / "east-batch-final"
        rejected = call(sys.executable, "-B", *batch, *executables,
                        "--destination", batch_output, "--expect-plan-sha256", digest(receipt))
        self.assertEqual((rejected.returncode, rejected.stdout, batch_output.exists()), (2, b"", False))
        _, observed_batch = self.checked(*batch, *executables, "--destination", batch_output,
                                         "--expect-plan-sha256", digest(reviewed_batch))
        self.assertEqual(observed_batch["published_count"], 1)
        self.assertEqual([x["rng_state"] for x in observed_batch["frontier"]], draws)
        self.assertEqual(batch_output.read_bytes(), destination.read_bytes())
        receive_rng = (SCRIPTS / "receive-neutral-rng-successor.py", overlay, destination,
                       *pins, "--parent-sha256", pin(destination),
                       "--component", "rng-scenario", "--native-rng-only",
                       "--same-elapsed", *policy)
        inspected, _ = self.checked(*receive_rng)
        standalone = folder / "standalone-rng"
        _, readback = self.checked(*receive_rng, "--scenario-bin", rng,
                                   "--expect-inspection-sha256", digest(inspected),
                                   "--destination", standalone)
        self.assertTrue(readback["typed_readback_verified"])
        self.assertFalse(readback["verified_against_genesis"])
        self.assertEqual(readback["generation"], 2)
        status = json.loads(call(rng, "status", standalone, check=True).stdout)
        self.assertEqual((status["tick"], status["rng_state"]), (2, draws[1]))
        # A re-pinned outer record must not switch regions or lose its attached
        # reviewed layout even if it still contains a valid East checkpoint.
        code = runpy.run_path(str(SCRIPTS / "continue-neutral-rng-cut.py"))
        saved = destination.read_bytes()
        off = len(code["MAGIC"]) + code["LENGTHS"].size
        h, n, _ = code["LENGTHS"].unpack_from(saved, len(code["MAGIC"]))
        header = json.loads(saved[off:off+h])
        changed = header["operation"].copy()
        del changed["regional_layout"]
        tampered = folder / "wrong-region"
        tampered.write_bytes(code["encode"](changed, saved[off+h:off+h+n],
                                            saved[off+h+n:], header["rng_state"]))
        invalid = call(sys.executable, "-B", *producer, "--parent", tampered,
                       "--parent-sha256", pin(tampered))
        self.assertEqual((invalid.returncode, invalid.stdout), (2, b""))
        take = (SCRIPTS / "receive-neutral-rng-successor.py", overlay, destination, *pins, "--same-elapsed",
                "--parent-sha256", pin(destination), *policy, "--component", "navigation")
        other = tuple(x for x in take if x != "--paused-genesis") + opposite
        rejected = call(sys.executable, "-B", *other)
        self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
        if paused:
            # At generation two the inner plan has no resume command. Even a
            # canonical, newly pinned envelope that rewrites the claimed genesis
            # cannot release bytes under that alternate history.
            reassigned = folder / "reassigned-genesis"
            rewrite = header["operation"].copy()
            del rewrite["paused_navigation_genesis"]
            reassigned.write_bytes(code["encode"](rewrite, saved[off+h:off+h+n],
                                                   saved[off+h+n:], header["rng_state"]))
            alternate = (take[0], overlay, reassigned, *pins, "--same-elapsed",
                         "--parent-sha256", pin(reassigned), "--component", "navigation")
            altered_inspection, altered_report = self.checked(*alternate)
            self.assertFalse(altered_report["verified_against_genesis"])
            leak = folder / "unproven-alternate-history"
            rejected = call(sys.executable, "-B", *alternate, *executables, "--destination", leak,
                            "--expect-inspection-sha256", digest(altered_inspection))
            self.assertEqual((rejected.returncode, rejected.stdout, leak.exists()), (2, b"", False))
            false_parent = (*default_producer, "--parent", reassigned, "--parent-sha256", pin(reassigned))
            candidate, _ = self.checked(*false_parent)
            not_written = folder / "must-not-advance-unreconstructed-parent"
            rejected = call(sys.executable, "-B", *false_parent, *executables,
                            "--destination", not_written, "--expect-plan-sha256", digest(candidate))
            self.assertEqual((rejected.returncode, rejected.stdout, not_written.exists()), (2, b"", False))
            self.assertEqual(reassigned.read_bytes(), code["encode"](
                rewrite, saved[off+h:off+h+n], saved[off+h+n:], header["rng_state"]))
        checked, report = self.checked(*take)
        reopened = folder / "east-replayed-navigation"
        _, released = self.checked(*take, *executables, "--destination", reopened,
                                   "--expect-inspection-sha256", digest(checked))
        self.assertFalse(report["verified_against_genesis"])
        self.assertEqual(report.get("paused_navigation_genesis"), True if paused else None)
        self.assertTrue(released["verified_against_genesis"] and released["extracted"])
        native = call(nav, "status", reopened, check=True).stdout
        self.assertIn(b"scope\tlegacy-east-navigation-cut\n", native)
        self.assertIn(b"closed\t0\t1\n", native)
        gather = (*take[:-1], "all")
        plan, overview = self.checked(*gather)
        self.assertFalse(overview["verified_against_genesis"] or overview["extracted"])
        self.assertEqual((overview["regional_layout"], overview["generation"]), ("v0.4.126-east", 2))
        self.assertEqual(set(overview["members"]), {"navigation", "admission", "rng-scenario"})
        carrier = folder / "east-checked-members.tar"
        denied = call(sys.executable, "-B", *gather, *executables, "--destination", carrier,
                      "--expect-inspection-sha256", digest(checked))
        self.assertEqual((denied.returncode, denied.stdout, carrier.exists()), (2, b"", False))
        release = (*gather, *executables, "--destination", carrier, "--expect-inspection-sha256", digest(plan))
        _, final = self.checked(*release)
        raw = carrier.read_bytes()
        self.assertEqual(pin(carrier), overview["archive_sha256"])
        self.assertTrue(final["verified_against_genesis"] and final["extracted"])
        self.assertFalse(final["world_state_migrated"])
        with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as archive:
            self.assertEqual(archive.getnames(), ["RECEIPT.json", "admission.bin", "navigation.bin",
                                                 "rng-scenario.bin"])
            receipt = json.load(archive.extractfile("RECEIPT.json"))
            self.assertEqual(receipt["members"], overview["members"])
            self.assertFalse(receipt["shared_live_state"])
            self.assertEqual(receipt["lineage"]["successor_sha256"], pin(destination))
            for kind, program in (("navigation", nav), ("admission", adm), ("rng-scenario", rng)):
                member = receipt["members"][kind]
                member_bytes = archive.extractfile(member["filename"]).read()
                self.assertEqual((len(member_bytes), digest(member_bytes)),
                                 (member["bytes"], member["sha256"]))
                part = folder / ("carrier-" + member["filename"])
                part.write_bytes(member_bytes)
                if kind == "navigation":
                    self.assertEqual(member_bytes, reopened.read_bytes())
                    self.assertEqual(call(program, "status", part, check=True).stdout, native)
                elif kind == "admission":
                    restored = folder / "carrier-clock"
                    call(program, "bundle-restore-clock", part, restored, check=True)
                    fields = call(program, "clock-status", restored, check=True).stdout.splitlines()[1].split()
                    self.assertEqual(fields[:4], [b"clock", b"2", b"0", b"200"])
                else:
                    status = json.loads(call(program, "status", part, check=True).stdout)
                    self.assertEqual((status["tick"], status["rng_state"]), (2, draws[1]))
        repeat = folder / "east-checked-members-repeat.tar"
        self.checked(*gather, *executables, "--destination", repeat, "--expect-inspection-sha256", digest(plan))
        self.assertEqual(repeat.read_bytes(), raw)
        conflict = call(sys.executable, "-B", *release)
        self.assertEqual((conflict.returncode, conflict.stdout, carrier.read_bytes()), (2, b"", raw))
        verify = (SCRIPTS / "receive-neutral-rng-successor.py", "--inspect-carrier")
        expected = ("--expected-successor-sha256", pin(destination))
        carrier_args = (*verify, carrier, "--archive-sha256", pin(carrier), *expected)
        _, offline = self.checked(*carrier_args)
        self.assertFalse(offline["genesis_replayed_locally"] or offline["extracted"])
        self.assertEqual(offline["members"], overview["members"])
        nav_offline = folder / "east-offline-navigation"
        _, offline = self.checked(*carrier_args, "--component", "navigation", "--destination", nav_offline)
        self.assertTrue(offline["extracted"])
        self.assertEqual(nav_offline.read_bytes(), reopened.read_bytes())
        self.assertEqual(call(nav, "status", nav_offline, check=True).stdout, native)
        before = {path: (path.read_bytes(), path.stat().st_mtime_ns)
                  for path in (carrier, nav_offline, overlay, destination)}
        _, match = self.checked(*carrier_args, "--component", "navigation", "--verify-existing", nav_offline)
        self.assertTrue(match["existing_output_matches"])
        self.assertFalse(match["genesis_replayed_locally"] or match["extracted"])
        _, verified_carrier = self.checked(*gather, "--verify-existing", carrier,
                                           "--expect-inspection-sha256", digest(plan))
        self.assertTrue(verified_carrier["existing_output_matches"])
        self.assertFalse(verified_carrier["verified_against_genesis"] or verified_carrier["extracted"])
        _, verified_member = self.checked(*take, "--verify-existing", reopened,
                                          "--expect-inspection-sha256", digest(checked))
        self.assertTrue(verified_member["existing_output_matches"])
        wrong_size = folder / "different-offline-navigation"
        wrong_size.write_bytes(nav_offline.read_bytes() + b"x")
        wrong_bytes = folder / "changed-offline-navigation"
        original_nav = nav_offline.read_bytes()
        wrong_bytes.write_bytes(bytes([original_nav[0] ^ 1]) + original_nav[1:])
        link_output = folder / "symlink-offline-navigation"
        link_output.symlink_to(nav_offline)
        not_created = folder / "must-not-create"
        for args in (
            (*carrier_args, "--component", "navigation", "--verify-existing", wrong_size),
            (*carrier_args, "--component", "navigation", "--verify-existing", wrong_bytes),
            (*carrier_args, "--component", "navigation", "--verify-existing", link_output),
            (*carrier_args, "--component", "admission", "--verify-existing", nav_offline),
            (*carrier_args, "--verify-existing", nav_offline),
            (*gather, "--verify-existing", carrier, "--expect-inspection-sha256", digest(checked)),
            (*gather, "--verify-existing", not_created, "--expect-inspection-sha256", digest(plan)),
            (*gather, "--verify-existing", carrier, "--expect-inspection-sha256", digest(plan),
             "--destination", not_created),
            (*gather, *executables, "--verify-existing", carrier, "--expect-inspection-sha256", digest(plan)),
        ):
            rejected = call(sys.executable, "-B", *args)
            self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
        self.assertFalse(not_created.exists())
        for path, (contents, stamp) in before.items():
            self.assertEqual((path.read_bytes(), path.stat().st_mtime_ns), (contents, stamp))
        bad = folder / "noncanonical-carrier.tar"
        bad.write_bytes(raw + bytes(512))
        corrupt = call(sys.executable, "-B", *verify, bad, "--archive-sha256", pin(bad), *expected)
        wrong = call(sys.executable, "-B", *verify, carrier, "--archive-sha256", pin(carrier),
                     "--expected-successor-sha256", "0" * 64)
        link = folder / "symlink-carrier.tar"
        link.symlink_to(carrier)
        linked = call(sys.executable, "-B", *verify, link, "--archive-sha256", pin(carrier), *expected)
        overwrite = call(sys.executable, "-B", *carrier_args, "--component", "navigation",
                         "--destination", nav_offline)
        for rejected in (corrupt, wrong, linked, overwrite):
            self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
        self.assertEqual(nav_offline.read_bytes(), reopened.read_bytes())
        self.assertEqual(overlay.read_bytes(), root_bytes)


if __name__ == "__main__":
    unittest.main()
