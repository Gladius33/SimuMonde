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


if __name__=="__main__":
    unittest.main()
