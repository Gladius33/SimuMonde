"""Portable membership and policy checks for the installed independent physiology kit."""
import importlib.util
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest

PARENT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("_independent_pair_kit_test", PARENT / "run-independent-pair-kit.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)
kit = runner.KIT
REV = "a"*40
PIN = "b"*64


def args(action, **extra):
    native = dict.fromkeys(runner.NATIVE)
    base = dict(action=action,kind="quiet",request=None,receipt=None,receipt_sha256=None)
    return SimpleNamespace(**(base|native|extra))


class PairKit(unittest.TestCase):
    def test_exact_independent_kit_does_not_bundle_provider_or_checkpoint(self):
        with tempfile.TemporaryDirectory() as work:
            path=Path(work)/"pair.zip"
            files={name:b"trusted source" for name in kit.helper_paths(False,with_pair=True)}
            files[kit.ARCHIVE]=b"exact Rust artifact"
            files[kit.MANIFEST]=kit.canonical(kit.metadata(files,REV,with_pair=True))
            raw=kit.encode(files)
            path.write_bytes(raw)
            for wrong in ({},{"with_replay":True},{"with_pair":True,"with_router":True}):
                with self.assertRaises(ValueError):
                    kit.check_kit(path,kit.sha(raw),REV,**wrong)
            m,b=kit.check_kit(path,kit.sha(raw),REV,with_pair=True)
            self.assertEqual(m["schema"],kit.PAIR_SCHEMA)
            self.assertFalse(m["includes_native_provider"])
            self.assertEqual(b,files)
            self.assertIn("scripts/run-independent-pair-kit.py",b)
            for asset in ("external/engine","external/bio.so","raw.pulse-state","operator.json"):
                wrong=kit.encode(files|{asset:b"not allowed"})
                path.write_bytes(wrong)
                with self.assertRaises(ValueError):
                    kit.check_kit(path,kit.sha(wrong),REV,with_pair=True)

    def test_pair_kit_offline_modes_cannot_accept_native_inputs(self):
        request,receipt=(Path("not read by policy") for _ in range(2))
        runner.validate(args("preflight",request=request))
        runner.validate(args("verify",receipt=receipt,receipt_sha256=PIN))
        with self.assertRaises(ValueError):
            runner.validate(args("preflight",request=request,pulse=request))
        with self.assertRaises(ValueError):
            runner.validate(args("verify",receipt=receipt,receipt_sha256=PIN,manifest_sha256=PIN))
        with self.assertRaises(ValueError):
            runner.validate(args("capture",request=request,receipt=receipt))
        native={key:PIN if key.endswith("sha256") else request for key in runner.NATIVE}
        runner.validate(args("capture",request=request,receipt=receipt,**native))
        runner.validate(args("recompute",receipt=receipt,receipt_sha256=PIN,**native))
        with self.assertRaises(ValueError):
            runner.validate(args("recompute",request=request,receipt=receipt,receipt_sha256=PIN,**native))

    def test_pair_kit_binds_kind_provenance_and_nonexecuting_state(self):
        scope=dict(native_executed=False,providers_combined=False,clinical_validation=False,sample_pairs=4)
        base=scope|dict(status="verify",receipt_sha256=PIN,
                        provider_revisions={"pulse-4.4.0":"5e29e5b","biogears-8.2.0":"4195c28b"})
        selected=args("verify",receipt=Path("inert"),receipt_sha256=PIN)
        self.assertEqual(runner.result_scope(selected,base),base)
        for bad in (base|{"native_executed":True},base|{"receipt_sha256":"0"*64},
                    base|{"providers_combined":True},base|{"within_provider_nonzero_samples":{}}):
            with self.assertRaises(ValueError):
                runner.result_scope(selected,bad)
        p=scope|dict(schema="simumonde-independent-pair-preflight-v1",kind="quiet",request_sha256=PIN)
        self.assertEqual(runner.result_scope(args("preflight"),p,PIN),p)
        with self.assertRaises(ValueError):
            runner.result_scope(args("preflight",kind="exercise"),p,PIN)


if __name__=="__main__":
    unittest.main()
