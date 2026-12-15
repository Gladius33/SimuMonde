"""Check the execution boundary without requiring the private legacy archive."""
from contextlib import contextmanager, redirect_stderr
import io
import os
from pathlib import Path
import runpy
import stat
import sys
import tempfile
import unittest
from unittest.mock import patch


SCRIPT = Path(__file__).resolve().parents[1] / "continue-neutral-rng-cut.py"


class NeutralVerifiedParent(unittest.TestCase):
    @unittest.skipUnless(sys.platform == "linux", "directory synchronization is Linux-specific")
    def test_neutral_publication_keeps_exact_bytes_if_parent_sync_fails_after_link(self):
        module = runpy.run_path(str(SCRIPT))
        publisher = module["RNG"]
        emit = publisher["emit"]
        real_sync = os.fsync
        body = b"one complete neutral checkpoint"
        with tempfile.TemporaryDirectory() as work:
            out = Path(work) / "final"
            def refuse_before(fd):
                if stat.S_ISDIR(os.fstat(fd).st_mode):
                    self.assertFalse(out.exists())
                    raise OSError("directory cannot synchronize")
                real_sync(fd)
            with patch.object(os, "fsync", side_effect=refuse_before), self.assertRaises(OSError) as exc:
                emit(out, body)
            self.assertNotIsInstance(exc.exception, publisher["PublicationUncertain"])
            self.assertEqual(list(Path(work).iterdir()), [])

            observed = []
            def refuse_after(fd):
                if stat.S_ISDIR(os.fstat(fd).st_mode):
                    observed.append(out.exists())
                    if observed[-1]:
                        self.assertEqual(out.read_bytes(), body)
                        raise OSError("directory synchronization interrupted after link")
                real_sync(fd)
            with patch.object(os, "fsync", side_effect=refuse_after), \
                 self.assertRaises(publisher["PublicationUncertain"]):
                emit(out, body)
            self.assertEqual(observed, [False, True])
            self.assertEqual(list(Path(work).iterdir()), [out])
            with self.assertRaises(ValueError):
                emit(out, b"unexpected replay")
            self.assertEqual(out.read_bytes(), body)

    def test_uncertain_neutral_publication_has_no_success_output_and_is_not_refusal(self):
        main = runpy.run_path(str(SCRIPT))["main"]
        g = main.__globals__
        root = ({"scope":"probe"}, {"generation":1}, {}, b"original", {"pair":"reviewed"})
        frontier = ({"generation":1}, {}, None, b"checkpoint", None, "pin")
        with tempfile.TemporaryDirectory() as d:
            output = Path(d) / "successor"
            plan = {"generation":1}
            argv = ["producer", "overlay", "--overlay-sha256","pin", "--review-sha256","pin",
                    "--navigation-sha256","pin", "--admission-sha256","pin",
                    "--destination",str(output),
                    "--expect-plan-sha256",g["sha"](g["wire"](plan)),
                    "--navigation-bin","nav", "--admission-bin","adm", "--scenario-bin","rng"]
            def late_sync(fd):
                if stat.S_ISDIR(os.fstat(fd).st_mode) and output.exists():
                    raise OSError("injected late error")
                real_sync(fd)
            real_sync = os.fsync

            def portable_uncertain(target, body):
                target.write_bytes(body)
                raise g["RNG"]["PublicationUncertain"]("injected late error")

            # Linux exercises the real directory sync transition. Other
            # platforms still test the same CLI boundary without claiming
            # their producer performs a Linux-only directory sync.
            publisher_hook = (patch.object(os, "fsync", side_effect=late_sync)
                              if sys.platform == "linux"
                              else patch.dict(g["RNG"], {"emit": portable_uncertain}))
            with patch.object(sys, "argv", argv), patch.dict(g, {
                    "operation": lambda *_: plan,
                    "frontier": lambda _: (root, frontier),
                    "staged_successor": lambda *_: (b"complete", None, {}, {}, b"rng", 9),
                    "verify_root_pair": lambda *_: None,
                }), publisher_hook, \
                 patch.object(sys, "stdout", SimpleStdout()) as stdout, \
                 redirect_stderr(io.StringIO()) as stderr, self.assertRaises(SystemExit) as exc:
                main()
            self.assertEqual(exc.exception.code, 3)
            self.assertIn("may already exist", stderr.getvalue())
            self.assertIn("generation 1", stderr.getvalue())
            self.assertIn(g["sha"](output.read_bytes()), stderr.getvalue())
            self.assertEqual(stdout.buffer.getvalue(), b"")
            self.assertEqual(output.read_bytes(), b"complete")

    def test_existing_neutral_pair_may_survive_an_uncertain_acknowledgement(self):
        main = runpy.run_path(str(SCRIPT.with_name("continue-neutral-world-cut.py")))["main"]
        g = main.__globals__
        plan = {"generation": 1}
        exact = b"sealed pair bytes"
        with tempfile.TemporaryDirectory() as d:
            output = Path(d) / "successor"
            argv = ["producer", "parent", "--parent-sha256", "pin",
                    "--original-review-sha256", "pin", "--navigation-sha256", "pin",
                    "--admission-sha256", "pin", "--navigation-bin", "nav", "--admission-bin", "adm",
                    "--expect-plan-sha256", g["sha"](g["wire"](plan)), "--publish", str(output)]
            def uncertain(destination, supplied):
                self.assertEqual(supplied, exact)
                destination.write_bytes(supplied)
                raise g["NATIVE"]["PublicationUncertain"]("late simulated error")
            with patch.object(sys, "argv", argv), patch.dict(g, {
                    "load_parent": lambda _: (plan, {}, None, None),
                    "verified_step": lambda *_: (exact, {}, {}),
                    "publish_successor": uncertain,
                }), patch.object(sys, "stdout", SimpleStdout()) as stdout, \
                 redirect_stderr(io.StringIO()) as stderr, self.assertRaises(SystemExit) as exc:
                main()
            self.assertEqual(exc.exception.code, 3)
            self.assertIn(g["sha"](exact), stderr.getvalue())
            self.assertEqual(stdout.buffer.getvalue(), b"")
            self.assertEqual(output.read_bytes(), exact)

    def test_refused_initial_pair_never_draws_rng_or_stages_any_successor(self):
        main = runpy.run_path(str(SCRIPT))["main"]
        g = main.__globals__
        root = ({"scope": "probe"}, {"generation": 1}, {}, b"original", {"pair": "reviewed"})
        frontier = (root[1], root[2], None, root[3], None, "pin")
        with tempfile.TemporaryDirectory() as d:
            output = Path(d) / "successor"
            plan = {"generation": 1}
            for steps in (1, 2):
                reviewed = plan if steps == 1 else g["batch_plan"](plan, steps)
                argv = ["producer", "overlay", "--overlay-sha256", "pin", "--review-sha256", "pin",
                        "--navigation-sha256", "pin", "--admission-sha256", "pin",
                        "--destination", str(output), "--steps", str(steps),
                        "--expect-plan-sha256", g["sha"](g["wire"](reviewed)),
                        "--navigation-bin", "nav", "--admission-bin", "adm", "--scenario-bin", "rng"]
                observed = []
                def refused(_args, pair_plan, bodies, pair_review):
                    self.assertEqual((pair_plan, bodies, pair_review), (root[1], root[2], root[4]))
                    observed.append("verified before work")
                    raise ValueError("foreign initial instant")
                def no_advance(*_):
                    self.fail("attempted to stage when the initial pair was refused")
                with patch.object(sys, "argv", argv), patch.dict(g, {
                        "operation": lambda *_: plan, "frontier": lambda _: (root, frontier),
                        "verify_root_pair": refused, "apply": no_advance, "apply_batch": no_advance,
                    }), patch.object(sys, "stdout", SimpleStdout()) as stdout, \
                     redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as exc:
                    main()
                self.assertEqual(exc.exception.code, 2)
                self.assertEqual(stdout.buffer.getvalue(), b"")
                self.assertEqual(observed, ["verified before work"])
                self.assertFalse(output.exists())

    def test_refused_reconstructed_parent_never_reaches_native_advance(self):
        main = runpy.run_path(str(SCRIPT))["main"]
        g = main.__globals__
        root = ({"scope":"probe"}, {"generation":1}, {}, b"original", {"pair":"reviewed"})
        frontier = ({"generation":2}, {}, {"navigation":{}}, b"checkpoint", b"captured", "pin")
        with tempfile.TemporaryDirectory() as d:
            output = Path(d) / "successor"
            argv = ["producer", "overlay", "--overlay-sha256","pin", "--review-sha256","pin",
                    "--navigation-sha256","pin", "--admission-sha256","pin", "--parent","parent",
                    "--parent-sha256","pin", "--destination",str(output),
                    "--expect-plan-sha256",g["sha"](g["wire"]({"generation":2})),
                    "--navigation-bin","nav", "--admission-bin","adm", "--scenario-bin","rng"]
            def operation(*_):
                return {"generation":2}
            with patch.object(sys,"argv",argv), patch.dict(g,{"operation":operation}), \
                 patch.object(sys,"stdout",SimpleStdout()) as stdout:
                with patch.dict(g,{"frontier":lambda _: (root,frontier)}), \
                     patch.dict(g,{"reconstruct":lambda *_: b"another parent"}), \
                     patch.dict(g,{"apply":lambda *_: self.fail("unverified draw")}), \
                     redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as exc:
                    main()
                self.assertEqual(exc.exception.code,2)
                self.assertFalse(output.exists())
                self.assertEqual(stdout.buffer.getvalue(),b"")

    def test_reconstructed_parent_only_draws_the_next_tick(self):
        stage = runpy.run_path(str(SCRIPT))["stage_draw"]
        g = stage.__globals__
        seen = []
        @contextmanager
        def runner(_exe, _pin):
            yield object()
        def step(_run, path, tick):
            seen.append((path.read_bytes(),tick))
            path.write_bytes(b"successor")
            return 25
        def verify(_run, path, _review, raw):
            seen.append(("verified",path.read_bytes(),raw))
        with tempfile.TemporaryDirectory() as d, patch.dict(g,{"step_rng":step}), \
             patch.dict(g["RNG"],{"verify_rng":verify,"NATIVE":{"verified_linux_runner":runner}}):
            work=Path(d)
            args=type("Args",(),{"scenario_bin":Path("scenario")})()
            review={"scenario_sha256":"pin"}
            self.assertEqual(stage(args,work,review,{"generation":1},b"genesis"),(b"successor",25))
            self.assertEqual(stage(args,work,review,{"generation":4},b"checkpoint"),(b"successor",25))
        self.assertEqual(seen,[("verified",b"genesis",b"genesis"),(b"genesis",1),(b"checkpoint",4)])

    def test_batch_checks_bounds_and_publishes_nothing_on_last_stage_failure(self):
        module=runpy.run_path(str(SCRIPT))
        apply=module["apply_batch"]
        g=apply.__globals__
        with self.assertRaises(ValueError):
            module["batch_plan"]({"generation":31},3)
        seen=[]
        def stage(_args,_work,plan,_review,_pair,_bodies,_prior,_rng):
            seen.append(plan["generation"])
            if len(seen)==2:
                raise OSError("no second owner checkpoint")
            return b"first",b"pair",{},None,b"rng",1
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            args=type("Args",(),{"destination":folder/"final","same_elapsed":True})()
            first={"generation":10}
            with patch.dict(g,{"staged_successor":stage,"operation":lambda *_: {"generation":11}}), \
                 patch.dict(g["TWO"],{"next_plan":lambda *_: {"generation":11}}), \
                 self.assertRaisesRegex(OSError,"no second owner"):
                apply(args,folder,module["batch_plan"](first,2),{"cut_review_sha256":"pin"},
                      {"operators":{}},{},None,b"checkpoint")
            self.assertFalse(args.destination.exists())
        self.assertEqual(seen,[10,11])

    def test_batch_uncertain_receipt_names_final_bytes_not_intermediate(self):
        module = runpy.run_path(str(SCRIPT))
        apply = module["apply_batch"]
        g = apply.__globals__
        seen = []
        def stage(_args, _work, plan, *_):
            gen = plan["generation"]
            return bytes([gen]), b"pair", {}, None, b"rng", gen
        def emit(out, payload):
            out.write_bytes(payload)
            seen.append(payload)
            raise g["RNG"]["PublicationUncertain"]("late failure")
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            args = type("Args", (), {"destination": folder / "final", "same_elapsed": True})()
            first = {"generation": 10}
            with patch.dict(g, {"staged_successor": stage, "operation": lambda *_: {"generation": 11}}), \
                 patch.dict(g["TWO"], {"next_plan": lambda *_: {"generation": 11}}), \
                 patch.dict(g["RNG"], {"emit": emit}), \
                 self.assertRaises(module["SuccessorPublicationUncertain"]) as exc:
                apply(args, folder, module["batch_plan"](first, 2), {"cut_review_sha256": "pin"},
                      {"operators": {}}, {}, None, b"checkpoint")
            self.assertEqual(seen, [bytes([11])])
            self.assertEqual(exc.exception.generation, 11)
            self.assertEqual(exc.exception.successor_sha256, module["sha"](args.destination.read_bytes()))



class SimpleStdout:
    def __init__(self):
        self.buffer = io.BytesIO()
