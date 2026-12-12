"""Operator-input tests: no unpacked vendor code is executed."""
from hashlib import sha256
import importlib.util
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest

HERE=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location("_kit_runner_check",HERE/"run-local-study-kit.py")
runner=importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)


class StudyKitOperator(unittest.TestCase):
    def test_study_kit_requires_the_selected_engines_specific_operator_inputs(self):
        for model in runner.OPERATOR_INPUTS:
            bad=SimpleNamespace(provider_runtime=Path("/not-present"),provider_data=None,
                                provider_runtime_sha256=None,provider_data_sha256=None)
            with self.assertRaisesRegex(ValueError,"operator arguments"):
                runner.runtime_args(model,bad,Path("/not-present"),Path("/not-present"))
        with self.assertRaisesRegex(ValueError,"operator arguments"):
            runner.runtime_args("implicit",bad,Path("/not-present"),Path("/not-present"))

    def test_study_kit_pins_executable_bytes_and_preflight_never_loads_operator_paths(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            file=folder/"probe"
            body=b"literal fixture bytes; never run"
            file.write_bytes(body)
            with self.assertRaisesRegex(ValueError,"do not match"):
                runner.executable_copy(file,"0"*64,folder)
            self.assertFalse((folder/"operator-provider").exists())
            copy=runner.executable_copy(file,sha256(body).hexdigest(),folder)
            self.assertEqual(copy.read_bytes(),body)
            bad=SimpleNamespace(execute=False,provider_runtime=file,provider_data=None,
                                provider_runtime_sha256=None,provider_data_sha256=None)
            with self.assertRaisesRegex(ValueError,"explicit execute"):
                runner.run(bad)

    def test_native_receipt_rechecks_the_staged_executable_and_fictional_settings(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            probe=folder/"probe"
            settings=folder/"settings"
            probe.write_bytes(b"approved mock probe, never executed")
            settings.write_bytes(b"mock immutable settings, never parsed")
            args=SimpleNamespace(provider_runtime=probe,provider_data=settings,
                                 provider_runtime_sha256=sha256(probe.read_bytes()).hexdigest(),
                                 provider_data_sha256=None)
            fields=["simumonde-fictional-study-route-v1","physicell-1.14.2","fixture",
                    "contract-only-not-executed","no-fallback-no-coupling"]
            expected=("\t".join(fields[:3]+["native-result",fields[4]])+"\nfixture\n").encode()
            for name in ("operator-provider","tissue-settings.xml","unchanged"):
                root=folder/(name+"-private")
                root.mkdir()
                def fixture(binary,cmd,request,where,with_biogears=False):
                    self.assertEqual(root,where)
                    if name!="unchanged":
                        copy=root/name
                        copy.chmod(0o600)
                        copy.write_bytes(b"new test fixture")
                    return expected
                with patch.object(runner,"invoke",side_effect=fixture):
                    if name=="unchanged":
                        result,identity=runner.native_result(probe,args,fields,b"fixture",folder,root)
                        self.assertEqual(result,expected)
                        self.assertEqual(identity["entrypoint_sha256"],args.provider_runtime_sha256)
                    else:
                        with self.assertRaisesRegex(ValueError,"changed during private execution"):
                            runner.native_result(probe,args,fields,b"fixture",folder,root)
            self.assertEqual(probe.read_bytes(),b"approved mock probe, never executed")
            self.assertEqual(settings.read_bytes(),b"mock immutable settings, never parsed")

    def test_receipt_identity_binds_only_explicitly_checked_operator_bytes(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            probe=folder/"probe"
            settings=folder/"settings"
            probe.write_bytes(b"approved mock probe, never executed")
            settings.write_bytes(b"mock immutable settings, never parsed")
            args=SimpleNamespace(provider_runtime=probe,provider_data=settings,
                                 provider_runtime_sha256=sha256(probe.read_bytes()).hexdigest(),
                                 provider_data_sha256=None)
            argv,identity=runner.runtime_args("physicell-1.14.2",args,folder,folder)
            self.assertEqual(identity,{
                "scope":"entrypoint-and-explicit-assets-not-transitive-runtime",
                "entrypoint_sha256":args.provider_runtime_sha256,
                "fixture_settings_sha256":sha256(settings.read_bytes()).hexdigest()})
            staged=argv[-1]
            settings.write_bytes(b"changed")
            self.assertNotEqual(staged.read_bytes(),settings.read_bytes())
            self.assertNotIn(str(folder),str(identity))


class PulseRecipientPanel(unittest.TestCase):
    def test_single_pulse_study_checks_the_staged_inputs_before_accepting_output(self):
        import json
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            source=folder/"source"
            source.mkdir()
            asset=b"admitted technical test fixture"
            (source/"fixture.json").write_bytes(asset)
            module=runner.pulse_staging_module(HERE.parent)
            doc=json.dumps({"source_revision":module.REVISION,
                            "source_workbook_sha256":module.WORKBOOK_SHA,
                            "files":[["fixture.json",sha256(asset).hexdigest()]]}).encode()
            (source/module.MANIFEST).write_bytes(doc)
            probe=folder/"probe"
            probe.write_bytes(b"fixture probe, never executed")
            args=SimpleNamespace(provider_runtime=probe,provider_data=source,
                                 provider_runtime_sha256=sha256(probe.read_bytes()).hexdigest(),
                                 provider_data_sha256=sha256(doc).hexdigest())
            fields=["simumonde-fictional-study-route-v1","pulse-4.4.0","fixture",
                    "contract-only-not-executed","no-fallback-no-coupling"]
            expected=("\t".join(fields[:3]+["native-result",fields[4]])+"\nfixture\n").encode()
            for unchanged in (True,False):
                use=folder/str(unchanged)
                use.mkdir()
                def fixture(binary,cmd,request,root,with_biogears=False):
                    self.assertEqual(cmd[:1],["local-study-run-stdin"])
                    if not unchanged:
                        (cmd[2]/"fixture.json").write_bytes(b"changed test fixture")
                    return expected
                with patch.object(runner,"invoke",side_effect=fixture):
                    if unchanged:
                        result,_=runner.native_result(probe,args,fields,b"fixture",HERE.parent,use)
                        self.assertEqual(result,expected)
                    else:
                        with self.assertRaisesRegex(ValueError,"technical asset hash"):
                            runner.native_result(probe,args,fields,b"fixture",HERE.parent,use)
            self.assertEqual((source/"fixture.json").read_bytes(),asset)

    def test_isolated_snapshots_are_both_remeasured_before_accepting_output(self):
        import json
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            source=folder/"source"
            source.mkdir()
            asset=b"admitted technical test fixture"
            (source/"fixture.json").write_bytes(asset)
            module=runner.pulse_staging_module(HERE.parent)
            document=json.dumps({"source_revision":module.REVISION,
                                 "source_workbook_sha256":module.WORKBOOK_SHA,
                                 "files":[["fixture.json",sha256(asset).hexdigest()]]}).encode()
            (source/module.MANIFEST).write_bytes(document)
            pin=sha256(document).hexdigest()
            args=SimpleNamespace(provider_data=source,provider_data_sha256=pin)
            roots,provided=runner.stage_pulse_roots(args,HERE.parent,folder,True)
            self.assertEqual(provided,pin)
            self.assertEqual(len(set(roots)),2)
            self.assertEqual([(x/"fixture.json").read_bytes() for x in roots],[asset,asset])
            runner.verify_pulse_roots(HERE.parent,roots,pin)
            (roots[1]/"fixture.json").write_bytes(b"modified")
            with self.assertRaisesRegex(ValueError,"technical asset hash"):
                runner.verify_pulse_roots(HERE.parent,roots,pin)
            self.assertEqual((roots[0]/"fixture.json").read_bytes(),asset)
            self.assertEqual((source/"fixture.json").read_bytes(),asset)

    def test_timing_three_workers_require_v2_and_verify_every_private_root(self):
        import json
        engine="pulse-4.4.0"
        route=f"simumonde-fictional-study-route-v1\t{engine}\tdeclared\tcontract-only-not-executed\tno-fallback-no-coupling\n"
        tag="simumonde-fictional-copd-timing-panel-trajectory-preflight-v2"
        preflight=(route+f"{tag}\t{engine}\t2\t4000\t6000\t6\tno-model-executed\n").encode()
        request=(f"simumonde-fictional-study-router-v1\nengine\t{engine}\n\n"
                 "simumonde-fictional-copd-timing-panel-trajectory-v2\n").encode()
        runner.require_timing_preflight(preflight,engine,request)
        for out,body in ((preflight.replace(b"preflight-v2",b"preflight-v1"),request),
                         (preflight,request.replace(b"trajectory-v2",b"v1"))):
            with self.assertRaisesRegex(ValueError,"exact Pulse timing"):
                runner.require_timing_preflight(out,engine,body)
        with self.assertRaisesRegex(ValueError,"select only one"):
            runner.pulse_worker_count(True,False,True)
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            source=folder/"source"
            source.mkdir()
            asset=b"admitted technical test fixture"
            (source/"fixture.json").write_bytes(asset)
            module=runner.pulse_staging_module(HERE.parent)
            document=json.dumps({"source_revision":module.REVISION,
                                 "source_workbook_sha256":module.WORKBOOK_SHA,
                                 "files":[["fixture.json",sha256(asset).hexdigest()]]}).encode()
            (source/module.MANIFEST).write_bytes(document)
            pin=sha256(document).hexdigest()
            args=SimpleNamespace(provider_data=source,provider_data_sha256=pin)
            roots,provided=runner.stage_pulse_roots(args,HERE.parent,folder,False,False,True)
            self.assertEqual((len(set(roots)),provided),(3,pin))
            runner.verify_pulse_roots(HERE.parent,roots,pin)
            (roots[2]/"fixture.json").write_bytes(b"modified")
            with self.assertRaisesRegex(ValueError,"technical asset hash"):
                runner.verify_pulse_roots(HERE.parent,roots,pin)
            self.assertEqual((source/"fixture.json").read_bytes(),asset)

    def test_four_worker_mode_is_exclusive_and_remeasures_last_private_copy(self):
        import json
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            source=folder/"source"
            source.mkdir()
            asset=b"admitted technical test fixture"
            (source/"fixture.json").write_bytes(asset)
            module=runner.pulse_staging_module(HERE.parent)
            document=json.dumps({"source_revision":module.REVISION,
                                 "source_workbook_sha256":module.WORKBOOK_SHA,
                                 "files":[["fixture.json",sha256(asset).hexdigest()]]}).encode()
            (source/module.MANIFEST).write_bytes(document)
            pin=sha256(document).hexdigest()
            args=SimpleNamespace(provider_data=source,provider_data_sha256=pin)
            with self.assertRaisesRegex(ValueError,"select only one"):
                runner.stage_pulse_roots(args,HERE.parent,folder,True,True)
            self.assertEqual(list(folder.iterdir()),[source])
            roots,provided=runner.stage_pulse_roots(args,HERE.parent,folder,False,True)
            self.assertEqual(provided,pin)
            self.assertEqual(len(set(roots)),4)
            self.assertEqual([(x/"fixture.json").read_bytes() for x in roots],[asset]*4)
            runner.verify_pulse_roots(HERE.parent,roots,pin)
            (roots[-1]/"fixture.json").write_bytes(b"modified")
            with self.assertRaisesRegex(ValueError,"technical asset hash"):
                runner.verify_pulse_roots(HERE.parent,roots,pin)
            self.assertEqual((roots[0]/"fixture.json").read_bytes(),asset)
            with self.assertRaisesRegex(ValueError,"explicit execute"):
                runner.run(SimpleNamespace(execute=False,panel_four_workers=True))

    def test_two_workers_cannot_trigger_an_implicit_install_or_provider(self):
        with self.assertRaisesRegex(ValueError,"require explicit execute"):
            runner.run(SimpleNamespace(execute=False,panel_two_workers=True))
        with self.assertRaisesRegex(ValueError,"require a Pulse panel"):
            runner.runtime_args("biogears-8.2.0",None,None,None,True)


class BioGearsStage(unittest.TestCase):
    def test_biogears_sdk_stage_requires_all_objects_to_match_before_writing(self):
        from unittest.mock import patch
        assets=runner.load_fixed("_test_biogears_assets",
                                 HERE.parent/"tools/pulse-evaluation/biogears_assets.py")
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            source=folder/"sdk"
            source.mkdir()
            staged=folder/"staged"
            cases={name: name.encode() for name in assets.FIXED_LIBS}
            pins={name: sha256(value).hexdigest() for name,value in cases.items()}
            for name,value in cases.items():
                (source/name).write_bytes(value)
            (source/"ignored.so").write_bytes(b"untouched test bytes")
            with patch.object(assets,"FIXED_LIBS",pins):
                bad,=tuple(name for name in cases if "_cdm" in name)
                (source/bad).write_bytes(b"changed")
                with self.assertRaisesRegex(ValueError,"pinned bytes"):
                    assets.stage(source,staged)
                self.assertFalse(staged.exists())
                (source/bad).write_bytes(cases[bad])
                self.assertEqual(assets.stage(source,staged),assets.fingerprint())
                self.assertEqual({p.name:p.read_bytes() for p in staged.iterdir()},cases)

    def test_successful_biogears_receipt_requires_retained_explicit_sdk_objects(self):
        from unittest.mock import patch
        assets=runner.load_fixed("_test_biogears_assets",
                                 HERE.parent/"tools/pulse-evaluation/biogears_assets.py")
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            staged=folder/"biogears-libs"
            staged.mkdir()
            pins={name:sha256(name.encode()).hexdigest() for name in assets.FIXED_LIBS}
            for name in pins:
                (staged/name).write_bytes(name.encode())
            fields=["simumonde-fictional-study-route-v1","biogears-8.2.0","fixture",
                    "contract-only-not-executed","no-fallback-no-coupling"]
            expected=("\t".join(fields[:3]+["native-result",fields[4]])+"\nfixture\n").encode()
            with patch.object(assets,"FIXED_LIBS",pins):
                identity={"biogears_libraries_sha256":assets.fingerprint()}
                with patch.object(runner,"load_fixed",return_value=assets), \
                     patch.object(runner,"runtime_args",return_value=([],identity)), \
                     patch.object(runner,"invoke",return_value=expected):
                    self.assertEqual(runner.native_result(staged,None,fields,b"fixture",folder,folder),
                                     (expected,identity))
                    extra=staged/"unlisted.so"
                    extra.write_bytes(b"fixture, never executed")
                    with self.assertRaisesRegex(ValueError,"inventory changed"):
                        runner.native_result(staged,None,fields,b"fixture",folder,folder)
                    extra.unlink()
                    (staged/next(iter(pins))).write_bytes(b"changed test bytes")
                    with self.assertRaisesRegex(ValueError,"does not match the pinned bytes"):
                        runner.native_result(staged,None,fields,b"fixture",folder,folder)

    def test_biogears_sdk_argument_is_never_used_for_another_engine_or_dry_run(self):
        args=SimpleNamespace(provider_runtime=Path("/not-present"),provider_data=None,
                            provider_runtime_sha256="0"*64,provider_data_sha256=None,
                            biogears_libdir=Path("/unavailable"),execute=False)
        with self.assertRaisesRegex(ValueError,"only be used"):
            runner.runtime_args("roadrunner-2.11.0",args,Path("/not-present"),Path("/not-present"))
        with self.assertRaisesRegex(ValueError,"explicit execute"):
            runner.run(args)


if __name__=="__main__":
    unittest.main()
