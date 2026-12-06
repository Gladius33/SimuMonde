"""Pure parser and version-namespace tests, with no executable loaded."""
import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from p01_linux_elf_abi import EXPECTED_LOADER, ObjectVersions, check_closure, parse

HEADER=("  Class: ELF64\n  Data: 2's complement, little endian\n"
        "  Type: DYN (Position-Independent Executable file)\n  Machine: Advanced Micro Devices X86-64\n")
DYNAMIC=(" 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]\n")
REQUIRES=("Version needs section '.gnu.version_r' contains 1 entry:\n"
          "  000000: Version: 1  File: libc.so.6  Cnt: 2\n"
          "  0x0010:   Name: GLIBC_2.38  Flags: none  Version: 2\n"
          "  0x0020:   Name: GLIBC_2.39  Flags: none  Version: 3\n")


class NativeElf(unittest.TestCase):
    def test_native_elf_requires_the_named_version_namespaces_and_checks_transitive_objects(self):
        target=parse(HEADER,DYNAMIC,REQUIRES)
        self.assertEqual(target.needed,("libc.so.6",))
        self.assertEqual(target.versions_required["libc.so.6"],{"GLIBC_2.38","GLIBC_2.39"})
        def libs(names):
            return {EXPECTED_LOADER:ObjectVersions(EXPECTED_LOADER,(),{},frozenset()),
                    "libc.so.6":ObjectVersions("libc.so.6",(EXPECTED_LOADER,),{},frozenset(names))}
        self.assertEqual(check_closure({"api":target},libs(("GLIBC_2.38","GLIBC_2.39")))["api"],
                         {"dependencies":["libc.so.6"],"required_version_namespaces":2})
        for names in (("GLIBC_2.40",), ("GLIBC_2.38","GLIBC_2.40")):
            with self.assertRaises(ValueError):
                check_closure({"api":target},libs(names))
        with self.assertRaises(ValueError):
            check_closure({"api":target},{"libc.so.6":libs(())["libc.so.6"]})

    def test_native_elf_refuses_unsafe_or_incomplete_abi_metadata(self):
        for h,d,v in (
            (HEADER.replace("ELF64","ELF32"),DYNAMIC,REQUIRES),
            (HEADER,DYNAMIC.replace("libc.so.6","../libc.so.6"),REQUIRES),
            (HEADER,DYNAMIC+' 0x001 (RUNPATH) /operator/path\n',REQUIRES),
            (HEADER,DYNAMIC,REQUIRES.replace("Cnt: 2","Cnt: 3")),
            (HEADER,DYNAMIC,REQUIRES.replace("GLIBC_2.38","GLIBC_2.39")),
        ):
            with self.subTest(h=h,d=d,v=v),self.assertRaises(ValueError):
                parse(h,d,v)
        defs=("Version definition section '.gnu.version_d' contains 1 entry:\n"
              "  0x001c: Rev: 1 Flags: none Index: 2 Cnt: 1 Name: GLIBC_2.39\n")
        self.assertEqual(parse(HEADER,DYNAMIC,defs).versions_defined,{"GLIBC_2.39"})

    def test_native_loader_receipt_requires_actual_private_resolution_for_every_object(self):
        path=Path(__file__).resolve().parents[1]/"run-p01-linux-abi-smoke.py"
        spec=importlib.util.spec_from_file_location("smoke",path)
        smoke=importlib.util.module_from_spec(spec)
        spec.loader.exec_module(smoke)
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work).resolve()
            library=folder/"libraries with spaces"
            library.mkdir()
            for soname in ("libc.so.6",EXPECTED_LOADER):
                (library/soname).touch()
            out=(
                f"\tlinux-vdso.so.1 (0x0001)\n"
                f"\tlibc.so.6 => {library/'libc.so.6'} (0x0200)\n"
                f"\t/lib64/{EXPECTED_LOADER} => {library/EXPECTED_LOADER} (0x0300)\n"
            ).encode("ascii")
            self.assertEqual(smoke.mapped_objects(out,library),[EXPECTED_LOADER,"libc.so.6"])
            outside=folder/"libc.so.6"
            outside.touch()
            with self.assertRaises(ValueError):
                smoke.mapped_objects(out.replace(str(library/"libc.so.6").encode(),
                                                 str(outside).encode()),library)
            with self.assertRaises(ValueError):
                smoke.mapped_objects(out+b"\tlibother.so.6 => not found\n",library)


if __name__=="__main__":
    unittest.main()
