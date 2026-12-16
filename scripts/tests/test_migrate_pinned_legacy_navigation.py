"""Public and private-reference acceptance of a single navigation publication."""
import hashlib
import json
import os
from pathlib import Path
import runpy
import select
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SCRIPTS = HERE.parent
SCRIPT = SCRIPTS / "migrate-pinned-legacy-navigation.py"
NODE = shutil.which("node")


def invoke(*args, cwd=None, input=None):
    return subprocess.run(args, cwd=cwd, input=input, capture_output=True, check=False, timeout=30)


def pin(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fixture():
    doc = runpy.run_path(str(HERE / "test_migrate_pinned_neutral_admission.py"))["fixture"]()
    doc.update(seed=73, tickCount=3, paused=False, speed=2, weather="nuageux", closedRoads=[1])
    doc["arrays"]["agentIds"] = [1, 2, 3]
    doc["arrays"]["goalX"] = [832, 832, 832]
    doc["arrays"]["goalY"] = [853, 853, 852]
    return doc


def project(path, *args, trusted=None, layout="v0.4.126-base"):
    return invoke(sys.executable, SCRIPT, path, "--known-layout", layout,
                  "--source-sha256", trusted or pin(path), *args)


def v2_road_fixture():
    doc = fixture()
    doc.update(v=2, capacityOverrides=[], admissionWaiting=[])
    arrays = doc["arrays"]
    for column in ("routeCount", "routeCursor", "routeNodes", "workSeconds"):
        arrays.pop(column, None)
    arrays.update(goalX=list(arrays["x"]), goalY=list(arrays["y"]), state=[0, 0, 0])
    arrays["goalX"][0] += 20
    arrays["state"][0] = 1
    return doc


@unittest.skipUnless(sys.platform.startswith("linux") and
                     all(os.environ.get(k) for k in ("SIMUMONDE_HISTORICAL_NAVIGATION_BIN",
                                                     "SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN")),
                     "two pinned native Linux operators are required")
class NeutralWorldCutDelivery(unittest.TestCase):
    @unittest.skipUnless(os.environ.get("SIMUMONDE_NEUTRAL_SCENARIO_BIN"), "isolated Rust scenario required")
    def test_neutral_cut_carries_a_separately_resumable_rng_frontier(self):
        self.check_initial_rng_overlay()

    def check_initial_rng_overlay(self, joint=False, receiving=False, installed=False, same_elapsed=False):
        if NODE is None:
            self.skipTest("Node required for the independent archive witness")
        archive = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
        if not archive:
            body = json.dumps(fixture()).encode("ascii")
            self.check_rng_overlay(body, joint=joint, receiving=receiving, installed=installed, same_elapsed=same_elapsed)
            return
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            ar = Path(archive)
            self.assertEqual(pin(ar), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](ar, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import {World} from './src/core.mjs';
                import assert from 'node:assert/strict';
                const world = new World(4,79);
                world.step();
                assert.equal(world.time,28801.2);
                const save=world.serialize();
                const draws=[];
                for(let i=0;i<12;i++){world.rand();draws.push(world.seed);}
                process.stdout.write(JSON.stringify({save,draws}));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            archived = json.loads(made.stdout)
            self.check_rng_overlay(json.dumps(archived["save"]).encode("ascii"), archived["draws"],
                                   joint=joint, receiving=receiving, installed=installed, same_elapsed=same_elapsed)

    def check_rng_overlay(self, raw, expected_draws=None, joint=False, receiving=False, installed=False,
                          same_elapsed=False):
        nav = Path(os.environ["SIMUMONDE_HISTORICAL_NAVIGATION_BIN"]).resolve()
        adm = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        scenario = Path(os.environ["SIMUMONDE_NEUTRAL_SCENARIO_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            d = Path(work)
            source, cut, overlay, copy, rng = [d / x for x in ("source", "cut", "overlay", "copy", "rng")]
            source.write_bytes(raw)
            review = [sys.executable,SCRIPTS/"review-neutral-world-cut.py",source,"--source-sha256",pin(source),
                      "--navigation-bin",nav,"--navigation-sha256",pin(nav),"--admission-bin",adm,
                      "--admission-sha256",pin(adm),"--ttl-seconds","1"]
            root = invoke(*review)
            self.assertEqual(root.returncode, 0, root.stderr)
            root_pin = hashlib.sha256(root.stdout).hexdigest()
            self.assertEqual(invoke(*review,"--publish",cut,"--expect-review-sha256",root_pin).returncode,0)
            cut_raw = cut.read_bytes()
            script = [sys.executable, SCRIPTS / "extend-neutral-cut-rng.py"]
            args = [source, cut, "--source-sha256", pin(source), "--cut-sha256", pin(cut),
                    "--cut-review-sha256", root_pin, "--scenario-sha256", pin(scenario)]
            plan = invoke(*script, "check", *args)
            self.assertEqual(plan.returncode, 0, plan.stderr)
            overlay_plan = hashlib.sha256(plan.stdout).hexdigest()
            self.assertEqual(json.loads(plan.stdout)["seed_plan"]["projection"]["state"], json.loads(raw)["seed"])
            changed = json.loads(raw)
            changed["seed"] = changed["seed"] + 1 if changed["seed"] < 4294967295 else 1
            alt = d / "wrong-source"
            alt.write_text(json.dumps(changed), encoding="ascii")
            rejected = invoke(*script, "check", alt, cut, "--source-sha256", pin(alt),
                              "--cut-sha256", pin(cut), "--cut-review-sha256", root_pin,
                              "--scenario-sha256", pin(scenario))
            self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
            start = invoke(*script, "publish", *args, overlay, "--scenario-bin", scenario,
                           "--expect-overlay-plan-sha256", overlay_plan)
            self.assertEqual(start.returncode, 0, start.stderr)
            self.assertEqual(json.loads(start.stdout)["overlay_sha256"], pin(overlay))
            before = overlay.read_bytes()
            take = [*script, "receive", overlay, "--overlay-sha256", pin(overlay),
                    "--expect-overlay-plan-sha256", overlay_plan, "--component"]
            self.assertEqual(invoke(*take, "neutral-cut", copy).returncode, 0)
            self.assertEqual(copy.read_bytes(), cut_raw)
            fork = invoke(*take, "rng-scenario", rng, "--scenario-bin", scenario)
            self.assertEqual(fork.returncode, 0, fork.stderr)
            found = []
            for i in range(8):
                advance = invoke(scenario, "advance-guarded", rng, f"neutral-overlay-draw-{i:02}", "100")
                self.assertEqual(advance.returncode, 0, advance.stderr)
                data = json.loads(advance.stdout)
                self.assertEqual((data["outcome"],data["result"]["state"]["tick"]), ("applied",i+1))
                found.append(data["result"]["state"]["rng_state"])
            if expected_draws is not None:
                self.assertEqual(found, expected_draws[:8])
            self.assertEqual(invoke(*take, "rng-scenario", rng, "--scenario-bin", scenario).returncode,2)
            self.assertEqual(overlay.read_bytes(), before)
            self.assertEqual(source.read_bytes(), raw)
            corrupt = d / "corrupt"
            corrupt.write_bytes(before[:-1] + bytes([before[-1]^1]))
            take[3] = corrupt
            take[5] = pin(corrupt)
            rejected = invoke(*take, "neutral-cut", d/"never")
            self.assertEqual((rejected.returncode,rejected.stdout), (2,b""))
            self.assertFalse((d/"never").exists())

            # A different valid one-instruction program can have that same
            # tick-zero status. A newly wrapped and pinned substitute must
            # still match the exact reviewed draw program bytes.
            harness = runpy.run_path(str(SCRIPTS/"extend-neutral-cut-rng.py"))
            report, saved_cut, _ = harness["decode"](before, pin(overlay), overlay_plan)
            plan_other, checkpoint_other, forged = (d/name for name in ("other-plan","other-state","forged"))
            plan_other.write_bytes(b"add 0 1\n")
            seed = report["seed_plan"]["projection"]["state"]
            initialized = invoke(scenario,"init-rng-state",checkpoint_other,"100",str(seed),plan_other)
            self.assertEqual(initialized.returncode,0,initialized.stderr)
            forged.write_bytes(harness["bundle"](report,saved_cut,checkpoint_other.read_bytes()))
            denied = invoke(*script,"receive",forged,"--overlay-sha256",pin(forged),"--expect-overlay-plan-sha256",
                            overlay_plan,"--component","rng-scenario",d/"wrong-program","--scenario-bin",scenario)
            self.assertEqual((denied.returncode,denied.stdout),(2,b""))
            self.assertFalse((d/"wrong-program").exists())
            if joint:
                self.check_joint_rng_cut(d, overlay, overlay_plan, nav, adm, scenario, expected_draws, receiving, installed)
            if same_elapsed:
                self.check_same_elapsed_cut(d, overlay, overlay_plan, nav, adm, scenario, expected_draws)

    def test_three_neutral_members_advance_together_without_sharing_a_clock(self):
        self.check_initial_rng_overlay(joint=True)

    def test_receive_three_neutral_successor_members_after_exact_reconstruction(self):
        self.check_initial_rng_overlay(joint=True, receiving=True)

    def test_receive_neutral_successor_from_verified_installed_kit(self):
        self.check_initial_rng_overlay(joint=True, receiving=True, installed=True)

    @unittest.skipUnless(os.environ.get("SIMUMONDE_NEUTRAL_SCENARIO_BIN"), "isolated Rust scenario required")
    def test_equal_elapsed_keeps_admission_debt_across_native_reopens_and_receiver_replay(self):
        self.check_initial_rng_overlay(same_elapsed=True)

    def check_same_elapsed_cut(self, d, overlay, overlay_plan, nav, adm, scenario, expected_draws):
        pins = ["--overlay-sha256", pin(overlay), "--review-sha256", overlay_plan,
                "--navigation-sha256", pin(nav), "--admission-sha256", pin(adm)]
        operators = ["--navigation-bin", nav, "--admission-bin", adm, "--scenario-bin", scenario]
        source = [sys.executable, SCRIPTS / "continue-neutral-rng-cut.py", overlay, *pins]
        saved = overlay.read_bytes()
        parent = []
        prior_nav = None
        for n in range(1, 12):
            plan = invoke(*source, *parent, "--same-elapsed")
            self.assertEqual(plan.returncode, 0, plan.stderr)
            model = json.loads(plan.stdout)
            self.assertEqual((model["generation"], model["equal_elapsed_input_ms"]), (n, 100))
            result = d / f"elapsed-{n}"
            reply = invoke(*source, *parent, "--same-elapsed", *operators, "--destination", result,
                           "--expect-plan-sha256", hashlib.sha256(plan.stdout).hexdigest())
            self.assertEqual(reply.returncode, 0, reply.stderr)
            proof = json.loads(reply.stdout)
            a, b = proof["admission"], proof["navigation"]
            self.assertEqual(a, {"from_tick": (n-1)//10, "to_tick": n//10,
                                 "from_revision": n-1, "to_revision": n,
                                 "from_debt_ms": ((n-1)%10)*100, "to_debt_ms": (n%10)*100})
            self.assertEqual(b["to_tick"], b["from_tick"] + 1)
            if prior_nav is not None:
                self.assertEqual(b["from_tick"], prior_nav)
            prior_nav = b["to_tick"]
            self.assertEqual(proof["rng"]["tick"], n)
            self.assertFalse(proof["shared_live_state"] or proof["world_state_migrated"])
            if expected_draws is not None:
                self.assertEqual(proof["rng"]["state"], expected_draws[n-1])
            parent = ["--parent", result, "--parent-sha256", pin(result)]
            if n == 1:
                wrong = invoke(*source, *parent)
                self.assertEqual((wrong.returncode, wrong.stdout), (2, b""))
        take = [sys.executable, SCRIPTS / "receive-neutral-rng-successor.py", overlay,
                result, *pins, "--parent-sha256", pin(result), "--component", "admission"]
        wrong = invoke(*take)
        self.assertEqual((wrong.returncode, wrong.stdout), (2, b""))
        inspected = invoke(*take, "--same-elapsed")
        self.assertEqual(inspected.returncode, 0, inspected.stderr)
        receipt = json.loads(inspected.stdout)
        self.assertFalse(receipt["verified_against_genesis"] or receipt["extracted"])
        received = d / "admission-received"
        copied = invoke(*take, "--same-elapsed", *operators, "--destination", received,
                        "--expect-inspection-sha256", hashlib.sha256(inspected.stdout).hexdigest())
        self.assertEqual(copied.returncode, 0, copied.stderr)
        self.assertTrue(json.loads(copied.stdout)["verified_against_genesis"])
        atom = d / "admission-clock"
        opened = invoke(adm, "bundle-restore-clock", received, atom)
        self.assertEqual(opened.returncode, 0, opened.stderr)
        status = invoke(adm, "clock-status", atom)
        self.assertEqual(status.returncode, 0, status.stderr)
        self.assertEqual(status.stdout.splitlines()[1].split(b"\t")[:4], [b"clock",b"11",b"1",b"100"])
        self.assertEqual(overlay.read_bytes(), saved)

    def check_joint_rng_cut(self, d, overlay, overlay_plan, nav, adm, scenario, expected_draws, receiving, installed):
        prepare = [sys.executable, SCRIPTS / "continue-neutral-rng-cut.py", overlay,
                   "--overlay-sha256", pin(overlay), "--review-sha256", overlay_plan,
                   "--navigation-sha256", pin(nav), "--admission-sha256", pin(adm)]
        before = overlay.read_bytes()
        operators = ["--navigation-bin", nav, "--admission-bin", adm, "--scenario-bin", scenario]
        source = prepare
        history = []
        for tick in (1, 2):
            destination = d / f"joint-{tick}"
            plan = invoke(*source)
            self.assertEqual(plan.returncode, 0, plan.stderr)
            key = hashlib.sha256(plan.stdout).hexdigest()
            if tick == 1:  # Fail in the admittance lane after private staging; publish nothing.
                denied = invoke(*source, "--destination", destination, "--expect-plan-sha256", key,
                                "--navigation-bin", nav, "--admission-bin", nav, "--scenario-bin", scenario)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertFalse(destination.exists())
            step = invoke(*source, "--destination", destination, "--expect-plan-sha256", key, *operators)
            self.assertEqual(step.returncode, 0, step.stderr)
            receipt = json.loads(step.stdout)
            self.assertEqual(receipt["successor_sha256"], pin(destination))
            self.assertEqual((receipt["generation"], receipt["rng"]["tick"], receipt["admission"]["to_tick"]),
                             (tick, tick, tick))
            self.assertFalse(receipt["shared_live_state"] or receipt["world_state_migrated"])
            if expected_draws is not None:
                self.assertEqual(receipt["rng"]["state"], expected_draws[tick - 1])
            history.append((destination, receipt))
            source = [*prepare, "--parent", destination, "--parent-sha256", pin(destination)]
        self.assertEqual(history[1][1]["navigation"]["from_tick"], history[0][1]["navigation"]["to_tick"])
        self.assertEqual(overlay.read_bytes(), before)

        # A re-pinned envelope can still carry an unrelated valid RNG file.
        # It must reproduce the archived initial frontier and exact retained keys.
        code = runpy.run_path(str(SCRIPTS / "continue-neutral-rng-cut.py"))
        earlier, first_receipt = history[0]
        raw = earlier.read_bytes()
        offset = len(code["MAGIC"]) + code["LENGTHS"].size
        h, n, _ = code["LENGTHS"].unpack_from(raw, len(code["MAGIC"]))
        header = json.loads(raw[offset:offset+h])
        pair = raw[offset+h:offset+h+n]
        valid_initial = code["RNG"]["decode"](before, pin(overlay), overlay_plan)[2]
        replaced = d / "wrong-but-pinned-joint-cut"
        replaced.write_bytes(code["encode"](header["operation"], pair, valid_initial, first_receipt["rng"]["state"]))
        source = [*prepare, "--parent", replaced, "--parent-sha256", pin(replaced)]
        plan = invoke(*source)
        self.assertEqual(plan.returncode, 0, plan.stderr)
        denied = invoke(*source, "--destination", d / "not-committed", "--expect-plan-sha256",
                        hashlib.sha256(plan.stdout).hexdigest(), *operators)
        self.assertEqual((denied.returncode, denied.stdout), (2, b""))
        self.assertFalse((d / "not-committed").exists())
        if receiving:
            last, receipt = history[-1]
            last_bytes = last.read_bytes()
            recipient_scripts = SCRIPTS
            recipient_env = None
            if installed:
                import platform
                kit = runpy.run_path(str(SCRIPTS / "package-native-neutral-successor.py"))
                installer = runpy.run_path(str(SCRIPTS / "install-native-neutral-successor.py"))
                target = f"{platform.machine()}-unknown-linux-gnu"
                original = {"navigation": nav, "admission": adm, "scenario": scenario}
                pins = {role: pin(path) for role, path in original.items()}
                raw = kit["build"](target, original, pins)
                self.assertEqual(raw, kit["build"](target, original, pins))
                inbox = d / "isolated-inbox"
                inbox.mkdir()
                archive, setup = inbox / "recipient.tar", inbox / "setup.py"
                package = [sys.executable, SCRIPTS / "package-native-neutral-successor.py",
                           "--target", target, "--out", archive, "--recipient-installer", setup]
                for role, original_path in original.items():
                    package.extend([f"--{role}-bin", original_path, f"--{role}-sha256", pins[role]])
                result = invoke(*package)
                self.assertEqual(result.returncode, 0, result.stderr)
                summary = json.loads(result.stdout)
                self.assertEqual(summary["installer_sha256"], pin(setup))
                self.assertEqual(summary["sha256"], pin(archive))
                self.assertEqual(archive.read_bytes(), raw)
                collision = package.copy()
                collision[collision.index("--out") + 1] = inbox / "must-not-remain.tar"
                self.assertEqual(invoke(*collision).returncode, 2)
                self.assertFalse((inbox / "must-not-remain.tar").exists())
                self.assertEqual(summary["installer_sha256"], pin(setup))
                path = d / "installed"
                env = {"PATH": "", "PYTHONDONTWRITEBYTECODE": "1"}
                def standalone(*args):
                    return subprocess.run(list(map(str, args)), cwd=inbox, env=env,
                                          capture_output=True, timeout=30, check=False)

                install = [sys.executable, "-I", setup, archive,
                           "--target", target, "--sha256", pin(archive)]
                self.assertEqual(sorted(x.name for x in inbox.iterdir()), ["recipient.tar", "setup.py"])
                inspect = standalone(*install)
                self.assertEqual(inspect.returncode, 0, inspect.stderr)
                summary = json.loads(inspect.stdout)
                self.assertFalse(summary["installed"] or path.exists())
                self.assertEqual(summary["operators"], pins)
                self.assertEqual(summary["schema"], "simumonde-neutral-successor-kit-v4")
                all_files = installer["validate_archive"](raw)
                for version in (1, 2, 3):
                    layout = installer[f"LAYOUT_V{version}"]
                    old_files = {name: all_files[name] for name in layout}
                    older = d / f"old-layout-{version}.tar"
                    older.write_bytes(installer["canonical_archive_for"](old_files, layout))
                    result = standalone(sys.executable, "-I", setup, older,
                                        "--target", target, "--sha256", pin(older))
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertEqual(json.loads(result.stdout)["schema"],
                                     f"simumonde-neutral-successor-kit-v{version}")
                for dependency in (installer["NATIVE_READBACK"],
                                   "scripts/receive-neutral-world-cut.py"):
                    orphan_tool = d / ("missing-" + Path(dependency).stem + ".tar")
                    missing = {name: mode for name, mode in installer["LAYOUT_V4"].items()
                               if name != dependency}
                    orphan_tool.write_bytes(installer["canonical_archive_for"](
                        {name: all_files[name] for name in missing}, missing))
                    rejected = standalone(sys.executable, "-I", setup, orphan_tool,
                                          "--target", target, "--sha256", pin(orphan_tool))
                    self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
                self.assertEqual(standalone(*install, "--sha256", "0" * 64, "--destination", path).returncode, 2)
                self.assertFalse(path.exists())
                malformed = d / "wrong-but-pinned.tar"
                # Tar readers may ignore trailing bytes; the exact canonical
                # recipient check must not ignore any of them, even with a new pin.
                malformed.write_bytes(raw + b"unreviewed append")
                rejected = standalone(sys.executable, "-I", setup,
                                  malformed, "--target", target, "--sha256", pin(malformed),
                                  "--destination", path)
                self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
                self.assertFalse(path.exists())
                published = standalone(*install, "--destination", path)
                self.assertEqual(published.returncode, 0, published.stderr)
                self.assertEqual(standalone(*install, "--destination", path).returncode, 2)
                nav, adm, scenario = (path / installer["BINARIES"][k]
                                      for k in ("navigation", "admission", "scenario"))
                operators = ["--navigation-bin", nav, "--admission-bin", adm, "--scenario-bin", scenario]
                recipient_scripts = path / "scripts"
                recipient_env = env
            base = [sys.executable, recipient_scripts / "receive-neutral-rng-successor.py", overlay,
                    "--overlay-sha256", pin(overlay), "--review-sha256", overlay_plan,
                    "--navigation-sha256", pin(nav), "--admission-sha256", pin(adm)]
            def receive(source, member, publish, good=True):
                cmd = [*base, source, "--parent-sha256", pin(source), "--component", member]
                def run_recipient(*args):
                    if recipient_env is None:
                        return invoke(*args)
                    return subprocess.run(list(map(str, args)), cwd=d, env=recipient_env,
                                          capture_output=True, timeout=30, check=False)

                plan = run_recipient(*cmd)
                self.assertEqual(plan.returncode, 0, plan.stderr)
                planned = json.loads(plan.stdout)
                self.assertFalse(planned["verified_against_genesis"] or planned["extracted"])
                received = run_recipient(*cmd, "--destination", publish, "--expect-inspection-sha256",
                                  hashlib.sha256(plan.stdout).hexdigest(), *operators)
                if good:
                    self.assertEqual(received.returncode, 0, received.stderr)
                    verified = json.loads(received.stdout)
                    self.assertTrue(verified["verified_against_genesis"] and verified["extracted"])
                    self.assertEqual(verified["generation"], 2)
                    self.assertEqual(verified["component_sha256"], pin(publish))
                else:
                    self.assertEqual((received.returncode, received.stdout), (2, b""))
                    self.assertFalse(publish.exists())
                return publish
            files = {k: receive(last, k, d / f"received-{k}")
                     for k in ("navigation", "admission", "rng-scenario")}
            inspection = invoke(nav, "status", files["navigation"])
            self.assertEqual(inspection.returncode, 0, inspection.stderr)
            self.assertEqual(int(inspection.stdout.splitlines()[1].split(b"\t")[5]),
                             receipt["navigation"]["to_tick"])
            registry = invoke(adm, "bundle-catalogue-json", files["admission"])
            self.assertEqual(registry.returncode, 0, registry.stderr)
            self.assertEqual(json.loads(registry.stdout)["revision"], receipt["admission"]["to_revision"])
            stepped = invoke(scenario, "advance-guarded", files["rng-scenario"], "recipient-independent", "100")
            self.assertEqual(stepped.returncode, 0, stepped.stderr)
            if expected_draws is not None:
                self.assertEqual(json.loads(stepped.stdout)["result"]["state"]["rng_state"], expected_draws[2])
            if installed:
                carrier = d / "received-checkpoints.tar"
                gather = [*base, last, "--parent-sha256", pin(last), "--component", "all"]
                inspected = invoke(*gather)
                self.assertEqual(inspected.returncode, 0, inspected.stderr)
                carried = invoke(*gather, "--destination", carrier, *operators,
                                 "--expect-inspection-sha256", hashlib.sha256(inspected.stdout).hexdigest())
                self.assertEqual(carried.returncode, 0, carried.stderr)
                encounter = json.loads(carried.stdout)
                self.assertTrue(encounter["verified_against_genesis"])
                original_carrier = carrier.read_bytes(), carrier.stat().st_mtime_ns
                # Isolate the consumer from the archive and all producer outputs.
                portable = inbox / "checkpoints.tar"
                portable.write_bytes(original_carrier[0])
                command = [sys.executable, "-I", recipient_scripts / "reopen-neutral-successor-carrier.py",
                           portable, "--carrier-sha256", pin(portable), "--successor-sha256", pin(last),
                           *operators, "--navigation-sha256", pin(nav), "--admission-sha256", pin(adm),
                           "--scenario-sha256", pin(scenario)]
                got = standalone(*command)
                self.assertEqual(got.returncode, 0, got.stderr)
                opened = json.loads(got.stdout)
                self.assertEqual(opened["members"], encounter["members"])
                self.assertEqual(opened["navigation"]["tick"], receipt["navigation"]["to_tick"])
                self.assertEqual(opened["admission"]["revision"], receipt["admission"]["to_revision"])
                self.assertEqual(opened["rng_scenario"]["tick"], 2)
                if expected_draws is not None:
                    self.assertEqual(opened["rng_scenario"]["rng_state"], expected_draws[1])
                self.assertTrue(opened["rng_scenario"]["advance_receipt_verified"])
                self.assertFalse(opened["replayed"] or opened["published"] or opened["world_state_migrated"])
                self.assertEqual(standalone(*command).stdout, got.stdout)
                for flag in ("--carrier-sha256", "--successor-sha256", "--scenario-sha256"):
                    wrong = command.copy()
                    wrong[wrong.index(flag) + 1] = "0" * 64
                    refused = standalone(*wrong)
                    self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                # A canonical, correctly repinned carrier is not enough if any
                # member cannot be reopened by its own native reader.
                decoder = runpy.run_path(str(SCRIPTS / "receive-neutral-rng-successor.py"))
                members, lineage, _ = decoder["decode_member_set"](portable.read_bytes(), pin(last))
                wrong_raw, _ = decoder["member_set_archive"](
                    members | {"admission": members["navigation"]}, lineage)
                mixed = inbox / "mixed.tar"
                mixed.write_bytes(wrong_raw)
                wrong = command.copy()
                wrong[3] = mixed
                wrong[wrong.index("--carrier-sha256") + 1] = pin(mixed)
                refused = standalone(*wrong)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertEqual((carrier.read_bytes(), carrier.stat().st_mtime_ns), original_carrier)
                self.assertEqual(portable.read_bytes(), original_carrier[0])
                fork_tool = recipient_scripts / "fork-neutral-carrier.py"
                unverified = [sys.executable, "-I", fork_tool, portable,
                              "--carrier-sha256", pin(portable), "--successor-sha256", pin(last),
                              "--navigation-sha256", pin(nav), "--admission-sha256", pin(adm),
                              "--scenario-sha256", pin(scenario)]
                plan = standalone(*unverified)
                self.assertEqual(plan.returncode, 0, plan.stderr)
                staged = [*unverified, *operators, "--expect-plan-sha256",
                          hashlib.sha256(plan.stdout).hexdigest()]
                preview = standalone(*staged)
                self.assertEqual(preview.returncode, 0, preview.stderr)
                result = json.loads(preview.stdout)
                self.assertFalse(result["published"])
                self.assertEqual(result["evidence"]["rng_scenario"]["tick"], 3)
                if expected_draws is not None:
                    self.assertEqual(result["evidence"]["rng_scenario"]["rng_state"], expected_draws[2])
                planned = d / "detached-fork"
                denied = standalone(*staged, "--publish", planned, "--expect-preview-sha256", "0" * 64)
                self.assertEqual((denied.returncode, denied.stdout, planned.exists()), (2, b"", False))
                publish = [*staged, "--publish", planned,
                           "--expect-preview-sha256", hashlib.sha256(preview.stdout).hexdigest()]
                done = standalone(*publish)
                self.assertEqual(done.returncode, 0, done.stderr)
                self.assertTrue(json.loads(done.stdout)["published"])
                self.assertEqual(pin(planned), result["fork_sha256"])
                refusal = standalone(*publish)
                self.assertEqual((refusal.returncode, refusal.stdout, pin(planned)),
                                 (2, b"", result["fork_sha256"]))
                inspection = [sys.executable, "-I", fork_tool, "--inspect-fork", planned,
                              "--fork-sha256", result["fork_sha256"]]
                destination = d / "forked-rng"
                exported = standalone(*inspection, "--extract", "rng-scenario", "--destination", destination)
                self.assertEqual(exported.returncode, 0, exported.stderr)
                self.assertEqual(pin(destination), result["output_sha256"]["rng-scenario"])
                fresh_status = json.loads(invoke(scenario, "status", destination).stdout)
                self.assertEqual(fresh_status["rng_state"], result["evidence"]["rng_scenario"]["rng_state"])
                self.assertEqual(fresh_status["tick"], 3)
                exact_destination = destination.read_bytes(), destination.stat().st_mtime_ns
                check_member = [*inspection, "--extract", "rng-scenario", "--verify-existing", destination]
                confirmed = standalone(*check_member)
                self.assertEqual(confirmed.returncode, 0, confirmed.stderr)
                check = json.loads(confirmed.stdout)
                self.assertEqual(check["existing_member_verified"], "rng-scenario")
                self.assertIsNone(check["extracted"])
                self.assertFalse(check["replayed"])
                wrong_member = standalone(*inspection, "--extract", "navigation", "--verify-existing", destination)
                self.assertEqual((wrong_member.returncode, wrong_member.stdout), (2, b""))
                self.assertEqual((destination.read_bytes(), destination.stat().st_mtime_ns), exact_destination)
                broken = d / "noncanonical-fork"
                broken.write_bytes(planned.read_bytes() + b"x")
                bad = standalone(*inspection[:4], broken, "--fork-sha256", pin(broken))
                self.assertEqual((bad.returncode, bad.stdout), (2, b""))
                self.assertEqual(portable.read_bytes(), original_carrier[0])
            receive(replaced, "navigation", d / "no-navigation", good=False)
            self.assertEqual(last.read_bytes(), last_bytes)
            self.assertEqual(overlay.read_bytes(), before)


    def test_historical_fractional_rate_is_kept_on_each_native_navigation_reopen(self):
        nav = Path(os.environ["SIMUMONDE_HISTORICAL_NAVIGATION_BIN"]).resolve()
        source_archive = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
        if NODE is None:
            self.skipTest("Node required for archive witness")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            if source_archive:
                archive = Path(source_archive)
                self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
                extracted = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
                x = invoke(NODE, "--input-type=module", "-e", """
                    import {World} from './src/core.mjs';
                    const source = new World(25,79);
                    for(let i=0;i<12;i++) source.step();
                    const imported = source.serialize();
                    imported.speed=2.75;
                    const world=World.deserialize(imported);
                    const save=world.serialize(),times=[];
                    for(let i=0;i<2;i++){world.step(0.1);times.push(world.time);}
                    process.stdout.write(JSON.stringify({save,times}));
                """, cwd=extracted)
                self.assertEqual(x.returncode,0,x.stderr)
                archived=json.loads(x.stdout)
                document, times=archived["save"], archived["times"]
            else:
                document=fixture()
                document["speed"]=2.75
                times=[document["time"] + 0.1*2.75*12]
                times.append(times[-1] + 0.1*2.75*12)
            source, state = folder/"saved.json", folder/"native"
            raw=json.dumps(document).encode("ascii")
            source.write_bytes(raw)
            projection=runpy.run_path(str(SCRIPTS/"migrate-pinned-legacy-navigation.py"))["project"]
            wire=projection(source,pin(source),None,None,None,None,layout="v0.4.126-base")
            accepted=invoke(nav,"seed",state,input=wire)
            self.assertEqual(accepted.returncode,0,accepted.stderr)
            for i,expected in enumerate(times,1):
                advanced=invoke(nav,"advance",state,f"historical-fractional-step-{i}","100")
                self.assertEqual(advanced.returncode,0,advanced.stderr)
                status=invoke(nav,"status",state)
                self.assertEqual(status.returncode,0,status.stderr)
                frame=status.stdout.splitlines()[1].split(b"\t")
                self.assertEqual(float(frame[4]),expected)
                self.assertEqual(float(frame[7]),2.75)
            prior=state.read_bytes()
            refused=invoke(nav,"speed","base",state,"unexpected-preset-change","2.75")
            self.assertNotEqual(refused.returncode,0)
            self.assertEqual((state.read_bytes(),source.read_bytes()),(prior,raw))

    def test_historical_paused_navigation_can_resume_explicitly_without_replaying_control(self):
        nav = Path(os.environ["SIMUMONDE_HISTORICAL_NAVIGATION_BIN"]).resolve()
        source_archive = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
        if NODE is None:
            self.skipTest("Node required for archive witness")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            if source_archive:
                archive = Path(source_archive)
                self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
                extracted = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
                x = invoke(NODE, "--input-type=module", "-e", """
                    import {World} from './src/core.mjs';
                    const source = new World(25,79);
                    for(let i=0;i<12;i++) source.step();
                    const imported = source.serialize();
                    imported.speed=2.75;
                    imported.paused=true;
                    const world=World.deserialize(imported);
                    const save=world.serialize();
                    world.step(0.1);
                    const frozen=world.time;
                    world.paused=false;
                    world.step(0.1);
                    process.stdout.write(JSON.stringify({save,frozen,resumed:world.time}));
                """, cwd=extracted)
                self.assertEqual(x.returncode,0,x.stderr)
                archived=json.loads(x.stdout)
                document, frozen, resumed=archived["save"], archived["frozen"], archived["resumed"]
            else:
                document=fixture()
                document.update(paused=True, speed=2.75)
                frozen=document["time"]
                resumed=frozen+0.1*2.75*12
            source, state = folder/"saved.json", folder/"native"
            raw=json.dumps(document).encode("ascii")
            source.write_bytes(raw)
            projection=runpy.run_path(str(SCRIPTS/"migrate-pinned-legacy-navigation.py"))["project"]
            wire=projection(source,pin(source),None,None,None,None,layout="v0.4.126-base")
            accepted=invoke(nav,"seed",state,input=wire)
            self.assertEqual(accepted.returncode,0,accepted.stderr)

            def cut():
                status=invoke(nav,"status",state)
                self.assertEqual(status.returncode,0,status.stderr)
                frame=status.stdout.splitlines()[1].split(b"\t")
                return float(frame[4]),int(frame[5]),frame[6]==b"1",float(frame[7])
            def issue(command,key,action):
                result=invoke(nav,command,"base",state,key,action)
                self.assertEqual(result.returncode,0,result.stderr)
                return json.loads(result.stdout)
            self.assertEqual(cut(),(frozen,document["tickCount"],True,2.75))
            advance=invoke(nav,"advance",state,"historical-frozen-tick","100")
            self.assertEqual(advance.returncode,0,advance.stderr)
            self.assertEqual(cut(),(frozen,document["tickCount"],True,2.75))
            key="historical-resume-request"
            before_issue=state.read_bytes()
            self.assertEqual(issue("pause-receipt",key,"resume")["outcome"],"unknown-or-evicted")
            self.assertEqual(state.read_bytes(),before_issue)
            applied=issue("set-paused",key,"resume")
            self.assertEqual((applied["outcome"],applied["current_paused"]),("applied",False))
            self.assertEqual(cut(),(frozen,document["tickCount"],False,2.75))
            changed=invoke(nav,"advance",state,"historical-explicit-tick","100")
            self.assertEqual(changed.returncode,0,changed.stderr)
            self.assertEqual(cut(),(resumed,document["tickCount"]+1,False,2.75))
            issue("set-paused","historical-pause-later","pause")
            before_check=state.read_bytes()
            self.assertEqual(issue("pause-receipt",key,"resume")["recorded_paused"],False)
            self.assertEqual(issue("pause-receipt",key,"pause")["outcome"],"conflict")
            previous=issue("set-paused",key,"resume")
            self.assertEqual((previous["outcome"],previous["recorded_paused"],previous["current_paused"]),
                             ("replayed",False,True))
            self.assertEqual((state.read_bytes(),source.read_bytes()),(before_check,raw))

    def test_exact_common_cut_delivers_independent_typed_members(self):
        self.check_cut(json.dumps(fixture()).encode("ascii"))

    def test_two_native_members_resume_twice_from_successive_joint_publications(self):
        self.check_successors(json.dumps(fixture()).encode("ascii"))

    @unittest.skipUnless(os.environ.get("SIMUMONDE_NEUTRAL_SCENARIO_BIN"),
                         "an independent core-only executable is required in the kit")
    def test_installed_pair_recipient_reopens_last_two_native_receipts_offline(self):
        self.check_successors(json.dumps(fixture()).encode("ascii"), installed_pair=True)

    def test_explicit_paused_joint_cut_resume_is_receipted_once(self):
        path = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
        if path and NODE:
            with tempfile.TemporaryDirectory() as work:
                source = Path(path)
                self.assertEqual(pin(source), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
                extracted = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](
                    source, Path(work))
                result = invoke(NODE, "--input-type=module", "-e", """
                    import {World} from './src/core.mjs';
                    const world=new World(4,79);
                    world.step();
                    world.paused=true;
                    process.stdout.write(JSON.stringify(world.serialize()));
                """, cwd=extracted)
                self.assertEqual(result.returncode, 0, result.stderr)
                raw = result.stdout
        else:
            raw = json.dumps({**fixture(), "paused": True}).encode("ascii")
        self.check_successors(raw, paused=True)

    def check_successors(self, raw, *, paused=False, installed_pair=False):
        nav = Path(os.environ["SIMUMONDE_HISTORICAL_NAVIGATION_BIN"]).resolve()
        adm = Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, root, first, second = [folder / x for x in ("source", "root", "first", "second")]
            source.write_bytes(raw)
            bin_args = ["--navigation-bin", nav, "--admission-bin", adm]
            pins = ["--navigation-sha256", pin(nav), "--admission-sha256", pin(adm)]
            review = [sys.executable, SCRIPTS / "review-neutral-world-cut.py", source,
                      "--source-sha256", pin(source), *bin_args, *pins, "--ttl-seconds", "1"]
            reviewed = invoke(*review)
            self.assertEqual(reviewed.returncode, 0, reviewed.stderr)
            review_pin = hashlib.sha256(reviewed.stdout).hexdigest()
            published = invoke(*review, "--publish", root, "--expect-review-sha256", review_pin)
            self.assertEqual(published.returncode, 0, published.stderr)
            original = root.read_bytes()
            last = None
            for generation, parent, out in ((1, root, first), (2, first, second)):
                before = parent.read_bytes()
                args = [sys.executable, SCRIPTS / "continue-neutral-world-cut.py", parent,
                        "--parent-sha256", pin(parent), "--original-review-sha256", review_pin, *pins]
                if generation == 1:
                    resume = [*args, "--resume-paused-navigation"]
                    offered = invoke(*(args if paused else resume))
                    self.assertEqual(offered.returncode, 0, offered.stderr)
                    denied = invoke(*(args if paused else resume), *bin_args,
                                    "--publish", out, "--expect-plan-sha256",
                                    hashlib.sha256(offered.stdout).hexdigest())
                    self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                    self.assertFalse(out.exists())
                    if paused:
                        args = resume
                else:
                    twice = invoke(*args, "--resume-paused-navigation")
                    self.assertEqual((twice.returncode, twice.stdout), (2, b""))
                prepared = invoke(*args)
                self.assertEqual(prepared.returncode, 0, prepared.stderr)
                plan = json.loads(prepared.stdout)
                self.assertEqual("resume_paused_navigation" in plan, paused and generation == 1)
                self.assertEqual((plan["generation"], plan["parent_sha256"]), (generation, pin(parent)))
                wanted = hashlib.sha256(prepared.stdout).hexdigest()
                denied = invoke(*args, *bin_args, "--publish", out, "--expect-plan-sha256", "9" * 64)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertFalse(out.exists())
                denied = invoke(*args, "--navigation-bin", nav, "--admission-bin", nav, "--publish", out,
                                "--expect-plan-sha256", wanted)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertFalse(out.exists())
                resumed = invoke(*args, *bin_args, "--publish", out, "--expect-plan-sha256", wanted)
                self.assertEqual(resumed.returncode, 0, resumed.stderr)
                result = json.loads(resumed.stdout)
                self.assertEqual(result["successor_sha256"], pin(out))
                receipts = result["independent_step_receipts"]
                self.assertEqual(receipts["navigation"]["to_tick"] - receipts["navigation"]["from_tick"], 1)
                self.assertEqual(receipts["navigation"].get("explicit_resume_receipt"),
                                 "matched" if paused and generation == 1 else None)
                self.assertEqual(receipts["admission"]["to_tick"], generation)
                self.assertEqual(receipts["admission"]["to_revision"], generation)
                self.assertFalse(result["shared_live_state"])
                copy = out.read_bytes()
                self.assertEqual(invoke(*args, *bin_args, "--publish", out,
                                        "--expect-plan-sha256", wanted).returncode, 2)
                self.assertEqual(out.read_bytes(), copy)
                self.assertEqual(parent.read_bytes(), before)
                verify = [sys.executable, SCRIPTS / "receive-neutral-successor-member.py",
                          out, "--successor-sha256", pin(out), "--original-review-sha256",
                          review_pin, *pins, "--verify-both", *bin_args]
                before_read = (out.stat().st_mtime_ns, set(folder.iterdir()))
                paired = invoke(*verify)
                self.assertEqual((paired.returncode, paired.stderr), (0, b""))
                proof = json.loads(paired.stdout)
                self.assertTrue(proof["typed_readback_verified"])
                self.assertEqual(proof["independent_step_receipts"], receipts)
                self.assertEqual(proof["generation"], generation)
                self.assertFalse(any(proof[k] for k in ("published", "replayed", "shared_live_state")))
                self.assertEqual((out.read_bytes(), out.stat().st_mtime_ns, set(folder.iterdir())),
                                 (copy, *before_read))
                refused = invoke(*verify, "--publish", folder / "must-not-write")
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                if generation == 2:
                    # An earlier admission member is valid by itself and can be
                    # rewrapped under a self-consistent header. It is not the
                    # admitted generation 2 frontier or the receipt of this plan.
                    step = runpy.run_path(str(SCRIPTS / "continue-neutral-world-cut.py"))
                    ops = {"navigation": pin(nav), "admission": pin(adm)}
                    _, prior_members, _ = step["decode_successor"](before, review_pin, ops)
                    plan, current, expected = step["decode_successor"](copy, review_pin, ops)
                    foreign = folder / "foreign-advanced-pair"
                    foreign.write_bytes(step["encode"](plan, {
                        **current, "admission": prior_members["admission"],
                    }, expected))
                    mismatched = verify.copy()
                    mismatched[2] = foreign
                    mismatched[4] = pin(foreign)
                    refused = invoke(*mismatched)
                    self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                    self.assertEqual(pin(foreign), mismatched[4])
                    self.assertFalse((folder / "must-not-write").exists())
                last = result
            corrupt = folder / "corrupt"
            raw_second = second.read_bytes()
            corrupt.write_bytes(raw_second[:-1] + bytes([raw_second[-1] ^ 1]))
            stale = invoke(sys.executable, SCRIPTS / "continue-neutral-world-cut.py", corrupt,
                           "--parent-sha256", pin(corrupt), "--original-review-sha256", review_pin, *pins)
            self.assertEqual((stale.returncode, stale.stdout), (2, b""))
            self.assertEqual(root.read_bytes(), original)
            self.assertEqual(source.read_bytes(), raw)
            if installed_pair:
                self.check_installed_pair_recipient(folder, second, review_pin, nav, adm, last)
            return last

    def check_installed_pair_recipient(self, folder, successor, review_pin, nav, adm, last):
        import platform
        scenario = Path(os.environ["SIMUMONDE_NEUTRAL_SCENARIO_BIN"]).resolve()
        target = f"{platform.machine()}-unknown-linux-gnu"
        tools = {"navigation": nav, "admission": adm, "scenario": scenario}
        pins = {role: pin(binary) for role, binary in tools.items()}
        kit = runpy.run_path(str(SCRIPTS / "package-native-neutral-successor.py"))
        expected_archive = kit["build"](target, tools, pins, pair_receipt=True)
        self.assertEqual(kit["build"](target, tools, pins, pair_receipt=True), expected_archive)
        inbox = folder / "offline inbox"
        inbox.mkdir()
        archive, installer = inbox / "kit.tar", inbox / "installer.py"
        build = [sys.executable, "-I", SCRIPTS / "package-native-neutral-successor.py",
                 "--pair-receipt", "--target", target, "--out", archive,
                 "--recipient-installer", installer]
        for role, binary in tools.items():
            build.extend([f"--{role}-bin", binary, f"--{role}-sha256", pins[role]])
        packed = invoke(*build)
        self.assertEqual((packed.returncode, packed.stderr), (0, b""))
        self.assertEqual(json.loads(packed.stdout)["installer_sha256"], pin(installer))
        self.assertEqual(archive.read_bytes(), expected_archive)
        handoff = inbox / "existing-successor.bin"
        handoff.write_bytes(successor.read_bytes())
        accepted = inbox / "installed"
        independent = lambda *args: subprocess.run(
            list(map(str, args)), cwd=inbox, env={"PATH": "", "PYTHONDONTWRITEBYTECODE": "1"},
            capture_output=True, timeout=30, check=False,
        )
        installed = independent(sys.executable, "-I", installer, archive,
                                "--sha256", pin(archive), "--target", target, "--destination", accepted)
        self.assertEqual((installed.returncode, installed.stderr), (0, b""))
        self.assertEqual(json.loads(installed.stdout)["schema"], "simumonde-neutral-successor-kit-v6")
        self.assertNotIn("source", {p.name for p in inbox.iterdir()})
        before = (handoff.read_bytes(), handoff.stat().st_mtime_ns, tuple(sorted(inbox.iterdir())))
        tool = accepted / "scripts" / "receive-neutral-successor-member.py"
        native = accepted / "bin"
        reply = independent(
            sys.executable, "-I", tool, handoff, "--successor-sha256", pin(handoff),
            "--original-review-sha256", review_pin, "--verify-both",
            "--navigation-bin", native / "simumonde-historical-navigation", "--navigation-sha256", pins["navigation"],
            "--admission-bin", native / "simumonde-admission-map", "--admission-sha256", pins["admission"],
        )
        self.assertEqual((reply.returncode, reply.stderr), (0, b""))
        verified = json.loads(reply.stdout)
        self.assertEqual(verified["independent_step_receipts"], last["independent_step_receipts"])
        self.assertEqual(verified["successor_sha256"], last["successor_sha256"])
        self.assertTrue(verified["typed_readback_verified"])
        self.assertFalse(verified["published"] or verified["replayed"])
        self.assertEqual((handoff.read_bytes(), handoff.stat().st_mtime_ns, tuple(sorted(inbox.iterdir()))), before)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_first_tick_delivers_independent_typed_members(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            archive=Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive),"0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            support=runpy.run_path(str(SCRIPTS/"verify-reference-browser.py"))
            ref=support["extract_reference"](archive,folder)
            saved=invoke(NODE,"--input-type=module","-e","""
                import {World} from './src/core.mjs';
                import assert from 'node:assert/strict';
                const world = new World(4,79);
                world.step();
                assert.equal(world.time,28801.2);
                process.stdout.write(JSON.stringify(world.serialize()));
            """,cwd=ref)
            self.assertEqual(saved.returncode,0,saved.stderr)
            self.check_cut(saved.stdout)
            proof = self.check_successors(saved.stdout)
            self.assertEqual(proof["generation"], 2)
            self.assertEqual(proof["independent_step_receipts"]["navigation"]["to_tick"], 3)

    def test_pair_readback_accepts_two_typed_members_or_no_receipt(self):
        self.check_cut(json.dumps(fixture()).encode("ascii"))

    def check_cut(self,raw):
        navigation=Path(os.environ["SIMUMONDE_HISTORICAL_NAVIGATION_BIN"]).resolve()
        admission=Path(os.environ["SIMUMONDE_NEUTRAL_ADMISSION_MAP_BIN"]).resolve()
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            source,cut,output=(folder/name for name in ("source.json","neutral.cut","selected.bin"))
            source.write_bytes(raw)
            review=[sys.executable,SCRIPTS/"review-neutral-world-cut.py",source,"--source-sha256",pin(source),
                    "--navigation-bin",navigation,"--navigation-sha256",pin(navigation),
                    "--admission-bin",admission,"--admission-sha256",pin(admission),"--ttl-seconds","1"]
            companion=source.with_name(source.name+".journal")
            companion.write_bytes(b"")
            detached=invoke(*review)
            self.assertEqual((detached.returncode,detached.stdout),(2,b""))
            self.assertEqual(set(folder.iterdir()),{source,companion})
            companion.unlink()
            prepared=invoke(*review)
            self.assertEqual(prepared.returncode,0,prepared.stderr)
            digest=hashlib.sha256(prepared.stdout).hexdigest()
            plan=json.loads(prepared.stdout)
            self.assertEqual(plan["navigation"]["source"],plan["admission"]["source"])
            self.assertEqual(plan["navigation"]["population"],plan["admission"]["residents"])
            self.assertFalse(plan["shared_live_state"])
            self.assertEqual(set(folder.iterdir()),{source})
            refused=invoke(*review,"--publish",cut,"--expect-review-sha256","1"*64)
            self.assertEqual((refused.returncode,refused.stdout),(2,b""))
            self.assertFalse(cut.exists())
            committed=invoke(*review,"--publish",cut,"--expect-review-sha256",digest)
            self.assertEqual(committed.returncode,0,committed.stderr)
            committed_bytes=cut.read_bytes()
            pair = [sys.executable, SCRIPTS / "receive-neutral-world-cut.py", cut,
                    "--bundle-sha256", pin(cut), "--expect-review-sha256", digest, "--verify-both",
                    "--navigation-bin", navigation, "--navigation-sha256", pin(navigation),
                    "--admission-bin", admission, "--admission-sha256", pin(admission)]
            result = invoke(*pair)
            self.assertEqual((result.returncode, result.stderr), (0, b""))
            pair_receipt = json.loads(result.stdout)
            self.assertEqual(pair_receipt["schema"], "simumonde-neutral-world-cut-pair-verification-v1")
            self.assertEqual(pair_receipt["origin_seconds_f64_be"],
                             struct.pack(">d", plan["admission"]["origin_seconds"]).hex())
            self.assertEqual(pair_receipt["review_sha256"], digest)
            self.assertEqual(pair_receipt["bundle_sha256"], pin(cut))
            self.assertTrue(pair_receipt["typed_readback_verified"])
            self.assertFalse(any(pair_receipt[key] for key in
                                 ("published", "shared_live_state", "world_state_migrated")))
            self.assertEqual(invoke(*pair).stdout, result.stdout)
            denied = invoke(*pair, "--publish", output)
            self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            self.assertFalse(output.exists())
            # Re-pin a different bundle after refreshing the outer member digest.
            # The second typed reader, not the bundle digest, must refuse it.
            parts = runpy.run_path(str(SCRIPTS / "receive-neutral-world-cut.py"))
            magic = parts["TOOLS"]["MAGIC"]
            offset = len(magic) + 12
            header_len, nav_len, adm_len = struct.unpack_from("<III", committed_bytes, len(magic))
            header = json.loads(committed_bytes[offset:offset + header_len])
            payload = committed_bytes[offset + header_len:]
            self.assertEqual(len(payload), nav_len + adm_len)
            damaged = payload[nav_len:-1] + bytes([payload[-1] ^ 1])
            header["members"]["admission"]["sha256"] = hashlib.sha256(damaged).hexdigest()
            new_header = parts["wire"](header)
            invalid = folder / "rejected-both.cut"
            invalid.write_bytes(magic + struct.pack("<III", len(new_header), nav_len, adm_len)
                                + new_header + payload[:nav_len] + damaged)
            wrong = pair.copy()
            wrong[2] = invalid
            wrong[wrong.index("--bundle-sha256")+1] = pin(invalid)
            before_invalid = invalid.read_bytes()
            denied = invoke(*wrong)
            self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            self.assertEqual(invalid.read_bytes(), before_invalid)
            self.assertEqual(cut.read_bytes(), committed_bytes)
            invalid.unlink()
            self.assertEqual(set(folder.iterdir()), {source, cut})
            recovered = {}
            for component,tool in (("navigation",navigation),("admission",admission)):
                recv=[sys.executable,SCRIPTS/"receive-neutral-world-cut.py",cut,"--bundle-sha256",pin(cut),
                      "--expect-review-sha256",digest,"--component",component,"--native-bin",tool,
                      "--native-sha256",pin(tool)]
                inspect=invoke(*recv)
                self.assertEqual(inspect.returncode,0,inspect.stderr)
                inspected=json.loads(inspect.stdout)
                self.assertTrue(inspected["typed_readback_verified"])
                self.assertFalse(inspected["published"])
                received=invoke(*recv,"--publish",output)
                self.assertEqual(received.returncode,0,received.stderr)
                self.assertEqual(pin(output),inspected["component_sha256"])
                denied=invoke(*recv,"--publish",output)
                self.assertEqual((denied.returncode,denied.stdout),(2,b""))
                self.assertEqual(pin(output),inspected["component_sha256"])
                member = folder / f"{component}.bin"
                output.rename(member)
                recovered[component] = member
            nav_path, adm_path = recovered["navigation"], recovered["admission"]
            options = ["--verify-existing-navigation", nav_path, "--verify-existing-admission", adm_path]
            nav_bytes, adm_bytes = nav_path.read_bytes(), adm_path.read_bytes()
            identities = {path: path.stat().st_mtime_ns for path in (nav_path, adm_path, cut, source)}
            checked = invoke(*pair, *options)
            self.assertEqual((checked.returncode, checked.stderr), (0, b""))
            self.assertEqual(json.loads(checked.stdout), {**pair_receipt, "existing_members_verified": True})
            self.assertEqual(invoke(*pair, *options).stdout, checked.stdout)
            self.assertEqual({path: path.stat().st_mtime_ns for path in identities}, identities)
            for extra in (options[:2], options + ["--publish", output],
                          [options[0], adm_path, options[2], nav_path],
                          [options[0], nav_path, options[2], nav_path]):
                denied = invoke(*pair, *extra)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            # Replace the second file with identical bytes during the typed readbacks.
            # Equality of contents alone must not certify the old path set.
            from unittest.mock import patch
            from types import SimpleNamespace
            replacement = folder / "replacement.bin"
            replacement.write_bytes(adm_bytes)
            def substitute_if_admission(review, body, name, binary, digest):
                if name == "admission":
                    replacement.replace(adm_path)
            sample = SimpleNamespace(
                bundle=cut, bundle_sha256=pin(cut), expect_review_sha256=digest,
                navigation_bin=navigation, navigation_sha256=pin(navigation),
                admission_bin=admission, admission_sha256=pin(admission),
                verify_existing_navigation=nav_path, verify_existing_admission=adm_path,
            )
            fn = parts["verify_both"]
            with patch.dict(fn.__globals__, {"verify_member": substitute_if_admission}):
                with self.assertRaises(ValueError):
                    fn(sample)
            self.assertEqual((nav_path.read_bytes(), adm_path.read_bytes()), (nav_bytes, adm_bytes))
            stale = adm_bytes[:-1] + bytes([adm_bytes[-1] ^ 1])
            adm_path.write_bytes(stale)
            denied = invoke(*pair, *options)
            self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            self.assertEqual((nav_path.read_bytes(), adm_path.read_bytes()), (nav_bytes, stale))
            self.assertFalse(output.exists())
            nav_path.unlink()
            adm_path.unlink()
            cut.write_bytes(committed_bytes[:-1]+bytes([committed_bytes[-1]^1]))
            recv[recv.index("--bundle-sha256")+1]=pin(cut)
            denied=invoke(*recv,"--publish",output)
            self.assertEqual((denied.returncode,denied.stdout),(2,b""))
            self.assertFalse(output.exists())
            self.assertEqual(source.read_bytes(),raw)


class NavigationProjection(unittest.TestCase):
    def test_early_stationary_projection_is_explicit_and_never_drops_ambiguous_columns(self):
        reader = runpy.run_path(str(SCRIPTS / "legacy-source-reader.py"))
        normalize = runpy.run_path(str(SCRIPT))["route_free_arrays"]
        for version in (1, 2):
            doc = fixture()
            doc["v"] = version
            fields = reader["CLASSIC_COLUMNS"] | (reader["SOCIAL_COLUMNS"] if version == 2 else set())
            arrays = {key: value for key, value in doc["arrays"].items() if key in fields}
            arrays.update(goalX=list(arrays["x"]), goalY=list(arrays["y"]), state=[0, 0, 0])
            doc["arrays"] = arrays
            normalized = normalize(doc, reader, version)
            self.assertEqual(normalized["routeNodes"], [0] * 36)
            self.assertEqual(normalized["lastUpdate"],
                             [doc["time"]] * 3 if version == 1 else arrays["lastUpdate"])
            for invalid in (
                doc | {"v": 3},
                doc | {"commandReceipts": []},
                doc | {"arrays": arrays | {"routeCount": [0, 0, 0]}},
                doc | {"arrays": arrays | {"state": [1, 0, 0]}},
                doc | {"arrays": arrays | {"goalX": [arrays["x"][0] + 1, *arrays["x"][1:]]}},
            ):
                with self.assertRaises(ValueError):
                    normalize(invalid, reader, version)

        closed = v2_road_fixture()
        self.assertEqual(reader["navigation_closure_pairs"](closed["closedRoads"]), [(0, 1)])
        self.assertEqual(reader["stationary_early_navigation_blockers"](closed, 2, reader_road_cut=True), [])
        with self.assertRaises(ValueError):
            normalize(closed, reader, 2, reader_motion=True)
        for changed in (
            {"closedRoads": []}, {"closedRoads": [1, 1]}, {"closedRoads": [2]},
            {"closedRoads": [True]}, {"capacityOverrides": [["farm", 1]]},
            {"admissionWaiting": [["market", [[1, 28800]]]]},
        ):
            with self.assertRaises(ValueError):
                normalize(closed | changed, reader, 2, reader_road_cut=True)

    def test_all_early_profiles_refuse_uncatalogued_top_level_state(self):
        reader = runpy.run_path(str(SCRIPTS / "legacy-source-reader.py"))
        road = v2_road_fixture()
        stationary = fixture()
        known = reader["CLASSIC_COLUMNS"] | reader["SOCIAL_COLUMNS"]
        arrays = {key: value for key, value in stationary["arrays"].items() if key in known}
        arrays.update(goalX=list(arrays["x"]), goalY=list(arrays["y"]), state=[0, 0, 0])
        stationary.update(v=2, arrays=arrays, closedRoads=[])
        v1 = stationary | {"v": 1, "arrays": {
            key: value for key, value in arrays.items() if key in reader["CLASSIC_COLUMNS"]}}
        motion = road | {"closedRoads": []}
        joint = road | {"capacityOverrides": [["market", 2]],
                        "admissionWaiting": [["market", [[1, 28800]]]]}
        for source, options in [
            (v1, {}),
            (stationary, {}),
            (motion, {"reader_motion": True}),
            (road, {"reader_road_cut": True}),
            (joint, {"reader_road_admission_cut": True}),
        ]:
            with self.subTest(version=source["v"], options=options):
                classify = reader["stationary_early_navigation_blockers"]
                self.assertEqual(classify(source, source["v"], **options), [])
                self.assertEqual(classify(source | {"UNREVIEWED": {"field": 1}},
                                          source["v"], **options),
                                 ["unrecognized-historical-world-field"])

    def test_base_navigation_projection_refuses_ambiguous_routes_and_profiles(self):
        with tempfile.TemporaryDirectory() as work:
            source = Path(work) / "frozen.json"
            doc = fixture()
            source.write_text(json.dumps(doc))
            positive = project(source)
            self.assertEqual(positive.returncode, 0, positive.stderr)
            self.assertIn(b"cut\tbase\t3\t73\t28801\t3\t0\t2\tnuageux", positive.stdout)
            self.assertIn(b"closed\t0\t1\nlimit\tmarket\t1\n", positive.stdout)
            self.assertIn(b"wait\tmarket\t2\t28800\t28800\nwait\tmarket\t1\t28800.5\t28801\n", positive.stdout)
            for speed in (0.25, 0.5, 0.75, 2.75, 7.999):
                source.write_text(json.dumps(doc | {"speed": speed}))
                slow = project(source)
                self.assertEqual(slow.returncode, 0, slow.stderr)
                self.assertIn(f"cut\tbase\t3\t73\t28801\t3\t0\t{speed}\tnuageux\t0\t0\n".encode(), slow.stdout)
            for changed in (
                {"speed": 0.249}, {"speed": 8.001}, {"speed": True}, {"speed": "0.75"},
                {"centralSuspended": True},
                {"activeMod": {"name": "unknown"}}, {"extraMarketAccounts": [{}]},
                {"activeMod": None, "modName": "", "farmYield": 1.5},
                {"activeMod": None, "modName": "legacy shorthand", "farmYield": 1},
                {"closedRoads": [1, 1]}, {"closedRoads": [2]},
                {"arrays": doc["arrays"] | {"routeCount": [13, 0, 0]}},
                {"arrays": doc["arrays"] | {"agentIds": [1, 3, 3]}},
                {"commandReceipts": [["sensitive-command-001", "f" * 64, {"ok": True}]]},
            ):
                source.write_text(json.dumps(doc | changed))
                denied = project(source)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                self.assertNotIn(source.name.encode(), denied.stderr)
            self.assertEqual(project(source, trusted="0" * 64).returncode, 2)


@unittest.skipUnless(sys.platform.startswith("linux") and os.environ.get("SIMUMONDE_HISTORICAL_NAVIGATION_BIN"),
                     "actual standalone native Linux navigation binary required")
class NativeNavigationHandoff(unittest.TestCase):
    def binary(self):
        return Path(os.environ["SIMUMONDE_HISTORICAL_NAVIGATION_BIN"]).resolve()

    def published(self, source, destination):
        binary = self.binary()
        return project(source, "--publish", destination, "--native-bin", binary, "--native-sha256", pin(binary))

    def test_v2_road_cut_requires_its_own_exact_review_before_publication(self):
        reader = runpy.run_path(str(SCRIPTS / "legacy-source-reader.py"))
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "moving-road-v2", folder / "native"
            doc = v2_road_fixture()
            raw = json.dumps(doc).encode()
            source.write_bytes(raw)
            binary = self.binary()
            args = ("--native-bin", binary, "--native-sha256", pin(binary))
            scope = ("--early-v2-reader-road-cut", *args)
            report = invoke(sys.executable, SCRIPTS / "import-legacy-economy.py", source,
                            "--classify-legacy-source")
            self.assertEqual(report.returncode, 0, report.stderr)
            self.assertIn(b"candidate_v2_reader_road_cut", report.stdout)
            self.assertEqual(project(source, "--early-v2-reader-motion", *args,
                                     "--preflight-exact-source").returncode, 2)
            review = project(source, *scope, "--preflight-exact-source")
            self.assertEqual(review.returncode, 0, review.stderr)
            described = json.loads(review.stdout)
            self.assertIs(described["source"]["closed_roads_from_v2_reader"], True)
            self.assertEqual(described["closed_roads"], 1)
            trust = ("--expect-source-plan-sha256", hashlib.sha256(review.stdout).hexdigest())
            self.assertEqual(project(source, *scope, "--publish", native).returncode, 2)
            self.assertFalse(native.exists())
            exact = project(source, *scope, *trust, "--publish", native)
            self.assertEqual(exact.returncode, 0, exact.stderr)
            self.assertIn(b"closed\t0\t1\n", exact.stdout)
            saved = native.read_bytes()
            self.assertEqual(project(source, *scope, *trust, "--verify-existing", native).returncode, 0)
            source.write_bytes(raw + bytes([10]))
            self.assertEqual(project(source, *scope, *trust, "--verify-existing", native).returncode, 2)
            self.assertEqual(native.read_bytes(), saved)
            source.write_bytes(raw)
            self.assertEqual(project(source, *scope, *trust, "--publish", native).returncode, 2)
            newer = folder / "equivalent-v3"
            v3 = doc | {"v": 3, "arrays": runpy.run_path(str(SCRIPT))["route_free_arrays"](
                doc, reader, 2, reader_road_cut=True)}
            newer.write_text(json.dumps(v3))
            second = folder / "second"
            self.assertEqual(self.published(newer, second).returncode, 0)
            self.assertEqual(second.read_bytes(), saved)

    def test_travel_review_binds_exact_source_schedule_and_candidate_without_writes(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "moving-road-v2", folder / "candidate"
            original = json.dumps(v2_road_fixture()).encode()
            source.write_bytes(original)
            binary = self.binary()
            args = ("--early-v2-reader-road-cut", "--native-bin", binary, "--native-sha256", pin(binary))
            plan = project(source, *args, "--preflight-exact-source")
            self.assertEqual(plan.returncode, 0, plan.stderr)
            binding = (*args, "--expect-source-plan-sha256", hashlib.sha256(plan.stdout).hexdigest(),
                       "--resident-id", "1")
            elapsed = ("--elapsed-ms", "25,975")
            trace = project(source, *binding, *elapsed, "--preview-travel")
            self.assertEqual(trace.returncode, 0, trace.stderr)
            report = project(source, *binding, *elapsed, "--review-travel")
            self.assertEqual(report.returncode, 0, report.stderr)
            summary = json.loads(report.stdout)
            self.assertEqual(summary["elapsed_ms"], [25, 975])
            self.assertEqual(summary["samples"], 3)
            self.assertEqual(summary["preview_sha256"], hashlib.sha256(trace.stdout).hexdigest())
            self.assertIs(summary["published"], False)
            self.assertEqual(set(folder.iterdir()), {source})
            for bad in [("--elapsed-ms", "025,975"), ("--elapsed-ms", "25,1001")]:
                denied = project(source, *binding, *bad, "--review-travel")
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            signoff = ("--verify-travel", native, "--expect-travel-review-sha256",
                       hashlib.sha256(report.stdout).hexdigest())
            self.assertEqual(project(source, *binding, *elapsed, *signoff).returncode, 2)
            pub = project(source, *binding[:-2], "--publish", native)
            self.assertEqual(pub.returncode, 0, pub.stderr)
            for i, t in enumerate(("25", "975")):
                moved = invoke(binary, "advance", native, f"source-travel-test-{i}", t)
                self.assertEqual(moved.returncode, 0, moved.stderr)
            expected = native.read_bytes()
            good = project(source, *binding, *elapsed, *signoff)
            self.assertEqual(good.returncode, 0, good.stderr)
            self.assertIs(json.loads(good.stdout)["written"], False)
            for changed in [("--elapsed-ms", "1000"), ("--elapsed-ms", "25,975,0")]:
                denied = project(source, *binding, *changed, *signoff)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            source.write_bytes(original + b"\n")
            self.assertEqual(project(source, *binding, *elapsed, *signoff).returncode, 2)
            self.assertEqual(native.read_bytes(), expected)
            source.write_bytes(original)
            self.assertEqual(invoke(binary, "advance", native, "source-travel-extra-debt", "25").returncode, 0)
            drift = native.read_bytes()
            denied = project(source, *binding, *elapsed, *signoff)
            self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            self.assertEqual(native.read_bytes(), drift)
            self.assertEqual(source.read_bytes(), original)

    def test_pinned_verifier_recognizes_seed_without_a_write_and_rejects_drift(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "native"
            source.write_text(json.dumps(fixture()))
            self.assertEqual(self.published(source, native).returncode, 0)
            binary = self.binary()
            args = ("--native-bin", binary, "--native-sha256", pin(binary))
            plan = project(source, "--preflight", *args)
            self.assertEqual(plan.returncode, 0, plan.stderr)
            expected = hashlib.sha256(plan.stdout).hexdigest()
            before = native.read_bytes()
            good = project(source, "--verify-existing", native, *args, "--expect-plan-sha256", expected)
            self.assertEqual(good.returncode, 0, good.stderr)
            self.assertEqual(json.loads(good.stdout)["checkpoint_bytes"], len(before))
            self.assertFalse(json.loads(good.stdout)["written"])
            for wrong in ("0" * 64, expected.upper()):
                denied = project(source, "--verify-existing", native, *args, "--expect-plan-sha256", wrong)
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            self.assertEqual(native.read_bytes(), before)
            missing = folder / "missing"
            denied = project(source, "--verify-existing", missing, *args)
            self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            self.assertFalse(missing.exists())

    def test_native_navigation_publishes_all_or_none_and_stays_receipted(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "navigation.bin"
            doc = fixture()
            # A syntactically valid projection can still fail receiving
            # validation: slot zero is already inside the queued rectangle.
            bad = doc | {"admissionWaiting": [["market", [[0, 28800]]]]}
            source.write_text(json.dumps(bad))
            self.assertEqual(project(source).returncode, 0)
            refused = self.published(source, native)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertEqual(set(folder.iterdir()), {source})
            source.write_text(json.dumps(doc))
            original = source.read_bytes()
            result = self.published(source, native)
            self.assertEqual(result.returncode, 0, result.stderr)
            before = native.read_bytes()
            self.assertEqual(stat.S_IMODE(native.stat().st_mode), 0o600)
            self.assertEqual(invoke(self.binary(), "status", native).stdout, result.stdout)
            self.assertEqual(self.published(source, native).returncode, 2)
            self.assertEqual(native.read_bytes(), before)
            first = invoke(self.binary(), "advance", native, "historical-cut-001", "100")
            self.assertEqual(first.returncode, 0, first.stderr)
            self.assertIn(b"receipt\tapplied\t4\t1\n", first.stdout)
            advanced = native.read_bytes()
            self.assertNotEqual(advanced, before)
            replay = invoke(self.binary(), "advance", native, "historical-cut-001", "100")
            self.assertEqual(replay.returncode, 0, replay.stderr)
            self.assertIn(b"receipt\treplayed\t4\t1\n", replay.stdout)
            self.assertEqual(native.read_bytes(), advanced)
            backup = folder / "backup.bin"
            copied = invoke(self.binary(), "backup", native, backup)
            self.assertEqual(copied.returncode, 0, copied.stderr)
            self.assertEqual(backup.read_bytes(), advanced)
            self.assertNotEqual(invoke(self.binary(), "backup", native, backup).returncode, 0)
            retry = invoke(self.binary(), "advance", backup, "historical-cut-001", "100")
            self.assertEqual(retry.returncode, 0, retry.stderr)
            self.assertIn(b"receipt\treplayed\t4\t1\n", retry.stdout)
            self.assertEqual(backup.read_bytes(), advanced)
            another = invoke(self.binary(), "advance", backup, "historical-cut-002", "100")
            self.assertEqual(another.returncode, 0, another.stderr)
            self.assertNotEqual(backup.read_bytes(), advanced)
            self.assertEqual(native.read_bytes(), advanced)
            self.assertEqual(source.read_bytes(), original)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_early_reader_to_exact_stationary_native_seed(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const w=new World(4,73);
                w.step();
                const current=w.serialize();
                for(let i=0;i<4;i++){
                    current.arrays.goalX[i]=current.arrays.x[i];
                    current.arrays.goalY[i]=current.arrays.y[i];
                    current.arrays.state[i]=0;
                    current.arrays.lastUpdate[i]=current.time-1;
                }
                for(const version of [1,2]){
                    const early=structuredClone(current);
                    early.v=version;
                    for(const k of ['routeCount','routeCursor','routeNodes','workSeconds']) delete early.arrays[k];
                    if(version===1)for(const k of ['homeX','homeY','social','activity','nextDecision',
                        'lastUpdate','employer','hungerAcc','energyAcc','socialAcc'])delete early.arrays[k];
                    const upgraded=World.deserialize(early).serialize();
                    assert(upgraded.arrays.routeCount.every(v=>v===0));
                    assert(upgraded.arrays.lastUpdate.every(v=>v===(version===1?current.time:current.time-1)));
                    await writeFile('early'+version+'.json',JSON.stringify(early));
                    await writeFile('upgraded'+version+'.json',JSON.stringify(upgraded));
                }
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            binary = self.binary()
            for version in (1, 2):
                with self.subTest(version=version):
                    source, upgraded = ref / f"early{version}.json", ref / f"upgraded{version}.json"
                    original = source.read_bytes()
                    native, expected = folder / f"early{version}.bin", folder / f"upgraded{version}.bin"
                    options = ("--early-route-free-version", str(version), "--native-bin", binary,
                               "--native-sha256", pin(binary))
                    self.assertEqual(project(source).returncode, 2)
                    self.assertEqual(project(source, *options, "--publish", native).returncode, 2)
                    self.assertFalse(native.exists())
                    review = project(source, *options, "--preflight-exact-source")
                    self.assertEqual(review.returncode, 0, review.stderr)
                    reviewed = ("--expect-source-plan-sha256", hashlib.sha256(review.stdout).hexdigest())
                    published = project(source, *options, *reviewed, "--publish", native)
                    self.assertEqual(published.returncode, 0, published.stderr)
                    self.assertEqual(self.published(upgraded, expected).returncode, 0)
                    self.assertEqual(native.read_bytes(), expected.read_bytes())
                    before = native.read_bytes()
                    verified = project(source, *options, *reviewed, "--verify-existing", native)
                    self.assertEqual(verified.returncode, 0, verified.stderr)
                    self.assertEqual(native.read_bytes(), before)
                    alternate = folder / f"alternative{version}.json"
                    alternate.write_bytes(original + b"\n")
                    self.assertEqual(project(alternate, *options, *reviewed, "--verify-existing", native).returncode, 2)
                    changed = json.loads(original)
                    changed["arrays"]["goalX"][0] += 1
                    alternate.write_text(json.dumps(changed))
                    self.assertEqual(project(alternate, *options, "--preflight-exact-source").returncode, 2)
                    unreviewed = folder / f"unreviewed{version}.json"
                    unreviewed.write_text(json.dumps(json.loads(original) | {
                        "PRIVATE_UNREVIEWED": "PRIVATE_SAVED_VALUE",
                    }))
                    raw = unreviewed.read_bytes()
                    triage = invoke(sys.executable, SCRIPTS / "inspect-neutral-legacy-source.py",
                                    unreviewed, "--neutral-next-check")
                    self.assertEqual((triage.returncode, triage.stderr), (2, b""))
                    self.assertIn(b"unrecognized-historical-world-field", triage.stdout)
                    self.assertNotIn(b"PRIVATE_", triage.stdout)
                    denied = project(unreviewed, *options, "--preflight-exact-source")
                    self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                    self.assertNotIn(b"PRIVATE_", denied.stderr)
                    self.assertEqual(unreviewed.read_bytes(), raw)
                    self.assertEqual(native.read_bytes(), before)
                    self.assertEqual(source.read_bytes(), original)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_v2_moving_reader_preserves_position_destination_and_clock(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const w=new World(4,73);
                w.step();
                const current=w.serialize();
                for(let i=0;i<4;i++){
                    current.arrays.goalX[i]=current.arrays.x[i];
                    current.arrays.goalY[i]=current.arrays.y[i];
                    current.arrays.state[i]=0;
                }
                current.arrays.x[0]=700; current.arrays.y[0]=0;
                current.arrays.goalX[0]=900; current.arrays.goalY[0]=0;
                current.arrays.state[0]=1;
                current.playerX=700; current.playerY=0;
                current.v=2;
                for(const k of ['routeCount','routeCursor','routeNodes','workSeconds']) delete current.arrays[k];
                const newer=World.deserialize(current).serialize();
                assert.equal(newer.arrays.routeCount[0],0);
                assert.equal(newer.arrays.state[0],1);
                assert.equal(newer.arrays.goalX[0],900);
                await writeFile('moving-v2.json', JSON.stringify(current));
                await writeFile('moving-v3.json', JSON.stringify(newer));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            source, upgraded = ref / "moving-v2.json", ref / "moving-v3.json"
            original = source.read_bytes()
            binary = self.binary()
            motion = ("--early-v2-reader-motion", "--native-bin", binary, "--native-sha256", pin(binary))
            static = ("--early-route-free-version", "2", "--native-bin", binary, "--native-sha256", pin(binary))
            self.assertEqual(project(source, *static, "--preflight-exact-source").returncode, 2)
            review = project(source, *motion, "--preflight-exact-source")
            self.assertEqual(review.returncode, 0, review.stderr)
            receipt = json.loads(review.stdout)
            self.assertTrue(receipt["source"]["motion_from_v2_reader"])
            self.assertFalse(receipt["published"])
            self.assertEqual(receipt["ticks"], json.loads(original)["tickCount"])
            approved = ("--expect-source-plan-sha256", hashlib.sha256(review.stdout).hexdigest())
            left, right = folder / "native-v2", folder / "native-v3"
            result = project(source, *motion, *approved, "--publish", left)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn(b"resident\t1\t700\t0\t900\t0\t", result.stdout)
            self.assertEqual(self.published(upgraded, right).returncode, 0)
            self.assertEqual(left.read_bytes(), right.read_bytes())
            self.assertEqual(project(source, *motion, *approved, "--verify-existing", left).returncode, 0)
            for path in (left,right):
                moved = invoke(binary, "advance", path, "reader-motion-01", "1000")
                self.assertEqual(moved.returncode, 0, moved.stderr)
                first = next(line for line in moved.stdout.splitlines() if line.startswith(b"resident\t1\t"))
                self.assertGreater(float(first.split(b"\t")[2]), 700, moved.stdout)
            self.assertEqual(left.read_bytes(), right.read_bytes())
            self.assertEqual(source.read_bytes(), original)
            unsupported = folder / "closure.json"
            unsupported.write_text(json.dumps(json.loads(original) | {"closedRoads": [1]}))
            self.assertEqual(project(unsupported, *motion, "--preflight-exact-source").returncode, 2)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_v2_reader_preserves_closed_road_and_admission_together(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                const world=new World(4,73),market=PLACES.find(v=>v.id==='market');
                world.speed=8;world.playerX=700;world.playerY=0;
                world.jobs.fill(0);world.employer.fill(0);world.activity.fill(0);
                world.health.fill(100);world.energy.fill(100);world.hunger.fill(0);
                world.x.set([700,market.x-15,market.x+20,market.x-20]);
                world.y.set([0,market.y+14,market.y+36,market.y+90]);
                world.goalX.set([900,...world.x.slice(1)]);world.goalY.set(world.y);
                world.state.set([1,0,0,0]);
                world.lastUpdate.fill(world.time);world.nextDecision.fill(world.time+1000);
                world.routeCount.fill(0);world.routeCursor.fill(0);world.routeNodes.fill(0);
                world.setRoadClosed(0,1,true);
                world.setBuildingCapacity('market',1);
                const before=world.serialize(),t=world.time;
                before.v=2;
                for(const k of ['routeCount','routeCursor','routeNodes','workSeconds']) delete before.arrays[k];
                before.admissionWaiting=[['market',[[3,t-11,t-3],[1,t-6]]]];
                const newer=World.deserialize(before).serialize();
                assert.deepEqual(newer.closedRoads,[1]);
                assert.deepEqual(newer.admissionWaiting,before.admissionWaiting);
                assert.deepEqual(newer.capacityOverrides,[['market',1]]);
                assert.equal(newer.arrays.routeCount[0],0);
                assert.equal(newer.arrays.state[0],1);
                assert.equal(newer.arrays.goalX[0],900);
                await writeFile('composed-v2.json',JSON.stringify(before),{flag:'wx'});
                await writeFile('composed-v3.json',JSON.stringify(newer),{flag:'wx'});
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            source, upgraded = ref / "composed-v2.json", ref / "composed-v3.json"
            original = source.read_bytes(), source.stat().st_mtime_ns
            binary = self.binary()
            native_opts = ("--native-bin", binary, "--native-sha256", pin(binary))
            opts = ("--early-v2-reader-road-admission-cut", *native_opts)
            triage = invoke(sys.executable, "-B", SCRIPTS / "inspect-neutral-legacy-source.py",
                            source, "--neutral-next-check")
            self.assertEqual((triage.returncode, triage.stderr), (0, b""))
            self.assertEqual(json.loads(triage.stdout)["next_check"], "v2-reader-road-and-admission-cut-only")
            for old in ((), ("--early-route-free-version", "2"), ("--early-v2-reader-motion",),
                        ("--early-v2-reader-road-cut",)):
                bad = project(source, *old, *native_opts, "--preflight-exact-source")
                self.assertEqual((bad.returncode, bad.stdout), (2, b""))
            result = project(source, *opts, "--preflight-exact-source")
            self.assertEqual((result.returncode, result.stderr), (0, b""))
            plan = json.loads(result.stdout)
            self.assertTrue(plan["source"]["closed_roads_and_admission_from_v2_reader"])
            self.assertEqual(plan["closed_roads"], 1)
            trust = ("--expect-source-plan-sha256", hashlib.sha256(result.stdout).hexdigest())
            left, right = folder / "native-v2", folder / "native-v3"
            self.assertEqual(project(source, *opts, "--publish", left).returncode, 2)
            self.assertFalse(left.exists())
            self.assertEqual(project(source, *opts, *trust, "--publish", left).returncode, 0)
            self.assertEqual(self.published(upgraded, right).returncode, 0)
            initial = left.read_bytes()
            self.assertEqual(initial, right.read_bytes())
            self.assertEqual(project(source, *opts, *trust, "--verify-existing", left).returncode, 0)
            self.assertEqual(left.read_bytes(), initial)
            for variant in ({"closedRoads": []}, {"admissionWaiting": []},
                            {"capacityOverrides": [["market", 0]]},
                            {"admissionWaiting": [["market", [[3, 28797, 28789]]]]},
                            {"serviceWaiting": [[1, 28797]]}, {"unknownState": 42}):
                altered = folder / "changed.json"
                altered.write_text(json.dumps(json.loads(original[0]) | variant))
                denied = project(altered, *opts, "--preflight-exact-source")
                self.assertEqual((denied.returncode, denied.stdout), (2, b""))
                denied = project(altered, *opts, *trust, "--publish", left)
                self.assertEqual((denied.returncode, denied.stdout, left.read_bytes()), (2, b"", initial))
            for path in (left,right):
                moved = invoke(binary, "advance", path, "reader-composed-01", "100")
                self.assertEqual((moved.returncode, moved.stderr), (0, b""))
                active = next(line for line in moved.stdout.splitlines() if line.startswith(b"resident\t1\t"))
                self.assertGreater(float(active.split(b"\t")[2]), 700)
                waiting = invoke(binary, "admission-wait-status", "base", path, "market", "4")
                self.assertEqual((waiting.returncode, waiting.stderr), (0, b""))
                self.assertEqual(json.loads(waiting.stdout)["request"], {"first": 28789, "last": 28797})
            self.assertEqual(left.read_bytes(), right.read_bytes())
            self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), original)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_152_v2_defaults_reopen_as_exact_neutral_routes(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = support["extract_reference"](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world = new World(25);
                const oldest = world.serialize();
                oldest.v = 2;
                for (const k of ['routeCount','routeCursor','routeNodes','workSeconds']) delete oldest.arrays[k];
                const reopened = World.deserialize(oldest);
                assert.equal(reopened.allocatedBytes(),25*84+13);
                assert.equal(reopened.routeCount[0],0);
                await writeFile('case152-v2.json', JSON.stringify(oldest));
                await writeFile('case152-v3.json', JSON.stringify(reopened.serialize()));
                const invalid = world.serialize();
                invalid.arrays.routeCount[0] = 13;
                assert.throws(() => World.deserialize(invalid), /Route corrompue/);
                await writeFile('case152-bad-v3.json', JSON.stringify(invalid));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            old, new = ref / "case152-v2.json", ref / "case152-v3.json"
            existing = {p: p.read_bytes() for p in (old, new)}
            binary = self.binary()
            flags = ("--native-bin", binary, "--native-sha256", pin(binary))
            opts = ("--early-route-free-version", "2")
            left, right = folder / "old.native", folder / "new.native"
            for source, output, mode in ((old, left, opts), (new, right, ())):
                plan = project(source, *mode, *flags, "--preflight-exact-source")
                self.assertEqual((plan.returncode, plan.stderr), (0, b""), plan.stdout)
                accepted = project(source, *mode, *flags, "--expect-source-plan-sha256",
                                   hashlib.sha256(plan.stdout).hexdigest(), "--publish", output)
                self.assertEqual((accepted.returncode, accepted.stderr), (0, b""), accepted.stdout)
                reopened = invoke(binary, "status", output)
                self.assertEqual((reopened.returncode, reopened.stderr, reopened.stdout),
                                 (0, b"", accepted.stdout))
                rows = [row.split(b"\t") for row in reopened.stdout.splitlines()
                        if row.startswith(b"resident\t")]
                self.assertEqual([int(row[1]) for row in rows], list(range(1, 26)))
                self.assertTrue(all(row[-14:] == [b"0"] * 14 for row in rows))
            self.assertEqual(left.read_bytes(), right.read_bytes())
            corrupt = ref / "case152-bad-v3.json"
            existing[corrupt] = corrupt.read_bytes()
            before = left.read_bytes()
            rejected = project(corrupt, *flags, "--preflight-exact-source")
            self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
            rejected = project(corrupt, *flags, "--publish", left)
            self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
            self.assertEqual(left.read_bytes(), before)
            ambiguous = folder / "case152-mixed-schema-v2.json"
            variant = json.loads(existing[old])
            variant["arrays"]["routeCount"] = [0] * 25
            ambiguous.write_text(json.dumps(variant), encoding="utf-8")
            untouched = ambiguous.read_bytes()
            # Deliberately narrower than the historical reader: an early
            # save must not silently mix in individual newer route columns.
            conflict = project(ambiguous, *opts, *flags, "--preflight-exact-source")
            self.assertEqual((conflict.returncode, conflict.stdout), (2, b""))
            self.assertEqual(ambiguous.read_bytes(), untouched)
            self.assertEqual({p: p.read_bytes() for p in existing}, existing)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_151_reopens_exact_neutral_route_without_importing_wages(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world = new World(40,37);
                world._setDestination(0,300,400);
                world.deliver();
                world.workSeconds[0]=999;
                const saved = world.serialize();
                assert.equal(saved.v,3);
                const reopened = World.deserialize(saved);
                assert.deepEqual(reopened.serialize(),saved);
                const a=saved.arrays;
                await writeFile('case151-world.json',JSON.stringify(saved));
                console.log(JSON.stringify({route:a.routeNodes.slice(0,12),
                    count:a.routeCount[0], cursor:a.routeCursor[0], goal:[a.goalX[0],a.goalY[0]],
                    tick:saved.tickCount, time:saved.time}));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            expected = json.loads(made.stdout)
            self.assertGreater(expected["count"], 0)
            self.assertLessEqual(expected["count"], 12)
            source, native = ref / "case151-world.json", folder / "route.bin"
            raw = source.read_bytes()
            binary = self.binary()
            flags = ("--native-bin", binary, "--native-sha256", pin(binary))
            plan = project(source, *flags, "--preflight-exact-source")
            self.assertEqual((plan.returncode, plan.stderr), (0, b""), plan.stdout)
            review = hashlib.sha256(plan.stdout).hexdigest()
            published = project(source, *flags, "--expect-source-plan-sha256", review, "--publish", native)
            self.assertEqual((published.returncode, published.stderr), (0, b""), published.stdout)
            frozen = native.read_bytes()
            observed = invoke(binary, "status", native)
            self.assertEqual((observed.returncode, observed.stderr, observed.stdout),
                             (0, b"", published.stdout))
            rows = observed.stdout.splitlines()
            header = next(row for row in rows if row.startswith(b"cut\tbase\t40\t")).split(b"\t")
            self.assertEqual((int(header[5]), float(header[4])), (expected["tick"], expected["time"]))
            resident = next(row for row in rows if row.startswith(b"resident\t1\t")).split(b"\t")
            self.assertEqual(list(map(float,resident[4:6])), expected["goal"])
            self.assertEqual(list(map(int,resident[-14:-12])), [expected["count"],expected["cursor"]])
            self.assertEqual(list(map(int,resident[-12:])), expected["route"])
            # The economic value belongs to the source witness only. A
            # different pinned source is not interchangeable at review, but
            # its identical neutral state must produce the same native bytes.
            variant_doc = json.loads(raw)
            self.assertEqual(variant_doc["arrays"]["workSeconds"][0], 999)
            variant_doc["arrays"]["workSeconds"][0] = 1000
            variant = folder / "case151-other-wages.json"
            variant.write_text(json.dumps(variant_doc), encoding="utf-8")
            variant_plan = project(variant, *flags, "--preflight-exact-source")
            self.assertEqual((variant_plan.returncode, variant_plan.stderr), (0, b""))
            self.assertNotEqual(variant_plan.stdout, plan.stdout)
            second = folder / "same-route.bin"
            wrong_review = project(variant, *flags, "--expect-source-plan-sha256", review,
                                   "--publish", second)
            self.assertEqual((wrong_review.returncode, wrong_review.stdout), (2, b""))
            self.assertFalse(second.exists())
            rechecked = project(variant, *flags, "--expect-source-plan-sha256",
                                hashlib.sha256(variant_plan.stdout).hexdigest(),
                                "--publish", second)
            self.assertEqual((rechecked.returncode, rechecked.stderr, rechecked.stdout),
                             (0, b"", observed.stdout))
            self.assertEqual(second.read_bytes(), frozen)

            variant_doc["arrays"]["routeCount"][0] = 13
            variant.write_text(json.dumps(variant_doc), encoding="utf-8")
            bad = project(variant, *flags, "--preflight-exact-source")
            self.assertEqual((bad.returncode, bad.stdout), (2, b""))
            self.assertEqual(second.read_bytes(), frozen)
            self.assertEqual(native.read_bytes(), frozen)
            self.assertEqual(source.read_bytes(), raw)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_239_blocked_destination_routes_again_after_exact_native_reopen(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            original = invoke(
                NODE, "--test", "--test-reporter=tap", "--test-name-pattern",
                "^destination sur segment fermé : attente persistante puis reprise$",
                "tests/road-closure.test.mjs", cwd=ref,
            )
            self.assertEqual((original.returncode, original.stderr), (0, b""))
            self.assertIn(b"# pass 1\n", original.stdout)
            self.assertIn(b"# skipped 0\n", original.stdout)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world = new World(1);
                const image = w => ({p:[w.x[0],w.y[0]], goal:[w.goalX[0],w.goalY[0]],
                    count:w.routeCount[0], cursor:w.routeCursor[0],
                    active:Array.from(w.routeNodes.slice(0,w.routeCount[0]===255?0:w.routeCount[0])),
                    tick:w.tickCount, time:w.time});
                world.x[0]=700; world.y[0]=690; world._setDestination(0,900,690);
                world.setRoadClosed(1,2,true);
                const saved=world.serialize(), before=image(world);
                assert.equal(saved.v,3);
                assert.equal(before.count,255);
                await writeFile('case239.json',JSON.stringify(saved),{flag:'wx'});
                const copy=World.deserialize(saved);
                assert.deepEqual(image(copy),before);
                copy.setRoadClosed(1,2,false);
                assert.notEqual(copy.routeCount[0],255);
                process.stdout.write(JSON.stringify({before,after:image(copy)}));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            reference = json.loads(made.stdout)
            self.assertNotEqual(reference["after"]["count"], 255)
            source, native = ref / "case239.json", folder / "native-case239.bin"
            saved_source = source.read_bytes()
            binary = self.binary()
            flags = ("--native-bin", binary, "--native-sha256", pin(binary))
            plan = project(source, *flags, "--preflight-exact-source")
            self.assertEqual((plan.returncode, plan.stderr), (0, b""), plan.stdout)
            checked = project(source, *flags, "--expect-source-plan-sha256",
                              hashlib.sha256(plan.stdout).hexdigest(), "--publish", native)
            self.assertEqual((checked.returncode, checked.stderr), (0, b""))

            def command(*args):
                read = invoke(binary, *args)
                self.assertEqual((read.returncode, read.stderr), (0, b""))
                return read.stdout

            def inspect(path):
                lines = command("status", path).splitlines()
                frame = next(row for row in lines if row.startswith(b"cut\tbase\t1\t")).split(b"\t")
                resident = next(row for row in lines if row.startswith(b"resident\t1\t")).split(b"\t")
                count, cursor = map(int, resident[-14:-12])
                return {"p": list(map(float, resident[2:4])),
                        "goal": list(map(float, resident[4:6])),
                        "count": count, "cursor": cursor,
                        "active": list(map(int, resident[-12:]))[:0 if count == 255 else count],
                        "tick": int(frame[5]), "time": float(frame[4])}

            self.assertEqual(inspect(native), reference["before"])
            kept = native.read_bytes()
            closed = json.loads(command("road-route", "base", native, "1", "2"))
            self.assertEqual(closed["closed_edges"], [[1, 2]])
            self.assertEqual(native.read_bytes(), kept)
            tick = str(reference["before"]["tick"])
            edit = ("road-edit", "base", native, "archived-case239-open", "1", "2", "open", tick)
            stale = invoke(binary, *edit[:-1], str(int(tick) + 1))
            self.assertEqual((stale.returncode, stale.stdout), (1, b""))
            self.assertTrue(stale.stderr)
            self.assertEqual(native.read_bytes(), kept)
            reopened = json.loads(command(*edit))
            self.assertEqual((reopened["outcome"], reopened["changed"], reopened["replanned"]),
                             ("applied", True, 1))
            self.assertEqual(inspect(native), reference["after"])
            opened = native.read_bytes()
            replayed = json.loads(command(*edit))
            self.assertEqual(replayed, {**reopened, "outcome": "replayed"})
            self.assertEqual(native.read_bytes(), opened)
            self.assertEqual(source.read_bytes(), saved_source)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_v3_route_closure_and_wait_survive_one_native_cut(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                import {openPersistence} from './outils/persistence.mjs';
                const w=new World(4,73);
                const venue=PLACES.find(v=>v.id==='market');
                const inside=[venue.x+1,venue.y+1], outside=[venue.x-1,venue.y+1];
                [w.x[0],w.y[0]]=inside;
                [w.x[1],w.y[1]]=outside;
                [w.x[2],w.y[2]]=[700,0];
                w.setRoadClosed(0,1,true);
                w._setDestination(2,1600,1030);
                assert.ok(w.routeCount[2]>1 && w.routeCount[2]<13);
                w.setBuildingCapacity('market',1);
                const o=w._occupancy=new Occupancy(w.occupancyPlaces());
                o.moved(...outside,...inside);
                w._setDestination(1,...inside);
                w.speed=2; w.paused=false; w.weather='nuageux'; w.tickCount=9; w.time=28802;
                const disk=await openPersistence('base.json',{compactAfter:32});
                await disk.save(w.serialize());
                assert.equal(o.admit(1,...outside,...inside,w.time-1),false);
                const saved=w.serialize();
                assert.deepEqual(World.deserialize(saved).serialize().admissionWaiting,
                                 [['market',[[1,28801]]]]);
                await disk.save(saved);
                await writeFile('bare.json',JSON.stringify(saved));
                console.log(JSON.stringify([...w.routeNodes.slice(24,36)]));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            expected_route = json.loads(made.stdout)
            base, journal, bare = [ref / name for name in ("base.json", "base.json.journal", "bare.json")]
            audit = invoke(sys.executable, SCRIPTS / "audit-legacy-capture.py", base,
                           "--legacy-journal", journal, "--expect-materialized", bare, "--emit-audit-pins")
            self.assertEqual(audit.returncode, 0, audit.stderr or audit.stdout)
            verified = json.loads(audit.stdout)
            self.assertTrue(verified["expected_bytes_matched"])
            pins = folder / "trusted-cut.json"
            pins.write_text(json.dumps(verified["pins"]))
            originals = {path: path.read_bytes() for path in (base, journal, bare, pins)}
            paired, control = folder / "paired.bin", folder / "control.bin"
            binary = self.binary()
            result = invoke(sys.executable, SCRIPT, base, "--known-layout", "v0.4.126-base",
                            "--legacy-journal", journal, "--capture-pins", pins,
                            "--publish", paired, "--native-bin", binary, "--native-sha256", pin(binary))
            bare_result = self.published(bare, control)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(bare_result.returncode, 0, bare_result.stderr)
            self.assertEqual(result.stdout, bare_result.stdout)
            self.assertEqual(paired.read_bytes(), control.read_bytes())
            self.assertIn(b"cut\tbase\t4\t", result.stdout)
            self.assertIn(b"closed\t0\t1\n", result.stdout)
            self.assertIn(b"wait\tmarket\t1\t28801\t28801\n", result.stdout)
            resident = next(row for row in result.stdout.splitlines() if row.startswith(b"resident\t3\t"))
            self.assertEqual(list(map(int, resident.split(b"\t")[-12:])), expected_route)
            for native in (paired, control):
                advanced = invoke(binary, "advance", native, "historical-cut-002", "100")
                self.assertEqual(advanced.returncode, 0, advanced.stderr)
                self.assertIn(b"receipt\tapplied\t10\t1\n", advanced.stdout)
            self.assertEqual(paired.read_bytes(), control.read_bytes())
            control_before = control.read_bytes()
            query = (binary, "road-route", "base", paired, "0", "9")
            frozen = paired.read_bytes()
            def route():
                before = paired.read_bytes()
                value = invoke(*query)
                self.assertEqual((value.returncode, value.stderr), (0, b""))
                self.assertEqual(paired.read_bytes(), before)
                return json.loads(value.stdout)

            self.assertEqual(route(), {
                "scope": "neutral-navigation-road-route-v1", "geometry": "base",
                "tick": 10, "from": 0, "to": 9, "reachable": False, "route": [],
                "closed_edges": [[0, 1]], "published": False,
            })
            def road(key, mode, tick, endpoints=("0", "1")):
                return invoke(binary, "road-edit", "base", paired, key, *endpoints, mode, str(tick))

            old = road("archive-road-open-001", "open", 9)
            self.assertEqual((old.returncode, old.stdout), (1, b""))
            self.assertEqual(paired.read_bytes(), frozen)
            for key, mode in (("archive-road-open-001", "open"), ("archive-road-close-001", "closed")):
                answer = road(key, mode, 10)
                self.assertEqual((answer.returncode, answer.stderr), (0, b""))
                self.assertEqual(json.loads(answer.stdout)["world_tick"], 10)
                self.assertEqual(route()["route"], [0, 1, 6, 7, 8, 9] if mode == "open" else [])
            latest = paired.read_bytes()
            replay = road("archive-road-open-001", "open", 10, ("1", "0"))
            self.assertEqual((replay.returncode, replay.stderr), (0, b""))
            self.assertEqual(json.loads(replay.stdout)["outcome"], "replayed")
            self.assertEqual(paired.read_bytes(), latest)
            self.assertFalse(route()["reachable"])
            self.assertEqual(control.read_bytes(), control_before)
            self.assertEqual(originals, {path: path.read_bytes() for path in originals})

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_original_case25_saved_navigation_can_be_verified_after_receiver_restart(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = archive["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {createSimulationBackend} from './outils/backend.mjs';
                const savePath='backend.json';
                const a=await createSimulationBackend({count:20,seed:9,startClock:false,savePath});
                a.step(100);
                const state=a.world().serialize();
                try { assert.equal((await a.save()).persisted,true); } finally { await a.close(); }
                const b=await createSimulationBackend({count:20,startClock:false,savePath});
                try { assert.deepEqual(b.world().serialize(),state); } finally { await b.close(); }
                console.log(JSON.stringify({version:state.v,tick:state.tickCount,population:state.capacity}));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            historic = json.loads(made.stdout)
            self.assertEqual(historic, {"version":3,"tick":100,"population":20})
            saved = ref / "backend.json"
            for sidecar in (ref / "backend.json.journal", ref / "backend.json.compact"):
                self.assertFalse(sidecar.exists())
            source = folder / "frozen-case25.json"
            original = saved.read_bytes()
            source.write_bytes(original)
            native, second = folder / "native", folder / "second"
            binary = self.binary()
            args = ("--native-bin", binary, "--native-sha256", pin(binary))
            review = project(source, "--preflight", *args)
            self.assertEqual(review.returncode, 0, review.stderr)
            expected = hashlib.sha256(review.stdout).hexdigest()
            for target in (native, second):
                result = project(source, "--publish", target, *args, "--expect-plan-sha256", expected)
                self.assertEqual(result.returncode, 0, result.stderr)
            checked = project(source, "--verify-existing", native, *args, "--expect-plan-sha256", expected)
            self.assertEqual(checked.returncode, 0, checked.stderr)
            self.assertEqual((json.loads(checked.stdout)["population"], json.loads(checked.stdout)["ticks"]),
                             (historic["population"], historic["tick"]))
            self.assertEqual(native.read_bytes(), second.read_bytes())
            stepped = invoke(binary, "advance", native, "case25-native-followup", "100")
            self.assertEqual(stepped.returncode, 0, stepped.stderr)
            self.assertIn(b"receipt\tapplied\t101\t1\n", stepped.stdout)
            later = native.read_bytes()
            denied = project(source, "--verify-existing", native, *args, "--expect-plan-sha256", expected)
            self.assertEqual((denied.returncode, denied.stdout), (2, b""))
            self.assertEqual(native.read_bytes(), later)
            self.assertEqual(saved.read_bytes(), original)
            self.assertEqual(source.read_bytes(), original)

    def test_advance_receipt_recovers_without_resubmitting_the_command(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "navigation.bin"
            source.write_text(json.dumps(fixture()))
            self.assertEqual(self.published(source, native).returncode, 0)
            initial = native.read_bytes()
            key = "navigation-uncertain-001"

            def probe(key, elapsed, path=native, layout="base"):
                return invoke(self.binary(), "receipt-check", layout, path, key, elapsed)

            missing = probe(key, "100")
            self.assertEqual(missing.returncode, 0, missing.stderr)
            self.assertEqual(json.loads(missing.stdout)["outcome"], "unknown-or-evicted")
            self.assertEqual(native.read_bytes(), initial)
            self.assertEqual(invoke(self.binary(), "advance", native, key, "100").returncode, 0)
            saved = native.read_bytes()
            self.assertNotEqual(saved, initial)
            matched = probe(key, "100")
            self.assertEqual(json.loads(matched.stdout),
                             {"scope": "historical-navigation-advance-receipt-v2", "outcome": "matched",
                              "world_tick": 4, "ticks": 1})
            self.assertNotIn(key.encode(), matched.stdout)
            self.assertEqual(json.loads(probe(key, "101").stdout)["outcome"], "conflict")
            for refused in (probe(key, "100", layout="east"), probe("short", "100"), probe(key, "1001")):
                self.assertEqual((refused.returncode, refused.stdout), (1, b""))
            staged = folder / ".simumonde-stage-42-0"
            staged.write_bytes(saved)
            denied = probe(key, "100", path=staged)
            self.assertEqual((denied.returncode, denied.stdout), (1, b""))
            self.assertEqual(native.read_bytes(), saved)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_actual_compaction_preserves_typed_navigation_plan_and_refuses_missing_chain(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const w = new World(3,73);
                w.time = 28801; w.tickCount = 3; w.speed = 2;
                await writeFile('initial-nav.json', JSON.stringify(w.serialize()));
                w.time = 28802; w.tickCount = 4;
                w.setRoadClosed(0,1,true);
                await writeFile('expected-nav.json', JSON.stringify(w.serialize()));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            expected = ref / "expected-nav.json"
            native_options = ("--native-bin", self.binary(), "--native-sha256", pin(self.binary()))
            initial_plan = project(expected, "--preflight", *native_options)
            self.assertEqual(initial_plan.returncode, 0, initial_plan.stderr)
            trusted_plan = hashlib.sha256(initial_plan.stdout).hexdigest()
            native_reference = folder / "bare.bin"
            self.assertEqual(self.published(expected, native_reference).returncode, 0)
            for phase in ("intent-synced", "checkpoint-synced", "journal-cleared"):
                with self.subTest(phase=phase):
                    directory = folder / phase
                    directory.mkdir()
                    base, predecessor = directory / "base.json", directory / "old.json"
                    stopped = invoke(NODE, "--input-type=module", "-e", """
                        import {copyFile,readFile} from 'node:fs/promises';
                        import {openPersistence} from './outils/persistence.mjs';
                        import {lockSave} from './outils/save-lock.mjs';
                        const [base,predecessor,phase]=process.argv.slice(1);
                        const lock=await lockSave(base);
                        try {
                          lock.assertHeld();
                          const disk=await openPersistence(base,{compactAfter:1,onPhase: current=>{
                            if(current===phase)process.kill(process.pid,'SIGKILL');
                          }});
                          await disk.save(JSON.parse(await readFile('initial-nav.json','utf8')));
                          await copyFile(base,predecessor);
                          await disk.save(JSON.parse(await readFile('expected-nav.json','utf8')));
                        } finally { await lock.close(); }
                    """, base, predecessor, phase, cwd=ref)
                    self.assertLess(stopped.returncode, 0, stopped.stderr)
                    legacy = ["--legacy-journal", directory / "base.json.journal",
                              "--legacy-compaction-intent", directory / "base.json.compact"]
                    if phase != "intent-synced":
                        legacy += ["--legacy-compaction-predecessor", predecessor]
                    unchanged = {path: path.read_bytes() for path in directory.iterdir()}
                    audit = invoke(sys.executable, SCRIPTS / "audit-legacy-capture.py", base,
                                   "--expect-materialized", expected, "--emit-audit-pins", *legacy)
                    if phase == "journal-cleared":
                        self.assertNotEqual(audit.returncode, 0)
                        self.assertNotIn("pins", json.loads(audit.stdout))
                        self.assertEqual(unchanged, {path: path.read_bytes() for path in directory.iterdir()})
                        continue
                    self.assertEqual(audit.returncode, 0, audit.stderr)
                    captured = json.loads(audit.stdout)
                    self.assertTrue(captured["expected_bytes_matched"])
                    pins, target = directory / "trusted-cut.json", directory / "received.bin"
                    pins.write_text(json.dumps(captured["pins"]))
                    options = [sys.executable, SCRIPT, base, "--known-layout", "v0.4.126-base",
                               "--capture-pins", pins, *legacy, *native_options]
                    self.assertEqual(invoke(*options, "--preflight").stdout, initial_plan.stdout)
                    exact = invoke(*options, "--preflight-exact-source")
                    self.assertEqual(exact.returncode, 0, exact.stderr)
                    source = json.loads(exact.stdout)["source"]
                    self.assertEqual(source, captured["pins"])
                    bare_exact = project(expected, "--preflight-exact-source", *native_options)
                    self.assertEqual(bare_exact.returncode, 0, bare_exact.stderr)
                    self.assertEqual(json.loads(bare_exact.stdout)["projection_sha256"],
                                     json.loads(exact.stdout)["projection_sha256"])
                    refused = invoke(*options, "--publish", target, "--expect-source-plan-sha256",
                                     hashlib.sha256(bare_exact.stdout).hexdigest())
                    self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                    self.assertFalse(target.exists())
                    exact_target = directory / "source-bound.bin"
                    exact_accepted = invoke(*options, "--publish", exact_target, "--expect-source-plan-sha256",
                                            hashlib.sha256(exact.stdout).hexdigest())
                    self.assertEqual(exact_accepted.returncode, 0, exact_accepted.stderr)
                    self.assertEqual(exact_target.read_bytes(), native_reference.read_bytes())
                    accepted = invoke(*options, "--publish", target, "--expect-plan-sha256", trusted_plan)
                    self.assertEqual(accepted.returncode, 0, accepted.stderr)
                    self.assertEqual(target.read_bytes(), native_reference.read_bytes())
                    self.assertEqual(unchanged, {path: path.read_bytes() for path in unchanged})

    def test_reviewed_plan_precondition_binds_projection_before_publication(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "navigation.bin"
            doc = fixture()
            source.write_text(json.dumps(doc))
            options = ("--native-bin", self.binary(), "--native-sha256", pin(self.binary()))
            preflight = project(source, "--preflight", *options)
            self.assertEqual(preflight.returncode, 0, preflight.stderr)
            expected = hashlib.sha256(preflight.stdout).hexdigest()
            source.write_text(json.dumps(doc | {"speed": 4}))
            self.assertEqual(project(source, "--preflight", *options).returncode, 0)
            drift = project(source, "--publish", native, *options, "--expect-plan-sha256", expected)
            self.assertEqual((drift.returncode, drift.stdout), (2, b""))
            self.assertEqual(set(folder.iterdir()), {source})
            source.write_text(json.dumps(doc))
            accepted = project(source, "--publish", native, *options, "--expect-plan-sha256", expected)
            self.assertEqual(accepted.returncode, 0, accepted.stderr)
            self.assertEqual(invoke(self.binary(), "status", native).stdout, accepted.stdout)
            original = native.read_bytes()
            for extra in (expected, "0" * 64, "invalid"):
                refused = project(source, "--publish", native, *options, "--expect-plan-sha256", extra)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertEqual(native.read_bytes(), original)
            no_dest = project(source, "--preflight", *options, "--expect-plan-sha256", expected)
            self.assertEqual((no_dest.returncode, no_dest.stdout), (2, b""))

    def test_source_bound_navigation_plan_refuses_equal_projection_from_changed_source(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "navigation.bin"
            doc = fixture()
            initial = json.dumps(doc).encode()
            source.write_bytes(initial)
            options = ("--native-bin", self.binary(), "--native-sha256", pin(self.binary()))
            generic = project(source, "--preflight", *options)
            first = project(source, "--preflight-exact-source", *options)
            self.assertEqual(first.returncode, 0, first.stderr)
            binding = json.loads(first.stdout)
            self.assertEqual(binding["plan_schema"], "simumonde-source-bound-navigation-plan-v1")
            self.assertEqual(binding["source"]["sha256"], {"base": pin(source), "materialized": pin(source)})
            expected = hashlib.sha256(first.stdout).hexdigest()

            source.write_text(json.dumps(doc | {"food": 91}), encoding="utf-8")
            self.assertEqual(project(source, "--preflight", *options).stdout, generic.stdout)
            altered = project(source, "--preflight-exact-source", *options)
            self.assertEqual(altered.returncode, 0, altered.stderr)
            self.assertNotEqual(altered.stdout, first.stdout)
            self.assertEqual(json.loads(altered.stdout)["projection_sha256"], binding["projection_sha256"])
            refusal = project(source, "--publish", native, *options, "--expect-source-plan-sha256", expected)
            self.assertEqual((refusal.returncode, refusal.stdout), (2, b""))
            self.assertEqual(set(folder.iterdir()), {source})

            source.write_bytes(initial)
            good = project(source, "--publish", native, *options, "--expect-source-plan-sha256", expected)
            self.assertEqual(good.returncode, 0, good.stderr)
            original = native.read_bytes()
            test = project(source, "--verify-existing", native, *options, "--expect-source-plan-sha256", expected)
            self.assertEqual(test.returncode, 0, test.stderr)
            self.assertFalse(json.loads(test.stdout)["written"])
            source.write_text(json.dumps(doc | {"food": 91}), encoding="utf-8")
            rejected = project(source, "--verify-existing", native, *options, "--expect-source-plan-sha256", expected)
            self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
            self.assertEqual(native.read_bytes(), original)

    def test_native_weather_uses_exact_labels_and_never_mutates_on_refusal(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "source.json", folder / "native.bin"
            source.write_text(json.dumps(fixture()), encoding="utf-8")
            self.assertEqual(self.published(source, native).returncode, 0)
            binary = self.binary()
            changed = invoke(binary, "weather", "base", native, "weather-public-001", "pluie")
            self.assertEqual((changed.returncode, changed.stderr), (0, b""))
            self.assertEqual(json.loads(changed.stdout)["current_weather"], "pluie")
            snapshot = {p.name: p.read_bytes() for p in folder.iterdir()}
            for geometry, key, label in (
                ("base", "weather-public-001", "clair"),
                ("base", "weather-public-002", "Pluie"),
                ("east", "weather-public-002", "clair"),
            ):
                refused = invoke(binary, "weather", geometry, native, key, label)
                self.assertEqual((refused.returncode, refused.stdout), (1, b""))
            self.assertEqual({p.name: p.read_bytes() for p in folder.iterdir()}, snapshot)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_v3_descriptive_weather_native_retry_does_not_restore_old_value(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = support["extract_reference"](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import {World} from './src/core.mjs';
                import {writeFile} from 'node:fs/promises';
                const world = new World(4,73);
                world.step();
                world.setPlayer(124.5, 556.25);
                world.setWeather('pluie');
                world.paused = true;
                await writeFile('weather-v3.json', JSON.stringify(world.serialize()));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            source, native = ref / "weather-v3.json", folder / "native.bin"
            source_bytes = source.read_bytes()
            result = self.published(source, native)
            self.assertEqual((result.returncode, result.stderr), (0, b""))
            binary = self.binary()

            def status():
                report = invoke(binary, "status", native)
                self.assertEqual((report.returncode, report.stderr), (0, b""))
                return [line.split(b"\t") for line in report.stdout.splitlines()]

            def change(key, label):
                return invoke(binary, "weather", "base", native, key, label)

            initial = status()
            self.assertEqual(initial[1][7:], [b"1", b"pluie", b"124.5", b"556.25"])
            for key, label in (("saved-weather-001", "nuageux"), ("saved-weather-002", "clair")):
                written = change(key, label)
                self.assertEqual((written.returncode, written.stderr), (0, b""))
                reply = json.loads(written.stdout)
                self.assertEqual((reply["outcome"], reply["recorded_weather"], reply["current_weather"]),
                                 ("applied", label, label))
            exact = native.read_bytes()
            time = native.stat().st_mtime_ns
            retry = change("saved-weather-001", "nuageux")
            self.assertEqual((retry.returncode, retry.stderr), (0, b""))
            reply = json.loads(retry.stdout)
            self.assertEqual((reply["outcome"], reply["recorded_weather"], reply["current_weather"]),
                             ("replayed", "nuageux", "clair"))
            for key, label in (("saved-weather-001", "pluie"), ("invalid-weather-001", "neige")):
                refusal = change(key, label)
                self.assertEqual((refusal.returncode, refusal.stdout), (1, b""))
            initial[1][8] = b"clair"
            self.assertEqual(status(), initial)
            self.assertEqual((native.read_bytes(), native.stat().st_mtime_ns), (exact, time))
            self.assertEqual(source.read_bytes(), source_bytes)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_capacity_reset_matches_native_admission_only(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {createSimulationBackend} from './outils/backend.mjs';
                const server = await createSimulationBackend({count:4, seed:73, startClock:false});
                try {
                  const origin = new URL(server.url);
                  assert.equal(origin.hostname, '127.0.0.1');
                  const out = [];
                  for (const value of [1, null]) {
                    const reply = await fetch(new URL('/api/v1/command', origin), {
                      method:'POST', redirect:'error', signal:AbortSignal.timeout(3000),
                      headers:{authorization:'Bearer '+server.token, 'content-type':'application/json'},
                      body:JSON.stringify({type:'buildingCapacity', id:'clinic', value}),
                    });
                    assert.equal(reply.status, 200);
                    assert.equal((await reply.json()).result, true);
                    const world = server.world();
                    const save = world.serialize();
                    await writeFile(value === null ? 'default.json' : 'override.json', JSON.stringify(save));
                    const row = world.buildingOccupancy().find(row => row.id === 'clinic');
                    out.push([row.occupants,row.capacity,row.overCapacity]);
                  }
                  console.log(JSON.stringify(out));
                } finally {
                  await server.close();
                }
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            expected = json.loads(made.stdout)
            self.assertEqual(expected[0][1], 1)
            self.assertNotEqual(expected[1][1], 1)
            first, final = ref / "override.json", ref / "default.json"
            originals = {path: path.read_bytes() for path in (first, final)}
            native, baseline = folder / "override.bin", folder / "default.bin"
            for source, target in ((first, native), (final, baseline)):
                result = self.published(source, target)
                self.assertEqual((result.returncode, result.stderr), (0, b""))

            def command(*args):
                result = invoke(self.binary(), *args)
                self.assertEqual((result.returncode, result.stderr), (0, b""))
                return result.stdout

            def capacity(file):
                report = command("admission-report", "base", file, "0").splitlines()
                return next(list(map(int, row.split(b"\t")[2:5]))
                            for row in report if row.startswith(b"place\tclinic\t"))

            self.assertEqual(capacity(native), expected[0])
            self.assertEqual(capacity(baseline), expected[1])
            tick = json.loads(originals[first])["tickCount"]
            reset = ("admission-capacity-reset", "base", native, "clinic-reset-2328", "clinic", str(tick))
            self.assertEqual(json.loads(command(*reset))["outcome"], "applied")
            self.assertEqual(capacity(native), expected[1])
            command("admission-capacity", "base", native, "clinic-change-2328", "clinic", "1")
            unchanged = native.read_bytes()
            self.assertEqual(json.loads(command(*reset))["outcome"], "replayed")
            self.assertEqual(capacity(native), expected[0])
            self.assertEqual(native.read_bytes(), unchanged)
            self.assertEqual({path: path.read_bytes() for path in originals}, originals)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_base_and_east_stationary_step_matches_one_native_owner(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const results = [];
                for (const [mode, venue] of [['base','clinic'],['east','market-east']]) {
                  const world = new World(3,73);
                  if(mode==='east') assert.ok(world.activateEastMarket(20));
                  const area = world.occupancyPlaces().find(row=>row.id===venue);
                  for(let i=0;i<world.capacity;i++){
                    world.x[i]=area.x+1; world.y[i]=area.y+1;
                    world.goalX[i]=world.x[i]; world.goalY[i]=world.y[i];
                    world.state[i]=0; world.activity[i]=0;
                    world.nextDecision[i]=world.time+3600;
                  }
                  world.setBuildingCapacity(venue,2);
                  world.speed=0.75;
                  const source=world.serialize();
                  await writeFile(mode+'.json', JSON.stringify(source));
                  const reopened=World.deserialize(source);
                  reopened.step(0.1);
                  const row=reopened.buildingOccupancy().find(row=>row.id===venue);
                  results.push({mode,venue,tick:reopened.tickCount,time:reopened.time,
                    x:reopened.x[0],y:reopened.y[0],resident:reopened.agentIds[0],
                    capacity:row.capacity,occupants:row.occupants,overCapacity:row.overCapacity,
                    waiting:reopened.serialize().admissionWaiting.find(x=>x[0]===venue)?.[1].length ?? 0});
                }
                process.stdout.write(JSON.stringify(results));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            binary = self.binary()
            for row in json.loads(made.stdout):
                mode, venue = row.pop("mode"), row.pop("venue")
                source, native = ref / (mode + ".json"), folder / (mode + ".bin")
                original = source.read_bytes()
                layout = "v0.4.126-" + mode
                args = ("--native-bin", binary, "--native-sha256", pin(binary))
                approved = project(source, *args, "--preflight-exact-source", layout=layout)
                self.assertEqual((approved.returncode, approved.stderr), (0, b""))
                delivered = project(source, *args, "--expect-source-plan-sha256",
                                    hashlib.sha256(approved.stdout).hexdigest(),
                                    "--publish", native, layout=layout)
                self.assertEqual((delivered.returncode, delivered.stderr), (0, b""))
                tick = str(json.loads(original)["tickCount"])
                step = (binary, "observed-step", mode, native, "archived-observed-2335",
                        tick, "0.75", str(row["resident"]), venue)
                observed = invoke(*step)
                self.assertEqual((observed.returncode, observed.stderr), (0, b""))
                outcome = json.loads(observed.stdout)
                self.assertEqual(outcome["outcome"], "applied")
                self.assertEqual({k: outcome[k] for k in row}, row)
                published = native.read_bytes()
                replay = invoke(*step)
                self.assertEqual((replay.returncode, replay.stderr), (0, b""))
                self.assertEqual(json.loads(replay.stdout), outcome | {"outcome": "replayed"})
                self.assertEqual((source.read_bytes(), native.read_bytes()), (original, published))

                later = invoke(binary, "advance", native, "archived-later-2338", "100")
                self.assertEqual((later.returncode, later.stderr), (0, b""))
                current = native.read_bytes()
                records = (
                    f"archived-observed-2335\t{tick}\t0.75\t{row['resident']}\t{venue}\n"
                    f"archived-observed-2335\t{tick}\t0.75\t2\t{venue}\n"
                    f"archived-unknown-2338\t{outcome['tick']+1}\t0.75\t{row['resident']}\t{venue}\n"
                ).encode("ascii")
                def receipts(body):
                    return subprocess.run([binary, "observed-step-receipts", mode, native],
                                          input=body, capture_output=True, timeout=30)
                recovered = receipts(records)
                self.assertEqual((recovered.returncode, recovered.stderr), (0, b""))
                answer = json.loads(recovered.stdout)
                self.assertEqual(answer["currentTick"], outcome["tick"] + 1)
                stored = {k:v for k,v in outcome.items() if k not in ("scope", "outcome", "geometry")}
                self.assertEqual(answer["results"], [
                    {"status":"matched", "observation":stored}, {"status":"conflict"},
                    {"status":"unknown-or-evicted"},
                ])
                refused = receipts(records + b"bad\n")
                self.assertEqual((refused.returncode, refused.stdout), (1, b""))
                self.assertEqual((source.read_bytes(), native.read_bytes()), (original, current))

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_east_frontier_keeps_both_live_queues_in_one_native_owner(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world = new World(4,73);
                assert.ok(world.activateEastMarket(20));
                const names=['clinic','market-east'];
                world.setPlayer(1545, 800);
                world.jobs.fill(0); world.employer.fill(0); world.activity.fill(0);
                world.health.fill(100); world.energy.fill(100); world.hunger.fill(0);
                world.lastUpdate.fill(world.time); world.nextDecision.fill(world.time+1000);
                world.routeCount.fill(0); world.routeCursor.fill(0); world.routeNodes.fill(0);
                const exitX=[];
                for (const [region,name] of names.entries()){
                  const p=world.occupancyPlaces().find(row=>row.id===name);
                  const i=region*2;
                  world.x.set([p.x-1,p.x+2],i); world.y.set([p.y+4,p.y+24],i);
                  world.goalX.set([p.x+50,p.x+2],i);
                  world.goalY.set([world.y[i],world.y[i+1]],i);
                  world.state.set([1,0],i);
                  world.setBuildingCapacity(name,1);
                  exitX.push(p.x-25);
                }
                const source=world.serialize();
                await writeFile('east-both.json',JSON.stringify(source),{flag:'wx'});
                const w=World.deserialize(source);
                const observe=()=>{
                  const waiting=new Map(w.serialize().admissionWaiting);
                  const loads=w.buildingOccupancy();
                  const rows=names.map((name,region)=>{
                    const i=region*2,row=loads.find(row=>row.id===name);
                    return {name,resident:w.agentIds[i],x:w.x[i],y:w.y[i],
                      routeCursor:w.routeCursor[i],routeCount:w.routeCount[i],
                      capacity:row.capacity,occupants:row.occupants,overCapacity:row.overCapacity,
                      waiting:waiting.get(name)?.length??0};
                  });
                  return {tick:w.tickCount,time:w.time,rows};
                };
                const trace=[observe()];
                w.step(0.1); trace.push(observe());
                assert.deepEqual(trace[1].rows.map(row=>row.waiting),[1,1]);
                w.goalX[1]=exitX[0];
                for(let i=0;i<4;i++){w.step(0.1);trace.push(observe());}
                assert.equal(trace.at(-1).rows[0].waiting,0);
                assert.equal(trace.at(-1).rows[1].waiting,1);
                console.log(JSON.stringify({exit:[exitX[0],w.y[1]],trace}));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            expected = json.loads(made.stdout)
            binary, source, native = self.binary(), ref / "east-both.json", folder / "frontier.bin"
            original = source.read_bytes()
            arguments = ("--native-bin", binary, "--native-sha256", pin(binary))
            plan = project(source, *arguments, "--preflight-exact-source", layout="v0.4.126-east")
            self.assertEqual((plan.returncode, plan.stderr), (0, b""))
            published = project(source, *arguments, "--expect-source-plan-sha256",
                                hashlib.sha256(plan.stdout).hexdigest(),
                                "--publish", native, layout="v0.4.126-east")
            self.assertEqual((published.returncode, published.stderr), (0, b""))
            step_pairs = b"1\tclinic\n3\tmarket-east\n"
            pairs = step_pairs + b"1\tclinic\n"
            def observe(tick, payload=pairs, layout="east"):
                return subprocess.run([binary, "observe-frontier", layout, native, str(tick)],
                                      input=payload, capture_output=True, timeout=30)
            def step(i, payload=step_pairs):
                return subprocess.run([binary, "frontier-pair-step", "east", native,
                                       f"shared-east-frontier-step-{i}", str(i-1), "1"],
                                      input=payload, capture_output=True, timeout=30)
            original_receipt = None
            for i, frame in enumerate(expected["trace"]):
                if i == 2:
                    moved = invoke(binary, "set-destination", "east", native, "shared-east-frontier-exit-2341",
                                   "2", *map(str, expected["exit"]), "1")
                    self.assertEqual((moved.returncode, moved.stderr), (0, b""))
                committed = None
                if i:
                    advanced = step(i)
                    self.assertEqual((advanced.returncode, advanced.stderr), (0, b""))
                    committed = json.loads(advanced.stdout)
                    self.assertEqual(committed["outcome"], "applied")
                    if i == 1:
                        original_receipt = committed
                snapshot = native.read_bytes()
                actual = observe(frame["tick"])
                self.assertEqual((actual.returncode, actual.stderr), (0, b""))
                report = json.loads(actual.stdout)
                self.assertEqual((report["geometry"], report["tick"]), ("east", frame["tick"]))
                self.assertAlmostEqual(report["time"], frame["time"], places=8)
                self.assertEqual(len(report["rows"]), 3)
                if committed:
                    self.assertEqual((committed["tick"], committed["time"], committed["rows"]),
                                     (report["tick"], report["time"], report["rows"][:2]))
                self.assertEqual(report["rows"][0], report["rows"][2])
                self.assertNotEqual(report["rows"][0]["place"], report["rows"][1]["place"])
                for got, want in zip(report["rows"][:2], frame["rows"], strict=True):
                    self.assertAlmostEqual(got["x"], want["x"], places=4)
                    self.assertAlmostEqual(got["y"], want["y"], places=4)
                    self.assertEqual({k:v for k,v in got.items() if k not in ("place","x","y")},
                                     {k:v for k,v in want.items() if k not in ("name","x","y")})
                self.assertEqual(native.read_bytes(), snapshot)
            frozen = native.read_bytes()
            replay = step(1)
            self.assertEqual((replay.returncode, replay.stderr), (0, b""))
            self.assertEqual(json.loads(replay.stdout), original_receipt | {"outcome": "replayed"})
            self.assertNotEqual(json.loads(replay.stdout)["rows"], report["rows"][:2])
            conflict = step(1, b"3\tmarket-east\n1\tclinic\n")
            self.assertEqual((conflict.returncode, conflict.stdout), (1, b""))
            for rejected in (observe(0), observe(5, pairs + b"bad\n"), observe(5, layout="base"),
                             observe(5, b"1\tclinic\n9999\tmarket-east\n")):
                self.assertEqual((rejected.returncode, rejected.stdout), (1, b""))
            self.assertEqual((native.read_bytes(), source.read_bytes()), (frozen, original))

    def test_renderer_trace_matches_separate_published_frames_without_partial_output(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native, future, foreign = (folder / name for name in ("source.json", "native.bin", "future.bin", "foreign.bin"))
            doc = fixture() | {"playerX": 832, "playerY": 853}
            source.write_text(json.dumps(doc))
            self.assertEqual(self.published(source, native).returncode, 0)
            self.assertEqual(invoke(self.binary(), "backup", native, future).returncode, 0)
            self.assertEqual(invoke(self.binary(), "advance", future, "render-trace-next-001", "100").returncode, 0)
            source.write_text(json.dumps(doc | {"seed": 94, "tickCount": 4, "time": 28802}))
            self.assertEqual(self.published(source, foreign).returncode, 0)
            def capture(paths, selection="all"):
                return subprocess.run([self.binary(), "render-trace", "base", selection], cwd=folder,
                                      input=paths.encode(), capture_output=True, check=False, timeout=30)
            originals = {path: path.read_bytes() for path in (native, future, foreign)}
            for selection in ("all", "2"):
                stream = capture("native.bin\nfuture.bin\n", selection)
                self.assertEqual((stream.returncode, stream.stderr), (0, b""))
                expected = b"".join(invoke(self.binary(), "render-frame", "base", path, selection).stdout
                                    for path in (native, future))
                self.assertEqual(stream.stdout, expected)
                self.assertEqual(struct.unpack_from("<8sQdI", stream.stdout)[1], 3)
                boundary = 28 + struct.unpack_from("<8sQdI", stream.stdout)[3] * 13
                self.assertEqual(struct.unpack_from("<8sQdI", stream.stdout, boundary)[1], 4)
            for invalid in ("future.bin\nnative.bin\n", "native.bin\nnative.bin\n", "native.bin\nforeign.bin\n",
                            "native.bin\nmissing.bin\n", "native.bin\n\n", "native.bin", "x" * 65537):
                refused = capture(invalid)
                self.assertEqual((refused.returncode, refused.stdout), (1, b""))
            self.assertEqual(originals, {path: path.read_bytes() for path in originals})

    def test_renderer_frame_verification_rejects_stale_truncated_and_foreign_bytes(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "navigation.bin"
            source.write_text(json.dumps(fixture() | {"playerX": 832, "playerY": 853}))
            self.assertEqual(self.published(source, native).returncode, 0)
            original = native.read_bytes()
            correct = invoke(self.binary(), "render-frame", "base", native, "all").stdout
            def verify(raw, selection="all", path=native):
                return subprocess.run([self.binary(), "render-frame-verify", "base", path, selection], input=raw,
                                      capture_output=True, check=False, timeout=30)
            ok = verify(correct)
            self.assertEqual((ok.returncode, ok.stderr), (0, b""))
            self.assertEqual(json.loads(ok.stdout), {"scope": "neutral-historical-render-frame-verification-v1",
                                                     "exact": True, "tick": 3, "rows": 3, "bytes": len(correct)})
            stage = folder / ".simumonde-stage-42-0"
            stage.write_bytes(original)
            for refused in (verify(correct + b"\0"), verify(correct[:-1]), verify(correct, "1"),
                            verify(correct, path=stage), verify(correct[:-1] + bytes([correct[-1] ^ 1]))):
                self.assertEqual((refused.returncode, refused.stdout), (1, b""))
            self.assertEqual(native.read_bytes(), original)
            advanced = invoke(self.binary(), "advance", native, "render-frame-late-001", "100")
            self.assertEqual(advanced.returncode, 0, advanced.stderr)
            changed = native.read_bytes()
            stale = verify(correct)
            self.assertEqual((stale.returncode, stale.stdout), (1, b""))
            fresh = invoke(self.binary(), "render-frame", "base", native, "all").stdout
            self.assertTrue(json.loads(verify(fresh).stdout)["exact"])
            self.assertEqual(native.read_bytes(), changed)

    def test_render_frame_uses_exact_published_navigation_without_browser_or_write(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "navigation.bin"
            source.write_text(json.dumps(fixture() | {"playerX": 832, "playerY": 853}))
            self.assertEqual(self.published(source, native).returncode, 0)
            original = native.read_bytes()
            current = invoke(self.binary(), "status", native)
            self.assertEqual(current.returncode, 0, current.stderr)
            # Independent Reader: derive expected flags directly from the
            # published typed navigation rows, not the encoder under test.
            records = [row.split(b"\t") for row in current.stdout.splitlines() if row.startswith(b"resident\t")]
            expected = []
            for fields in records:
                ident, x, y, gx, gy, _, moving = fields[1:8]
                flags = int(moving) + (2 if (float(x), float(y)) == (float(gx), float(gy)) else 0)
                expected.append((int(ident), float(x), float(y), flags))
            all_rows = invoke(self.binary(), "render-frame", "base", native, "all")
            visible = invoke(self.binary(), "render-frame", "base", native, "2")
            for proof, n in ((all_rows, len(expected)), (visible, 2)):
                self.assertEqual((proof.returncode, proof.stderr), (0, b""))
                self.assertEqual(struct.unpack_from("<8sQdI", proof.stdout), (b"SMRFRM01", 3, 28801.0, n))
                self.assertEqual(list(struct.iter_unpack("<IffB", proof.stdout[28:])), expected[:n])
            for layout, invalid in (("base", "0"), ("base", "501"), ("east", "all")):
                refused = invoke(self.binary(), "render-frame", layout, native, invalid)
                self.assertEqual((refused.returncode, refused.stdout), (1, b""))
            self.assertEqual(native.read_bytes(), original)

    def test_batched_admission_thresholds_use_one_saved_frontier_without_mutation(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "native"
            source.write_text(json.dumps(fixture()))
            self.assertEqual(self.published(source, native).returncode, 0)
            before = native.read_bytes()
            def call(rows):
                return subprocess.run((self.binary(), "admission-report-batch", "base", native),
                                      input=rows, check=False, capture_output=True, timeout=15)
            got = call(b"0\n1\n1.25\n1\n")
            self.assertEqual(got.returncode, 0, got.stderr)
            data = json.loads(got.stdout)
            self.assertEqual((data["ticks"], data["time"]), (3, 28801))
            self.assertEqual([x["threshold"] for x in data["reports"]], [0, 1, 1.25, 1])
            market = [next(b for b in x["buildings"] if b["id"] == "market") for x in data["reports"]]
            self.assertEqual([row["overdue"] for row in market], [2, 1, 0, 1])
            self.assertTrue(all(row["meanSeconds"] == .75 and row["available"] == 0 for row in market))
            for bad in (b"", b"0", b"0\nNaN\n", b"0\ninf\n", b"0\n-1\n", b"0\n\n", b"0\n"*17):
                denied = call(bad)
                self.assertEqual((denied.returncode, denied.stdout), (1, b""))
            self.assertEqual(native.read_bytes(), before)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case28_wait_reports_match_for_initial_and_populated_queues(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = archive["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {createSimulationBackend} from './outils/backend.mjs';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                const b=await createSimulationBackend({count:10,startClock:false});
                const reports=[];
                try {
                    const state=b.world().serialize();
                    const r=await fetch(b.url+'/api/v1/admissions?threshold=0');
                    assert.equal(r.status,200);
                    const accepted=await r.json();
                    assert.deepEqual(accepted.buildings,b.world().admissionDiagnostics(0));
                    for(const value of ['-1','NaN','Infinity','']){
                        assert.equal((await fetch(b.url+'/api/v1/admissions?threshold='+value)).status,400);
                    }
                    assert.deepEqual(b.world().serialize(),state);
                    await writeFile('initial.json',JSON.stringify(state));
                    reports.push([accepted]);
                } finally {await b.close();}
                const w=new World(3,73), place=PLACES.find(v=>v.id==='market');
                const inside=[place.x+1,place.y+1], outside=[place.x-1,place.y+1];
                [w.x[0],w.y[0]]=inside;[w.x[1],w.y[1]]=outside;[w.x[2],w.y[2]]=outside;
                w.setBuildingCapacity('market',1);
                const o=w._occupancy=new Occupancy(w.occupancyPlaces());
                o.moved(...outside,...inside);
                assert.equal(o.admit(1,...outside,...inside,w.time-2),false);
                assert.equal(o.admit(2,...outside,...inside,w.time-1),false);
                const before=w.serialize();
                reports.push([0,1,1.5,2,2.1,1].map(threshold=>({threshold,buildings:w.admissionDiagnostics(threshold)})));
                assert.deepEqual(w.serialize(),before);
                await writeFile('queued.json',JSON.stringify(before));console.log(JSON.stringify(reports));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            for name, thresholds, original in zip(("initial", "queued"), (b"0\n", b"0\n1\n1.5\n2\n2.1\n1\n"),
                                                  json.loads(made.stdout), strict=True):
                source, native = ref / (name + ".json"), folder / name
                frozen = source.read_bytes()
                result = self.published(source, native)
                self.assertEqual(result.returncode, 0, result.stderr)
                before = native.read_bytes()
                got = subprocess.run((self.binary(),"admission-report-batch","base",native),
                                     input=thresholds,check=False,capture_output=True,timeout=15)
                self.assertEqual(got.returncode, 0, got.stderr)
                self.assertEqual(json.loads(got.stdout)["reports"],
                                 [{k:r[k] for k in ("threshold","buildings")} for r in original])
                self.assertEqual(native.read_bytes(), before)
                self.assertEqual(source.read_bytes(), frozen)

    def test_restored_load_and_admission_preview_use_real_occupancy_and_fifo(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "navigation.bin"
            doc = fixture()
            saved = {}
            def publish(named, changed):
                source.write_text(json.dumps(doc | changed))
                path = folder / (named + ".bin")
                accepted = self.published(source, path)
                self.assertEqual(accepted.returncode, 0, accepted.stderr)
                saved[path] = path.read_bytes()
                return path
            def command(*args):
                result = invoke(self.binary(), *args)
                self.assertEqual((result.returncode, result.stderr), (0, b""))
                return result.stdout
            full = publish("full", {})
            report = command("admission-report", "base", full, "1")
            self.assertIn(b"frontier\t3\t28801\t1\n", report)
            self.assertIn(b"place\tmarket\t1\t1\t0\t2\t1\t0.75\t1\n", report)
            self.assertIn(b"gate\tmarket\tat-capacity\n", command("admission-preview", "base", full, "3", "833", "853"))
            self.assertIn(b"frontier\t3\tclear\n", command("admission-preview", "base", full, "1", "829", "853"))
            next_in_line = publish("queue-head-first", {"capacityOverrides": [["market", 2]]})
            self.assertIn(b"frontier\t3\tclear\n", command("admission-preview", "base", next_in_line, "3", "833", "853"))
            self.assertIn(b"gate\tmarket\tbehind-queue\n",
                          command("admission-preview", "base", next_in_line, "2", "833", "853"))
            closed = publish("closed-but-occupied", {"capacityOverrides": [["market", 0]], "admissionWaiting": []})
            self.assertIn(b"place\tmarket\t1\t0\t1\t0\t0\t0\t0\n",
                          command("admission-report", "base", closed, "1"))
            self.assertIn(b"gate\tmarket\tclosed\n",
                          command("admission-preview", "base", closed, "3", "833", "853"))
            for args in (("admission-report", "base", full, "NaN"),
                         ("admission-report", "east", full, "1"),
                         ("admission-preview", "base", full, "999", "833", "853"),
                         ("admission-preview", "base", full, "1", "833", "853", "extra"),
                         ("admission-preview", "base", full, "1", "2401", "853")):
                result = invoke(self.binary(), *args)
                self.assertEqual((result.returncode, result.stdout), (1, b""))
            self.assertEqual(saved, {path: path.read_bytes() for path in saved})
            self.assertFalse(native.exists())

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_block_and_egress_share_one_authoritative_navigation_owner(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                function observe(w, name) {
                    const {occupants,capacity,overCapacity}=w.buildingOccupancy().find(v=>v.id===name);
                    return [w.tickCount,w.time,[[w.x[0],w.y[0]],[w.x[1],w.y[1]]],
                            occupants,capacity,overCapacity,
                            w.serialize().admissionWaiting.find(v=>v[0]===name)?.[1].length??0];
                }
                const originals=[];
                for (const name of ['market','clinic']) {
                    const w=new World(2), p=PLACES.find(v=>v.id===name);
                    const row=p.y+20;
                    w.speed=8; w.playerX=p.x; w.playerY=row;
                    w.jobs.fill(0); w.employer.fill(0); w.activity.fill(0);
                    w.health.fill(100); w.energy.fill(100); w.hunger.fill(0);
                    w.x.set([p.x-1,p.x+2]); w.y.set([row,row+20]);
                    w.goalX.set([p.x+50,p.x+2]); w.goalY.set(w.y);
                    w.lastUpdate.fill(w.time); w.nextDecision.fill(w.time+1000);
                    w.routeCount.fill(0); w.routeCursor.fill(0); w.routeNodes.fill(0);
                    w.state.set([1,0]);
                    w.setBuildingCapacity(name,1);
                    const input=JSON.stringify(w.serialize());
                    await writeFile(name+'.json',input,{flag:'wx'});
                    const world=World.deserialize(JSON.parse(input));
                    const trace=[observe(world,name)];
                    world.step(0.1); trace.push(observe(world,name));
                    assert.equal(world.x[0],p.x-1);
                    assert.equal(trace[1][6],1);
                    world.goalX[1]=p.x-25;
                    for(let i=0;i<4;i++){world.step(0.1);trace.push(observe(world,name));}
                    assert.equal(trace[2][3],0);
                    assert.equal(trace[2][6],1);
                    assert.equal(trace[3][3],1);
                    assert.equal(trace[3][6],0);
                    originals.push({name,exit:[p.x-25,row+20],trace});
                }
                console.log(JSON.stringify(originals));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            for original in json.loads(made.stdout):
                name, trace = original["name"], original["trace"]
                historical, native = ref / (name + ".json"), folder / name
                frozen = historical.read_bytes(), historical.stat().st_mtime_ns
                installed = self.published(historical, native)
                self.assertEqual((installed.returncode, installed.stderr), (0, b""))
                def command(*args):
                    result = invoke(self.binary(), *args)
                    self.assertEqual((result.returncode, result.stderr), (0, b""), args)
                    return result.stdout
                for index, expected in enumerate(trace):
                    if index == 2:
                        edit = json.loads(command("set-destination", "base", native,
                                                  name + "-egress-2131-witness", "2", *map(str, original["exit"]), "1"))
                        self.assertEqual(edit["outcome"], "applied")
                    if index:
                        command("advance", native, f"{name}-frontier-{index}", "100")
                    known = native.read_bytes()
                    status = command("status", native).decode().splitlines()
                    header = status[1].split("\t")
                    positions = [[float(v) for v in x.split("\t")[2:4]]
                                 for x in status if x.startswith("resident\t")]
                    self.assertEqual((int(header[5]), float(header[4])), tuple(expected[:2]))
                    def bits(rows):
                        return [[struct.pack(">f", v) for v in pos] for pos in rows]
                    self.assertEqual(bits(positions), bits(expected[2]))
                    rows = command("admission-report", "base", native, "0").decode().splitlines()
                    observed = next(x.split("\t")[2:6] for x in rows if x.startswith("place\t" + name + "\t"))
                    self.assertEqual(list(map(int, observed)), expected[3:])
                    self.assertEqual(native.read_bytes(), known)
                self.assertEqual((historical.read_bytes(), historical.stat().st_mtime_ns), frozen)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_187_movement_drops_only_the_incidental_wait_after_reopen(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
            original = invoke(NODE, "--test", "--test-reporter=tap", "--test-name-pattern",
                "^incidental requests are cancelled after moving away but destination requests survive$",
                "tests/occupancy.test.mjs", cwd=ref)
            self.assertEqual((original.returncode, original.stderr), (0, b""))
            self.assertIn(b"# pass 1\n", original.stdout)
            self.assertIn(b"# fail 0\n", original.stdout)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                const world=new World(3),m=PLACES.find(v=>v.id==='market'),c=PLACES.find(v=>v.id==='clinic');
                const lane=m.y+30,start=m.x+m.w+25;
                world.speed=8;world.playerX=start;world.playerY=lane;
                world.jobs.fill(0);world.employer.fill(0);world.activity.fill(0);
                world.health.fill(100);world.energy.fill(100);world.hunger.fill(0);
                world.x.set([start,start,m.x+20]);world.y.set([lane,lane+60,lane+30]);
                world.goalX.set([c.x+20,start,m.x+20]);world.goalY.set(world.y);
                world.lastUpdate.fill(world.time);world.nextDecision.fill(world.time+1000);
                world.routeCount.fill(0);world.routeCursor.fill(0);world.routeNodes.fill(0);
                world.state.set([1,0,0]);world.setBuildingCapacity('market',1);
                const t=world.time,source=world.serialize();
                source.admissionWaiting=[['market',[[0,t-12,t-5],[1,t-6]]],['clinic',[[0,t-9,t-2]]]];
                let w=World.deserialize(source);
                await writeFile('case187.json',JSON.stringify(w.serialize()),{flag:'wx'});
                const observe=w=>[w.tickCount,w.time,w.x[0],w.y[0],w.serialize().admissionWaiting];
                const trace=[observe(w)];
                for(let i=0;i<4;i++){
                    w.step(.1);trace.push(observe(w));
                    w=World.deserialize(JSON.parse(JSON.stringify(w.serialize())));
                }
                const market=row=>row[4].find(v=>v[0]==='market')[1].map(q=>q[0]);
                assert.deepEqual(trace.map(market),[[0,1],[0,1],[1],[1],[1]]);
                assert.ok(trace[1][2]<=m.x+m.w+40 && trace[2][2]>m.x+m.w+40);
                assert.ok(trace.every(row=>row[4].find(v=>v[0]==='clinic')[1][0][0]===0));
                console.log(JSON.stringify(trace));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            historical, native = ref / "case187.json", folder / "case187.bin"
            frozen = historical.read_bytes(), historical.stat().st_mtime_ns
            installed = self.published(historical, native)
            self.assertEqual((installed.returncode, installed.stderr), (0, b""))
            initial = native.read_bytes()

            def command(*args):
                result = invoke(self.binary(), *args)
                self.assertEqual((result.returncode, result.stderr), (0, b""), args)
                return result.stdout

            for tick, time, x, y, queues in json.loads(made.stdout):
                if tick:
                    command("advance", native, f"case187-motion-{tick}", "100")
                saved = native.read_bytes(), native.stat().st_mtime_ns
                status = command("status", native).decode().splitlines()
                active = next(line.split("\t") for line in status if line.startswith("resident\t1\t"))
                self.assertEqual([struct.pack(">f", float(v)) for v in active[2:4]],
                                 [struct.pack(">f", v) for v in (x, y)])
                expected = {(place, slot + 1): {"first": first, "last": tail[0] if tail else first}
                            for place, rows in queues for slot, first, *tail in rows}
                for place, resident in (("market", 1), ("market", 2), ("clinic", 1), ("clinic", 2)):
                    observed = json.loads(command("admission-wait-status", "base", native, place, str(resident)))
                    self.assertEqual(observed, {
                        "scope": "historical-navigation-wait-status-v1", "place": place,
                        "resident": resident, "world_tick": tick, "time": time,
                        "request": expected.get((place, resident)),
                    })
                for layout, place, resident in (("east", "market", "1"), ("base", "unknown", "1"),
                                                ("base", "market", "0"), ("base", "market", "4")):
                    rejected = invoke(self.binary(), "admission-wait-status", layout, native, place, resident)
                    self.assertEqual((rejected.returncode, rejected.stdout), (1, b""))
                self.assertEqual((native.read_bytes(), native.stat().st_mtime_ns), saved)
            self.assertNotEqual(native.read_bytes(), initial)
            self.assertEqual((historical.read_bytes(), historical.stat().st_mtime_ns), frozen)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_179_renewed_wait_expires_strictly_after_last_contact(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
            original = invoke(NODE, "--test", "--test-reporter=tap", "--test-name-pattern",
                "^renewal preserves original arrival and expires only after last contact$",
                "tests/occupancy.test.mjs", cwd=ref)
            self.assertEqual((original.returncode, original.stderr), (0, b""))
            self.assertIn(b"# pass 1\n", original.stdout)
            self.assertIn(b"# skipped 0\n", original.stdout)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                import {SpatialGrid} from './src/spatial.mjs';
                const isolated=new Occupancy([{id:'a',x:10,y:10,w:10,h:10,maxOccupants:1}]);
                isolated.moved(0,0,15,15);
                const fixture=[];
                const serial=()=>isolated.exportWaiting().flatMap(([,queue]) =>
                    queue.map(([id,first,last=first])=>[id,first,last].join(':'))).join(',')||'-';
                for(const [id,now] of [[3,1],[2,2],[3,3500]]){
                    assert.equal(isolated.admit(id,0,15,15,15,now),false);
                    fixture.push(['request',id,now,0,serial()]);
                }
                for(const now of [3603,7100,7101]){
                    isolated.prune(now,3600);
                    fixture.push(['prune',0,now,3600,serial()]);
                }
                let w=new World(3);
                const p=PLACES.find(v=>v.id==='market');
                const inside=[p.x+1,p.y+1], outside=[p.x-1,p.y+1];
                w.speed=5;w.playerX=outside[0];w.playerY=outside[1];
                w.x.set([inside[0],outside[0],outside[0]]);w.y.fill(inside[1]);
                w.goalX.set(w.x);w.goalY.set(w.y);w.state.fill(0);
                w.jobs.fill(0);w.employer.fill(0);w.activity.fill(0);
                w.health.fill(100);w.energy.fill(100);w.hunger.fill(0);
                w.routeCount.fill(0);w.routeCursor.fill(0);w.routeNodes.fill(0);
                w.lastUpdate.fill(w.time);w.nextDecision.fill(w.time+1000);
                w.setBuildingCapacity('market',1);
                const o=w._occupancy=new Occupancy(w.occupancyPlaces());
                const grid=new SpatialGrid(2400,1600,3);
                grid.rebuild(w.x,w.y);o.rebuild(grid,w.x,w.y);
                const t=w.time,first=t-3650,renewed=t-3594,other=t-3600;
                for(const [id,at] of [[2,first],[1,other],[2,renewed]])
                    assert.equal(o.admit(id,...outside,...inside,at),false);
                const view=w=>[w.tickCount,w.time,w.serialize().admissionWaiting];
                const reopen=w=>World.deserialize(JSON.parse(JSON.stringify(w.serialize())));
                w=reopen(w);
                await writeFile('case179.json',JSON.stringify(w.serialize()),{flag:'wx'});
                const trace=[view(w)];
                for(let i=0;i<2;i++){w.step(.1);w=reopen(w);trace.push(view(w));}
                assert.deepEqual(trace,[
                    [0,t,[['market',[[2,first,renewed],[1,other]]]]],
                    [1,t+6,[['market',[[2,first,renewed]]]]],
                    [2,t+12,[]],
                ]);
                console.log(JSON.stringify({fixture,trace}));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""), made.stderr.decode())
            observed = json.loads(made.stdout)
            fixture_rows = (SCRIPTS.parent / "fixtures" / "admission-fifo-v0.4.126.tsv").read_text(
                encoding="ascii").splitlines()[-6:]
            self.assertEqual(["\t".join(map(str, row)) for row in observed["fixture"]], fixture_rows)
            source, native = ref / "case179.json", folder / "case179.bin"
            frozen = source.read_bytes(), source.stat().st_mtime_ns
            placed = self.published(source, native)
            self.assertEqual((placed.returncode, placed.stderr), (0, b""), placed.stderr.decode())

            def command(*args):
                result = invoke(self.binary(), *args)
                self.assertEqual((result.returncode, result.stderr), (0, b""), result.stderr.decode())
                return result.stdout.decode()

            for tick, time, queues in observed["trace"]:
                if tick:
                    command("advance", native, f"case179-renewed-wait-step-{tick}", "100")
                saved = native.read_bytes(), native.stat().st_mtime_ns
                waits = [row.split("\t")[1:] for row in command("status", native).splitlines()
                         if row.startswith("wait\t")]
                self.assertEqual([(place, int(slot), float(first), float(last))
                                  for place, slot, first, last in waits],
                                 [(place, slot, first, last[0] if last else first)
                                  for place, rows in queues for slot, first, *last in rows])
                for resident in (2, 3):
                    report = json.loads(command("admission-wait-status", "base", native,
                                                "market", str(resident)))
                    self.assertEqual((report["world_tick"], report["time"]), (tick, time))
                self.assertEqual((native.read_bytes(), native.stat().st_mtime_ns), saved)
            self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), frozen)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_180_invalid_renewal_chronology_leaves_checkpoint_intact(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
            original = invoke(NODE, "--test", "--test-reporter=tap", "--test-name-pattern",
                "^renewed admission timestamps round trip and invalid chronology is rejected atomically$",
                "tests/occupancy.test.mjs", cwd=ref)
            self.assertEqual((original.returncode, original.stderr), (0, b""))
            self.assertIn(b"# pass 1\n", original.stdout)
            self.assertIn(b"# skipped 0\n", original.stdout)
            captured = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world=new World(2), t=world.time;
                const waits=[['market',[[1,t-8,t-2],[0,t-7]]]];
                const first=world.serialize();
                const control=World.deserialize({...first,admissionWaiting:waits});
                const accepted=control.serialize();
                assert.deepEqual(accepted.admissionWaiting,waits);
                await writeFile('renewal-good.json',JSON.stringify(accepted),{flag:'wx'});
                for(const [i,last] of [t-9,t+1,NaN].entries()){
                    const bad=[['market',[[1,t-8,last]]]];
                    assert.throws(()=>control._occupancy.restoreWaiting(bad,2,t),/File admission/);
                    assert.deepEqual(control.serialize(),accepted);
                    const encoded=JSON.stringify({...accepted,admissionWaiting:bad});
                    assert.throws(()=>World.deserialize(JSON.parse(encoded)),/File admission/);
                    await writeFile('renewal-bad-'+i+'.json',encoded,{flag:'wx'});
                }
                process.stdout.write(JSON.stringify({time:t,waits}));
            """, cwd=ref)
            self.assertEqual((captured.returncode, captured.stderr), (0, b""), captured.stderr.decode())
            expected = json.loads(captured.stdout)
            existing, unused = folder / "existing.bin", folder / "unused.bin"
            accepted = self.published(ref / "renewal-good.json", existing)
            self.assertEqual((accepted.returncode, accepted.stderr), (0, b""), accepted.stderr.decode())
            before = existing.read_bytes(), existing.stat().st_mtime_ns
            original_status = invoke(self.binary(), "status", existing)
            self.assertEqual((original_status.returncode, original_status.stderr), (0, b""))
            rows = [row.split("\t")[1:] for row in original_status.stdout.decode().splitlines()
                    if row.startswith("wait\t")]
            self.assertEqual([(place, int(slot), float(first), float(last))
                              for place, slot, first, last in rows],
                             [(place, slot, first, last[0] if last else first)
                              for place, queue in expected["waits"] for slot, first, *last in queue])
            projection = project(ref / "renewal-good.json")
            self.assertEqual((projection.returncode, projection.stderr), (0, b""))
            rows = projection.stdout.splitlines(keepends=True)
            index = next(i for i, row in enumerate(rows) if row.startswith(b"wait\tmarket\t1\t"))
            ready = invoke(self.binary(), "preflight", input=projection.stdout)
            self.assertEqual((ready.returncode, ready.stderr), (0, b""))
            self.assertEqual(json.loads(ready.stdout)["waiting_requests"], 2)
            for i, invalid in enumerate((str(expected["time"] - 9), str(expected["time"] + 1), "NaN")):
                direct = rows.copy()
                direct[index] = rows[index].rsplit(b"\t", 1)[0] + b"\t" + invalid.encode() + b"\n"
                for arguments in (("preflight",), ("seed", existing), ("seed", unused)):
                    refused = invoke(self.binary(), *arguments, input=b"".join(direct))
                    self.assertNotEqual(refused.returncode, 0)
                    self.assertEqual(refused.stdout, b"")
                    self.assertEqual((existing.read_bytes(), existing.stat().st_mtime_ns), before)
                    self.assertFalse(unused.exists())
                source = ref / f"renewal-bad-{i}.json"
                initial = source.read_bytes(), source.stat().st_mtime_ns
                for target in (existing, unused):
                    rejected = self.published(source, target)
                    self.assertNotEqual(rejected.returncode, 0)
                    self.assertEqual(rejected.stdout, b"")
                    self.assertEqual((existing.read_bytes(), existing.stat().st_mtime_ns), before)
                    self.assertFalse(unused.exists())
                    self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), initial)
                again = invoke(self.binary(), "status", existing)
                self.assertEqual((again.returncode, again.stderr, again.stdout),
                                 (0, b"", original_status.stdout))

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_174_bad_admission_queue_refuses_publication_atomically(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            archive = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"])
            self.assertEqual(pin(archive), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
            ref = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))["extract_reference"](archive, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                const world = new World(4);
                const saved = world.serialize(), sample = JSON.stringify(saved);
                assert.deepEqual(World.deserialize(saved).serialize(), saved);
                await writeFile('good.json', sample, {flag:'wx'});
                const variants = [[['unknown',[]]],[['market',[[4,0]]]],
                    [['market',[[1,0],[1,1]]]],[['market',[[1,world.time+1]]]],
                    [['market',[]],['market',[]]]];
                for (const [i, admissionWaiting] of variants.entries()) {
                    const presented = {...saved, admissionWaiting};
                    assert.throws(()=>World.deserialize(presented), /File admission/);
                    await writeFile('bad-'+i+'.json', JSON.stringify(presented), {flag:'wx'});
                }
                process.stdout.write(String(variants.length));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr, made.stdout), (0, b"", b"5"))
            reference = invoke(NODE, "--test", "--test-reporter=tap", "--test-name-pattern",
                "^(full building rejects entry but allows exit and subsequent entry"
                "|world movement refuses entry into saturated building|malformed admission queues fail restoration)$",
                "tests/occupancy.test.mjs", cwd=ref)
            self.assertEqual((reference.returncode, reference.stderr), (0, b""))
            self.assertIn(b"# pass 3\n", reference.stdout)
            existing, unused = folder / "existing.bin", folder / "absent.bin"
            accepted = self.published(ref / "good.json", existing)
            self.assertEqual((accepted.returncode, accepted.stderr), (0, b""))
            before = existing.read_bytes(), existing.stat().st_mtime_ns
            for i in range(5):
                source = ref / f"bad-{i}.json"
                initial = source.read_bytes(), source.stat().st_mtime_ns
                for candidate in (existing, unused):
                    rejected = project(source, "--publish", candidate, "--native-bin", self.binary(),
                                       "--native-sha256", pin(Path(self.binary())))
                    self.assertNotEqual(rejected.returncode, 0)
                    self.assertFalse(rejected.stdout)
                    self.assertEqual((existing.read_bytes(), existing.stat().st_mtime_ns), before)
                    self.assertFalse(unused.exists())
                    self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), initial)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_159_rebuilds_every_building_load_without_checkpoint_write(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World,PLACES} from './src/core.mjs';
                const w=new World(3), p=PLACES.find(v=>v.id==='market');
                w.x.fill(p.x+1); w.y.fill(p.y+1);
                const before=w.serialize(), report=w.buildingOccupancy();
                assert.equal(report.find(v=>v.id==='market').occupants,3);
                assert.deepEqual(w.serialize(),before);
                assert.deepEqual(World.deserialize(before).buildingOccupancy(),report);
                await writeFile('occupancy-159.json',JSON.stringify(before));
                console.log(JSON.stringify(report));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            archived, native = ref / "occupancy-159.json", folder / "loaded.bin"
            historical = archived.read_bytes()
            published = self.published(archived, native)
            self.assertEqual(published.returncode, 0, published.stderr)
            saved = native.read_bytes()
            result = invoke(self.binary(), "admission-report", "base", native, "0")
            self.assertEqual((result.returncode, result.stderr), (0, b""))
            observed = []
            for line in result.stdout.decode("ascii").splitlines()[2:]:
                label, name, physical, limit, over, *queue = line.split("\t")
                self.assertEqual((label, queue), ("place", ["0"] * 4))
                observed.append({"id": name, "occupants": int(physical), "capacity": int(limit),
                                 "overCapacity": int(over)})
            self.assertEqual(observed, json.loads(made.stdout))
            self.assertEqual(archived.read_bytes(), historical)
            self.assertEqual(native.read_bytes(), saved)

    def test_native_travel_observation_excludes_arrivals_and_never_mutates(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            first, final, other = (folder / f"{name}.bin" for name in ("first", "final", "other"))
            source = folder / "frozen.json"
            doc = fixture()
            doc["admissionWaiting"] = []
            doc["arrays"]["goalX"][0] = 1600
            doc["arrays"]["goalY"][0] = 1030
            source.write_text(json.dumps(doc))
            self.assertEqual(self.published(source, first).returncode, 0)
            source.write_text(json.dumps(doc | {"time": doc["time"] + 300}))
            self.assertEqual(self.published(source, final).returncode, 0)
            source.write_text(json.dumps(doc | {"time": doc["time"] + 300, "seed": 94}))
            self.assertEqual(self.published(source, other).returncode, 0)
            saved = {path: path.read_bytes() for path in (first, final, other)}
            def trace(lines):
                return subprocess.run([self.binary(), "observe-travel", "base"], cwd=folder, input=lines.encode(),
                                      capture_output=True, check=False, timeout=30)
            ok = trace("first.bin\t1,2\nfinal.bin\t1,2\n")
            self.assertEqual((ok.returncode, ok.stderr), (0, b""))
            self.assertEqual(json.loads(ok.stdout), {
                "scope": "neutral-historical-travel-observation-v1", "frames": 2, "active": 1,
                "unchangedWithoutUpdate": 1, "unchangedWithUpdate": 0, "longestObservedSeconds": 300,
                "endedEpisodes": 0, "endedEpisodesAtLeast300Seconds": 0,
            })
            for invalid in ("first.bin\t1\nfirst.bin\t1\n", "first.bin\t1\nother.bin\t1\n",
                            "first.bin\t1,1\n", "first.bin\t4\n",
                            "first.bin\t1\nmissing.bin\t1\n", "first.bin\t1"):
                observed = trace(invalid)
                self.assertEqual((observed.returncode, observed.stdout), (1, b""))
            self.assertEqual(saved, {path: path.read_bytes() for path in saved})

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_case_149_distinguishes_direct_motion_and_scheduled_resume(self):
        arc = Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]).resolve()
        self.assertEqual(pin(arc), "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](arc, folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFileSync} from 'node:fs';
                import {World} from './src/core.mjs';
                const world = new World(10,123);
                [world.x[0],world.y[0],world.health[0],world.hunger[0],world.energy[0]]=[1800,300,100,10,100];
                const distance=world._setDestination(0,430,350);
                world.activity[0]=1;
                world.nextDecision[0]=world.time+10000;
                const route=()=>[...world.routeNodes.slice(0,world.routeCount[0])];
                const before=route();
                writeFileSync('commute.json', JSON.stringify(world.serialize()));
                world._agentStep(0,world.time+30);
                assert.deepEqual(route(),before);
                const bits=(a)=>new Uint32Array(new Float32Array(a).buffer);
                console.log(JSON.stringify({distance, route:before, cursor:world.routeCursor[0],
                                            directBits:[...bits([world.x[0],world.y[0]])]}));
            """, cwd=ref)
            self.assertEqual((made.returncode, made.stderr), (0, b""))
            archived = json.loads(made.stdout)
            self.assertAlmostEqual(archived["distance"], 2384.720994468247, places=9)
            self.assertEqual((archived["route"], archived["cursor"], archived["directBits"]),
                             ([12, 3, 2, 1], 0, [0x44DD417A, 0x437F11BD]))
            source, native = ref / "commute.json", folder / "native"
            original = source.read_bytes()
            published = self.published(source, native)
            self.assertEqual((published.returncode, published.stderr), (0, b""))
            frozen = native.read_bytes()
            preview = invoke(self.binary(), "preview-travel", "base", native,
                             "1", ",".join(["100"] * 25))
            self.assertEqual((preview.returncode, preview.stderr), (0, b""))
            samples = [line.split(b"\t") for line in preview.stdout.splitlines()[1:]]
            self.assertEqual(len(samples), 26)
            first, final = samples[0], samples[-1]
            self.assertEqual((int(first[2]), int(final[2])), (0, 25))
            self.assertAlmostEqual(float(final[3]) - float(first[3]), 30.0, places=8)
            self.assertEqual([int(n) for n in final[14:18]], archived["route"])
            self.assertEqual(int(final[13]), archived["cursor"])
            # This scheduled sample is still waiting for its update; the
            # original case explicitly called the direct movement primitive.
            self.assertEqual(final[6:8], first[6:8])
            self.assertEqual(final[10], first[10])
            self.assertEqual(source.read_bytes(), original)
            self.assertEqual(native.read_bytes(), frozen)

            def cadence(resident="1"):
                before = native.read_bytes()
                value = invoke(self.binary(), "resident-schedule", "base", native, resident)
                self.assertEqual(native.read_bytes(), before)
                self.assertEqual((value.returncode, value.stderr), (0, b""))
                return json.loads(value.stdout)

            origin = cadence()
            self.assertEqual(origin, {
                "scope": "neutral-navigation-resident-schedule-v1", "geometry": "base",
                "resident_id": 1, "ticks": 0, "last_update_seconds": 28800,
                "lod": "distant", "period_ticks": 50, "paused": False,
                "next_due_tick": 50, "published": False,
            })
            invalid = invoke(self.binary(), "resident-schedule", "base", native, "11")
            self.assertEqual((invalid.returncode, invalid.stdout), (1, b""))
            self.assertEqual(native.read_bytes(), frozen)
            for i in range(1, 51):
                if i == 50:
                    late = cadence()
                    self.assertEqual((late["ticks"], late["next_due_tick"], late["last_update_seconds"]),
                                     (49, 50, 28800))
                step = invoke(self.binary(), "advance", native, f"commute-scheduled-step-{i}", "100")
                self.assertEqual((step.returncode, step.stderr), (0, b""))
            updated = cadence()
            self.assertEqual((updated["ticks"], updated["next_due_tick"]), (50, 100))
            self.assertAlmostEqual(updated["last_update_seconds"], 28860, places=8)
            paused = invoke(self.binary(), "set-paused", "base", native, "commute-paused-step", "pause")
            self.assertEqual((paused.returncode, paused.stderr), (0, b""))
            self.assertEqual(cadence(), updated | {"paused": True, "next_due_tick": None})

            def change(key, point, tick):
                return invoke(self.binary(), "set-destination", "base", native,
                              key, "1", *map(str, point), str(tick))

            before = native.read_bytes()
            wrong = change("commute-change-goal-a", [640, 750], 49)
            self.assertEqual((wrong.returncode, wrong.stdout), (1, b""))
            self.assertEqual(native.read_bytes(), before)
            excess = invoke(self.binary(), "set-destination", "base", native,
                            "commute-change-goal-a", "1", "640", "750", "50", "unexpected")
            self.assertEqual((excess.returncode, excess.stdout), (1, b""))
            self.assertEqual(native.read_bytes(), before)
            first = change("commute-change-goal-a", [640, 750], 50)
            self.assertEqual((first.returncode, first.stderr), (0, b""))
            self.assertEqual(json.loads(first.stdout), {
                "scope": "neutral-navigation-destination-command-v1", "outcome": "applied",
                "geometry": "base", "resident_id": 1, "goal": [640,750], "world_tick": 50,
            })
            second = change("commute-change-goal-b", [700, 690], 50)
            self.assertEqual((second.returncode, second.stderr), (0, b""))
            later = native.read_bytes()
            reopened = invoke(self.binary(), "status", native)
            self.assertEqual((reopened.returncode, reopened.stderr), (0, b""))
            resident = next(row for row in reopened.stdout.splitlines() if row.startswith(b"resident\t1\t"))
            self.assertEqual(resident.split(b"\t")[4:6], [b"700", b"690"])
            replay = change("commute-change-goal-a", [640, 750], 50)
            self.assertEqual((replay.returncode, replay.stderr), (0, b""))
            self.assertEqual(json.loads(replay.stdout), json.loads(first.stdout) | {"outcome": "replayed"})
            self.assertEqual(native.read_bytes(), later)

            checks = (self.binary(), "destination-receipt-list", "base", native)
            entries = (
                b"commute-change-goal-a\t1\t640\t750\t50\n",
                b"commute-change-goal-a\t1\t640\t750\t49\n",
                b"commute-goal-never-recorded\t1\t640\t750\t50\n",
                b"commute-change-goal-b\t1\t700\t690\t50\n",
            )
            before = (native.read_bytes(), native.stat().st_mtime_ns, set(folder.iterdir()))
            observed = invoke(*checks, input=b"".join(entries))
            self.assertEqual((observed.returncode, observed.stderr), (0, b""))
            self.assertEqual(json.loads(observed.stdout), {
                "scope": "neutral-navigation-destination-receipts-v1", "published": False,
                "results": [
                    {"outcome": "matched", "resident_id": 1, "goal": [640, 750], "world_tick": 50},
                    {"outcome": "conflict"}, {"outcome": "unknown-or-evicted"},
                    {"outcome": "matched", "resident_id": 1, "goal": [700, 690], "world_tick": 50},
                ],
            })
            for invalid_input in (entries[0] * 129, entries[0] + entries[1][:-1],
                                  entries[0] + entries[2].replace(b"640", b"NaN"),
                                  entries[0] + entries[2].replace(b"\t1\t", b"\t11\t")):
                refused = invoke(*checks, input=invalid_input)
                self.assertEqual((refused.returncode, refused.stdout), (1, b""))
            self.assertEqual((native.read_bytes(), native.stat().st_mtime_ns, set(folder.iterdir())), before)
            self.assertEqual(cadence(), updated | {"paused": True, "next_due_tick": None})

            rows_before = invoke(self.binary(), "status", native).stdout.splitlines()[2:]
            args = (self.binary(), "observer-at", "base", native,
                    "archive-observer-near", "1800", "300")
            refused = invoke(*args, "49")
            self.assertEqual((refused.returncode, refused.stdout), (1, b""))
            self.assertEqual(native.read_bytes(), before[0])
            placed = invoke(*args, "50")
            self.assertEqual((placed.returncode, placed.stderr), (0, b""))
            self.assertEqual(json.loads(placed.stdout), {
                "scope": "neutral-navigation-observer-command-v1", "outcome": "applied",
                "geometry": "base", "point": [1800, 300], "world_tick": 50,
            })
            snapshot = invoke(self.binary(), "status", native)
            self.assertEqual((snapshot.returncode, snapshot.stderr), (0, b""))
            self.assertEqual(snapshot.stdout.splitlines()[2:], rows_before)
            near = cadence()
            self.assertEqual((near["lod"], near["ticks"], near["next_due_tick"]), ("near", 50, None))
            restored_run = invoke(self.binary(), "set-paused", "base", native, "archive-observer-resume", "resume")
            self.assertEqual((restored_run.returncode, restored_run.stderr), (0, b""))
            self.assertEqual(cadence()["next_due_tick"], 51)
            step = invoke(self.binary(), "advance", native, "archive-observer-first-near", "100")
            self.assertEqual((step.returncode, step.stderr), (0, b""))
            updated_near = cadence()
            self.assertEqual((updated_near["ticks"], updated_near["next_due_tick"]), (51, 52))
            self.assertAlmostEqual(updated_near["last_update_seconds"], 28861.2, places=8)
            far = invoke(self.binary(), "observer-at", "base", native,
                         "archive-observer-far", "1100", "740", "51")
            self.assertEqual((far.returncode, far.stderr), (0, b""))
            frozen = native.read_bytes()
            repeated = invoke(*args, "50")
            self.assertEqual((repeated.returncode, repeated.stderr), (0, b""))
            self.assertEqual(json.loads(repeated.stdout), json.loads(placed.stdout) | {"outcome": "replayed"})
            self.assertEqual(native.read_bytes(), frozen)
            self.assertEqual(cadence()["lod"], "distant")

            road = (self.binary(), "road-edit", "base", native)
            close = invoke(*road, "archive-receipt-road-close", "0", "1", "closed", "51")
            reopen = invoke(*road, "archive-receipt-road-reopen", "0", "1", "open", "51")
            self.assertEqual((close.returncode, close.stderr, reopen.returncode, reopen.stderr), (0, b"", 0, b""))
            before = (native.read_bytes(), native.stat().st_mtime_ns, set(folder.iterdir()))
            queries = (
                b"road\tarchive-receipt-road-close\t1\t0\tclosed\t51\n",
                b"observer\tarchive-observer-near\t1800\t300\t50\n",
                b"road\tarchive-observer-near\t0\t1\tclosed\t51\n",
                b"observer\tarchive-observer-unknown\t1800\t300\t50\n",
                b"observer\tarchive-observer-near\t1800\t300\t51\n",
            )
            check = (self.binary(), "control-receipt-list", "base", native)
            value = invoke(*check, input=b"".join(queries))
            self.assertEqual((value.returncode, value.stderr), (0, b""))
            closed = json.loads(close.stdout)
            self.assertEqual(json.loads(value.stdout), {
                "scope": "neutral-navigation-control-receipts-v1", "published": False,
                "results": [
                    {"outcome": "matched", "kind": "road", "endpoints": [0, 1], "closed": True,
                     "changed": True, "replanned": closed["replanned"], "world_tick": 51},
                    {"outcome": "matched", "kind": "observer", "point": [1800, 300], "world_tick": 50},
                    {"outcome": "conflict"}, {"outcome": "unknown-or-evicted"}, {"outcome": "conflict"},
                ],
            })
            for invalid_input in (queries[0] * 129, queries[0] + queries[1][:-1],
                                  queries[0] + queries[1].replace(b"1800", b"NaN"),
                                  queries[0] + queries[0].replace(b"\t1\t0", b"\t13\t0")):
                refused_check = invoke(*check, input=invalid_input)
                self.assertEqual((refused_check.returncode, refused_check.stdout), (1, b""))
            self.assertEqual((native.read_bytes(), native.stat().st_mtime_ns, set(folder.iterdir())), before)
            current_road = invoke(self.binary(), "road-route", "base", native, "0", "1")
            self.assertTrue(json.loads(current_road.stdout)["reachable"])
            self.assertEqual(cadence()["lod"], "distant")
            self.assertEqual(source.read_bytes(), original)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_archived_cases_154_to_157_match_neutral_travel_observer(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {NavigationObserver} from './outils/navigation-observer.mjs';
                const traces=[];
                for (const number of [154,155,156,157]) {
                    const w=new World(number===155?2:1,93), o=new NavigationObserver(), files=[];
                    w.hunger.fill(90); w.activity.fill(4); w.state.fill(0);
                    w.time=28800;
                    if(number===155) {
                        w.routeCount.set([255,0]); w.routeCursor.fill(0);
                        w.goalX.set(w.x); w.goalY.set(w.y);
                    } else {
                        w.x[0]=700; w.y[0]=0;
                        w._setDestination(0,1600,1030); w.state[0]=0;
                        assert.ok(w.routeCount[0]>0 && w.routeCount[0]<255);
                    }
                    const observe=async()=>{
                        const ids=Array.from(w.agentIds).filter((_,i)=>w.hunger[i]>=75 && w.activity[i]===4 && w.state[i]===0);
                        const file='scope-'+number+'-'+files.length;
                        const earlier=JSON.stringify(w.serialize()); const result=o.sample(w);
                        assert.equal(JSON.stringify(w.serialize()),earlier);
                        await writeFile(file+'.json',earlier);
                        files.push({file,ids});
                        return result;
                    };
                    let r=await observe();
                    if(number===154) {
                        assert.equal(r.active,1);
                        w.time+=3600; r=await observe(); assert.equal(r.longestObservedSeconds,3600);
                        w.time+=3600; w.x[0]+=10; r=await observe(); assert.equal(r.endedEpisodes,1);
                        w.time+=3600; w.state[0]=1; r=await observe(); assert.equal(r.active,0);
                        assert.throws(()=>o.sample(w));
                    } else if (number===155) {
                        assert.equal(r.active,0);
                    } else if(number===156) {
                        w.time+=300; await observe();
                        w.time+=300; w.state[0]=1; r=await observe();
                        assert.equal(r.longestObservedSeconds,300);
                        assert.equal(r.endedEpisodesAtLeast300Seconds,1);
                    } else {
                        w.time+=240; await observe();
                        w.time+=240; w.lastUpdate[0]=w.time; r=await observe();
                        assert.equal(r.unchangedWithoutUpdate,1);
                        assert.equal(r.unchangedWithUpdate,1);
                    }
                    traces.push({number,files,result:r});
                }
                console.log(JSON.stringify(traces));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            for trace in json.loads(made.stdout):
                with self.subTest(case=trace["number"]):
                    rows, bins = [], {}
                    for row in trace["files"]:
                        source, dest = ref / (row["file"] + ".json"), folder / (row["file"] + ".bin")
                        migrated = self.published(source, dest)
                        self.assertEqual(migrated.returncode, 0, migrated.stderr)
                        selection = ",".join(map(str, row["ids"])) or "-"
                        rows.append(f"{dest.name}\t{selection}\n")
                        bins[dest] = dest.read_bytes()
                    actual = subprocess.run([self.binary(), "observe-travel", "base"], cwd=folder,
                                            input="".join(rows).encode(), capture_output=True,
                                            check=False, timeout=30)
                    self.assertEqual((actual.returncode, actual.stderr), (0, b""))
                    received = json.loads(actual.stdout)
                    self.assertEqual(received.pop("scope"), "neutral-historical-travel-observation-v1")
                    self.assertEqual(received.pop("frames"), len(rows))
                    self.assertEqual(received, trace["result"])
                    self.assertEqual(bins, {path: path.read_bytes() for path in bins})

    def test_pinned_native_preflight_rejects_bad_binary_or_non_restorable_cut(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source = folder / "frozen.json"
            doc = fixture()
            source.write_text(json.dumps(doc))
            positive = project(source, "--preflight", "--native-bin", self.binary(), "--native-sha256", pin(self.binary()))
            self.assertEqual((positive.returncode, positive.stderr), (0, b""))
            body = json.loads(positive.stdout)
            self.assertEqual(body["native_sha256"], pin(self.binary()))
            self.assertEqual(body["projection_sha256"], hashlib.sha256(project(source).stdout).hexdigest())
            self.assertIs(body["published"], False)
            self.assertEqual(set(folder.iterdir()), {source})
            for bad_native in (project(source, "--preflight", "--native-bin", self.binary(),
                                       "--native-sha256", "0" * 64), project(source, "--preflight")):
                self.assertEqual((bad_native.returncode, bad_native.stdout), (2, b""))
            source.write_text(json.dumps(doc | {"admissionWaiting": [["market", [[0, 28800]]]]}))
            self.assertEqual(project(source).returncode, 0)
            refused = project(source, "--preflight", "--native-bin", self.binary(), "--native-sha256", pin(self.binary()))
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertEqual(set(folder.iterdir()), {source})

    def test_typed_preflight_accepts_only_the_cut_the_native_engine_can_open(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "navigation.bin"
            doc = fixture()
            source.write_text(json.dumps(doc))
            def preflight():
                projection = project(source)
                self.assertEqual(projection.returncode, 0, projection.stderr)
                return subprocess.run([self.binary(), "preflight"], input=projection.stdout, cwd=folder,
                                      capture_output=True, check=False, timeout=30)
            before = set(folder.iterdir())
            proof = preflight()
            self.assertEqual((proof.returncode, proof.stderr), (0, b""))
            self.assertEqual(json.loads(proof.stdout), {
                "scope": "historical-navigation-native-preflight-v1", "geometry": "base", "population": 3,
                "ticks": 3, "closed_roads": 1, "waiting_requests": 2, "published": False,
            })
            self.assertEqual(set(folder.iterdir()), before)
            source.write_text(json.dumps(doc | {"admissionWaiting": [["market", [[0, 28800]]]]}))
            # The structural Python projection is still valid, but the
            # actual native receiver rejects a queued resident already inside.
            refused = preflight()
            self.assertEqual((refused.returncode, refused.stdout), (1, b""))
            self.assertEqual(self.published(source, native).returncode, 2)
            self.assertEqual(set(folder.iterdir()), before)

    def test_receipt_list_reconciles_real_writer_killed_before_complete_reply(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "navigation.bin"
            count = 320
            source_doc = fixture()
            sample = source_doc["arrays"]
            source_doc.update(capacity=count, admissionWaiting=[],
                              arrays={name: col[:max(1, len(col) // 3)] * count for name, col in sample.items()})
            source_doc["arrays"]["agentIds"] = list(range(1, count + 1))
            source.write_text(json.dumps(source_doc))
            published = self.published(source, native)
            self.assertEqual(published.returncode, 0, published.stderr)
            key = "navigation-kill-advance-001"
            control = folder / "uninterrupted.bin"
            self.assertEqual(invoke(self.binary(), "backup", native, control).returncode, 0)
            previous_frame = invoke(self.binary(), "render-frame", "base", native, "all")
            ordinary = invoke(self.binary(), "advance", control, key, "100")
            self.assertTrue(ordinary.stdout.startswith(b"receipt\tapplied\t4\t1\n"), ordinary.stderr)
            expected_frame = invoke(self.binary(), "render-frame", "base", control, "all")
            self.assertEqual((previous_frame.returncode, expected_frame.returncode), (0, 0))
            # Limit the pipe below the simulator's full reply. Receipt is only
            # emitted after publication; the unread snapshot prevents a full
            # acknowledgment or normal exit before we terminate the writer.
            with subprocess.Popen([self.binary(), "advance", native, key, "100"], stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE, bufsize=0, pipesize=4096) as writer:
                try:
                    self.assertTrue(select.select([writer.stdout], [], [], 10)[0], "no committed receipt from writer")
                    first_line = writer.stdout.readline()
                    self.assertEqual(first_line, b"receipt\tapplied\t4\t1\n")
                    self.assertIsNone(writer.poll())
                    writer.kill()
                    self.assertLess(writer.wait(timeout=10), 0)
                finally:
                    if writer.poll() is None:
                        writer.kill()

            original = native.read_bytes()
            self.assertEqual(original, control.read_bytes())
            after = invoke(self.binary(), "render-frame", "base", native, "all")
            self.assertEqual((after.returncode, after.stderr), (0, b""))
            self.assertEqual(after.stdout, expected_frame.stdout)
            self.assertEqual(struct.unpack_from("<8sQdI", after.stdout)[:2], (b"SMRFRM01", 4))
            self.assertNotEqual(after.stdout, previous_frame.stdout)
            for raw, accepted in ((after.stdout, True), (previous_frame.stdout, False)):
                proof = subprocess.run([self.binary(), "render-frame-verify", "base", native, "all"],
                                       input=raw, capture_output=True, check=False, timeout=30)
                self.assertEqual(proof.returncode, 0 if accepted else 1)
                self.assertEqual(bool(proof.stdout), accepted)
                self.assertEqual(native.read_bytes(), original)

            def reconcile(payload):
                return subprocess.run([self.binary(), "receipt-check-list", "base", native], input=payload,
                                      capture_output=True, check=False, timeout=30)
            queries = f"{key}\t100\n{key}\t101\nnavigation-never-sent\t100\n".encode()
            result = reconcile(queries)
            self.assertEqual((result.returncode, result.stderr), (0, b""))
            self.assertEqual(json.loads(result.stdout)["results"],
                             [{"index": 0, "outcome": "matched", "world_tick": 4, "ticks": 1},
                              {"index": 1, "outcome": "conflict"}, {"index": 2, "outcome": "unknown-or-evicted"}])
            self.assertNotIn(key.encode(), result.stdout)
            for invalid in (queries + b"bad\t100\n", queries[:-1], queries * 44, b"x" * 32769):
                refused = reconcile(invalid)
                self.assertEqual((refused.returncode, refused.stdout), (1, b""))
            self.assertEqual(native.read_bytes(), original)
            follow_up = invoke(self.binary(), "advance", native, "navigation-after-kill-001", "100")
            self.assertTrue(follow_up.stdout.startswith(b"receipt\tapplied\t5\t1\n"), follow_up.stderr)
            uninterrupted = invoke(self.binary(), "advance", control, "navigation-after-kill-001", "100")
            self.assertEqual((uninterrupted.returncode, uninterrupted.stdout), (0, follow_up.stdout))
            self.assertEqual(control.read_bytes(), native.read_bytes())
            print(json.dumps({"scope": "neutral-render-after-real-interruption-v1",
                              "exact_checkpoint": True, "exact_frame": True,
                              "rejects_stale_frame": True, "exact_continuation": True}, sort_keys=True))

    def test_typed_recovery_does_not_promote_a_complete_navigation_stage(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "frozen.json", folder / "navigation.bin"
            source.write_text(json.dumps(fixture()))
            self.assertEqual(self.published(source, native).returncode, 0)
            original = native.read_bytes()
            stage = folder / ".simumonde-stage-42-0"
            stage.write_bytes(original)

            def inspect(path, geometry="base"):
                response = invoke(self.binary(), "recovery-verify", geometry, path, stage)
                self.assertEqual((response.returncode, response.stderr), (0, b""))
                result = json.loads(response.stdout)
                self.assertEqual((result["scope"], result["geometry"], result["authority"]),
                                 ("historical-navigation-v2-recovery", geometry, "committed-path-only"))
                return result["committed"], result["staging"]

            absent = folder / "unpublished.bin"
            self.assertEqual(inspect(absent), ("missing", "valid-navigation-v2"))
            self.assertEqual(inspect(native), ("valid-navigation-v2", "valid-navigation-v2"))
            self.assertEqual(inspect(native, "east"), ("incompatible-navigation-v2", "incompatible-navigation-v2"))
            self.assertEqual(invoke(self.binary(), "status", stage).returncode, 1)
            self.assertFalse(absent.exists())
            self.assertEqual(stage.read_bytes(), original)
            stage.write_bytes(original[:len(original) // 2])
            self.assertEqual(inspect(native), ("valid-navigation-v2", "invalid-envelope"))
            self.assertEqual(native.read_bytes(), original)
            wrong = folder / "stage.bin"
            wrong.write_bytes(original)
            refused = invoke(self.binary(), "recovery-verify", "base", native, wrong)
            self.assertEqual((refused.returncode, refused.stdout), (1, b""))

    def test_east_navigation_preserves_separate_closed_and_waiting_geometry(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source, native = folder / "east.json", folder / "east.bin"
            doc = fixture()
            doc["extraMarketAccounts"] = [{"id": "market-east", "cash": 100}]
            doc["capacityOverrides"] = [["market", 0], ["market-east", 1]]
            doc["admissionWaiting"] = [["market-east", [[2, 28800]]]]
            original = json.dumps(doc).encode()
            source.write_bytes(original)
            self.assertEqual(project(source).returncode, 2)
            result = project(source, "--publish", native, "--native-bin", self.binary(),
                             "--native-sha256", pin(self.binary()), layout="v0.4.126-east")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn(b"scope\tlegacy-east-navigation-cut\n", result.stdout)
            self.assertIn(b"limit\tmarket\t0\nlimit\tmarket-east\t1\nwait\tmarket-east\t2\t28800\t28800\n",
                          result.stdout)
            before = native.read_bytes()
            self.assertEqual(invoke(self.binary(), "status", native).stdout, result.stdout)
            self.assertEqual(native.read_bytes(), before)
            # Fields belonging to an omitted domain are not re-emitted.
            doc["extraMarketAccounts"][0]["cash"] = 200
            source.write_text(json.dumps(doc))
            other = folder / "same-geometry.bin"
            second = project(source, "--publish", other, "--native-bin", self.binary(),
                             "--native-sha256", pin(self.binary()), layout="v0.4.126-east")
            self.assertEqual(second.returncode, 0, second.stderr)
            self.assertEqual(second.stdout, result.stdout)
            self.assertEqual(other.read_bytes(), before)
            doc["extraMarketAccounts"] = []
            source.write_text(json.dumps(doc))
            self.assertEqual(project(source, layout="v0.4.126-east").returncode, 2)

    @unittest.skipUnless(NODE and os.environ.get("SIMUMONDE_REFERENCE_ZIP"), "pinned private archive required")
    def test_actual_east_layout_is_migrated_without_any_economic_state(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            support = runpy.run_path(str(SCRIPTS / "verify-reference-browser.py"))
            ref = support["extract_reference"](Path(os.environ["SIMUMONDE_REFERENCE_ZIP"]), folder)
            made = invoke(NODE, "--input-type=module", "-e", """
                import assert from 'node:assert/strict';
                import {writeFile} from 'node:fs/promises';
                import {World} from './src/core.mjs';
                import {Occupancy} from './src/occupancy.mjs';
                const world = new World(3,73);
                assert.ok(world.activateEastMarket(20));
                const limit = world.occupancyPlaces().find(v=>v.id==='market-east');
                const inside = [limit.x+1,limit.y+1], outside = [limit.x-1,limit.y+1];
                assert.deepEqual(inside,[1801,781]);
                [world.x[0],world.y[0]]=inside;
                [world.x[1],world.y[1]]=outside;
                world.setRoadClosed(0,1,true);
                world._setDestination(1,...inside);
                world.setBuildingCapacity('market-east',1);
                const o=world._occupancy=new Occupancy(world.occupancyPlaces());
                o.moved(...outside,...inside);
                assert.equal(o.admit(1,...outside,...inside,world.time),false);
                const snapshot=world.serialize();
                assert.deepEqual(World.deserialize(snapshot).serialize().admissionWaiting,
                                 [['market-east',[[1,28800]]]]);
                await writeFile('east.json',JSON.stringify(snapshot));
            """, cwd=ref)
            self.assertEqual(made.returncode, 0, made.stderr)
            source, native = ref / "east.json", folder / "native-east.bin"
            bytes_before = source.read_bytes()
            record = project(source, "--publish", native, "--native-bin", self.binary(),
                             "--native-sha256", pin(self.binary()), layout="v0.4.126-east")
            self.assertEqual(record.returncode, 0, record.stderr)
            self.assertIn(b"limit\tmarket-east\t1\nwait\tmarket-east\t1\t28800\t28800\n", record.stdout)
            self.assertIn(b"closed\t0\t1\n", record.stdout)
            self.assertEqual(invoke(self.binary(), "status", native).stdout, record.stdout)
            initial = native.read_bytes()
            backup = folder / "east-backup.bin"
            self.assertEqual(invoke(self.binary(), "backup", native, backup).returncode, 0)
            self.assertEqual(backup.read_bytes(), initial)
            self.assertEqual(native.read_bytes(), initial)
            self.assertEqual(source.read_bytes(), bytes_before)
