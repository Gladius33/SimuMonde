"""Portable checks of the exact source boundary without compiling vendor code."""
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from pinned_build_inputs import git_env, materialize


@unittest.skipUnless(shutil.which("git"),"standard git required for temporary source boundary test")
class PinnedSources(unittest.TestCase):
    def make_tree(self,p,symlink=False):
        def git(*args):
            return subprocess.check_output([shutil.which("git"),"-C",str(p),*args],env=git_env(),stderr=subprocess.DEVNULL)
        p.mkdir()
        git("init")
        (p/"Lib").mkdir()
        (p/"Lib"/"a.mo").write_bytes(b"known baseline")
        (p/"other").write_bytes(b"do not materialize")
        git("add",".")
        if symlink:
            blob=git("hash-object","-w","other").decode("ascii").strip()
            git("update-index","--add","--cacheinfo",f"120000,{blob},Lib/pointer")
        git("-c","user.name=Test","-c","user.email=test@example.test","commit","-m","fixture")
        return git("rev-parse","HEAD").decode("ascii").strip()

    def test_pinned_build_materializes_git_objects_not_mutated_worktree_bytes(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            p=folder/"repo"
            revision=self.make_tree(p)
            (p/"Lib"/"a.mo").write_bytes(b"local uncommitted content")
            (p/"Lib"/"data").write_bytes(b"private untracked content")
            out=folder/"staged"
            proof=materialize(p,revision,("Lib",),out)
            self.assertEqual(proof["revision"],revision)
            self.assertEqual((out/"Lib"/"a.mo").read_bytes(),b"known baseline")
            self.assertEqual(list((out/"Lib").iterdir()),[out/"Lib"/"a.mo"])
            self.assertFalse((out/"other").exists())

    def test_pinned_build_rejects_symlink_source_without_opening_it(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            revision=self.make_tree(folder/"repo",True)
            with self.assertRaisesRegex(ValueError,"member or type"):
                materialize(folder/"repo",revision,("Lib",),folder/"staged")


    def test_pinned_build_uses_fixed_vendor_selection_and_declines_to_clobber(self):
        from build_native_component import modelica_script,publish_local
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            script=modelica_script(folder,"fmi")
            self.assertIn(b"buildModelFMU(Physiolibrary.Fluid.Examples.Windkessel_4element",script)
            self.assertIn(b'uses=false',script)
            self.assertNotIn(b"https://",script)
            out=folder/"private"
            publish_local(out,{"clinical":False},{"fixture.csv":b"fictional data"})
            self.assertEqual((out/"fixture.csv").read_bytes(),b"fictional data")
            with self.assertRaisesRegex(ValueError,"fresh"):
                publish_local(out,{},{})

    def test_pinned_build_manifest_refuses_changed_local_artifacts_before_any_native_execution(self):
        from unittest.mock import patch
        from build_native_component import VERSION,hash_bytes,publish_local
        from pinned_build_inputs import CHEMICAL,MODEL,MSL,PHYSIO
        from test_project_trace import XML
        from test_diagnose_projection import trace
        from project_trace import write_projection
        from verify_native_build import check
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)
            out=folder/"private"
            raw=trace(0.02)
            files={"direct.csv":raw,"direct-init.xml":XML,
                   "direct-runtime.log":b"time=5,veins.pressure_start=101325\n",
                   "Windkessel_4element.fmu":b"placeholder for audited transport"}
            manifest={"schema":"simumonde-private-windkessel-build-v1","model":MODEL,
                      "compiler_version":VERSION.decode(),"direct_repeat_byte_identical":True,
                      "reproducible_export_archive_bytes_claimed":False,"numeric_regression_already_qualified":False,
                      "vendor_artifacts_distributed":False,"clinical_validation":False,
                      "source_records":{k:{"revision":v} for k,v in (("standard_library",MSL),("component_library",PHYSIO),("required_companion_library",CHEMICAL))},
                      "artifacts":{k:hash_bytes(v) for k,v in files.items()},
                      "direct_projection_sha256":hash_bytes(write_projection(raw,"direct","101325"))}
            publish_local(out,manifest,files)
            expected=hash_bytes((out/"private-build.json").read_bytes())
            with patch("verify_native_build.INSPECT") as fake_inspection:
                self.assertFalse(check(out,expected)["native_executed"])
                fake_inspection.assert_called_once()
            (out/"direct.csv").write_bytes(b"edited")
            with patch("verify_native_build.INSPECT",side_effect=AssertionError):
                with self.assertRaisesRegex(ValueError,"artifact digest"):
                    check(out,expected)


if __name__=="__main__":
    unittest.main()
