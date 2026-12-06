"""Synthetic and host-independent loader requirement checks for the pure Rust kit."""
import hashlib
import json
from pathlib import Path
import runpy
import struct
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

i = runpy.run_path(str(Path(__file__).resolve().parents[1]/"install-p01-runtime.py"))
TARGET = "x86_64-unknown-linux-gnu"
REV = "1"*40
PROGRAM = "simumonde-medical"


def linked_object():
    start = 0x400000
    out = bytearray(1024)
    ident = b"\x7fELF\x02\x01\x01"+bytes(9)
    struct.pack_into("<16sHHIQQQIHHHHHH",out,0,ident,3,62,1,0,64,0,0,64,56,3,0,0,0)
    loader = b"/lib64/ld-linux-x86-64.so.2\0"
    strings = b"\0libc.so.6\0libm.so.6\0GLIBC_2.9\0GLIBC_2.34\0GLIBC_2.10\0"
    struct.pack_into("<IIQQQQQQ",out,64,1,5,0,start,start,len(out),len(out),4096)
    struct.pack_into("<IIQQQQQQ",out,120,2,4,288,start+288,start+288,80,80,8)
    struct.pack_into("<IIQQQQQQ",out,176,3,4,240,start+240,start+240,len(loader),len(loader),1)
    out[240:240+len(loader)] = loader
    out[512:512+len(strings)] = strings
    for j,(tag,value) in enumerate(((5,start+512),(10,len(strings)),(0x6ffffffe,start+640),
                                    (0x6fffffff,2),(0,0))):
        struct.pack_into("<qQ",out,288+16*j,tag,value)
    struct.pack_into("<HHIII",out,640,1,2,strings.index(b"libc"),32,16)
    struct.pack_into("<HHIII",out,656,1,1,strings.index(b"libm"),48,0)
    for j,(label,link) in enumerate(((b"GLIBC_2.9",16),(b"GLIBC_2.34",0),(b"GLIBC_2.10",0))):
        struct.pack_into("<IHHII",out,672+16*j,0,0,2+j,strings.index(label),link)
    return out


def runtime(binary):
    digest=lambda b:hashlib.sha256(b).hexdigest()
    a={"schema":1,"package":"simumonde-p01-runtime","revision":REV,"target":TARGET,
       "compiler":"rustc 1.100.1 (20ddd0171 2026-11-25)","profile":"release","executable":PROGRAM,
       "executable_size":len(binary),"executable_sha256":digest(binary),"intended_use":"fictional-simulation"}
    files={PROGRAM:binary,"README.txt":b"fictional proof only\n",
           "RUNTIME.json":(json.dumps(a,sort_keys=True,separators=(",",":"))+"\n").encode()}
    files["SHA256SUMS"]="".join(f"{digest(v)}  {k}\n" for k,v in sorted(files.items())).encode()
    return i["canonical_archive"](files,PROGRAM),files


class StandaloneHostAbi(unittest.TestCase):
    def test_p01_linux_floor_reads_loader_view_and_numeric_version_order(self):
        binary=bytes(linked_object())
        self.assertEqual(i["gnu_libc_floor"](binary,TARGET),"2.34")
        with patch.object(i["os"],"confstr",create=True,return_value="glibc 2.9"):
            self.assertEqual(i["check_linux_host"](binary,TARGET),("2.34","2.9",False))
        with patch.object(i["os"],"confstr",create=True,return_value="glibc 2.34.0"):
            self.assertEqual(i["check_linux_host"](binary,TARGET),("2.34","2.34.0",True))

    def test_p01_linux_floor_refuses_malformed_or_ambiguous_loader_requirements(self):
        original=linked_object()
        for offset,fmt,value in ((18,"<H",183),(120+16,"<Q",0x400000+289),
                                 (288+2*16+8,"<Q",0x401000),(656+8,"<I",16),
                                 (672+12,"<I",0),(288+3*16+8,"<Q",65)):
            with self.subTest(offset=offset):
                altered=bytearray(original)
                struct.pack_into(fmt,altered,offset,value)
                with self.assertRaises(ValueError):
                    i["gnu_libc_floor"](bytes(altered),TARGET)
        with self.assertRaises(ValueError):
            i["gnu_libc_floor"](bytes(original), "aarch64-unknown-linux-gnu")
        with self.assertRaises(ValueError):
            i["gnu_libc_floor"](bytes(original[:700]),TARGET)

    def test_p01_linux_host_abi_and_insufficient_install_do_not_execute_or_publish(self):
        archive,files=runtime(bytes(linked_object()))
        pin=hashlib.sha256(archive).hexdigest()
        with TemporaryDirectory() as work:
            folder=Path(work)
            artifact=folder/"runtime.tar"
            artifact.write_bytes(archive)
            with patch.object(i["os"],"confstr",create=True,return_value="glibc 2.33"), \
                    patch.object(i["subprocess"],"check_output") as execute:
                proof=i["host_abi"](artifact,pin,REV,TARGET,PROGRAM)
                self.assertEqual(proof["gnu_libc_symbol_floor"],"2.34")
                self.assertFalse(proof["host_has_declared_glibc_floor"])
                self.assertFalse(proof["installed"] or proof["executed"])
                with self.assertRaisesRegex(ValueError,"older than the runtime symbol floor"):
                    i["install"](artifact,folder/"blocked",pin,REV,TARGET,PROGRAM)
                self.assertFalse((folder/"blocked").exists())
                i["write_members"](folder/"existing",files,PROGRAM)
                with self.assertRaisesRegex(ValueError,"older than the runtime symbol floor"):
                    i["smoke"](folder/"existing",pin,REV,TARGET,PROGRAM)
                execute.assert_not_called()



class StandaloneBuildComparison(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.work = Path(work.name)
        self.tool = runpy.run_path(str(Path(__file__).resolve().parents[1] / "compare-p01-builds.py"))
        self.digest = self.tool["UNPACK"]["digest"]
        verified_target = patch.dict(self.tool["UNPACK"]["native_target"].__globals__,
                                     {"native_target": lambda: TARGET})
        verified_target.start()
        self.addCleanup(verified_target.stop)

    def kit(self, name, binary, installer=b"not Python; must not be executed"):
        archive, files = runtime(binary)
        tool = self.tool["UNPACK"]
        bundle = {"INSTALL.txt": b"fictional proof only\n", "install-p01-runtime.py": installer,
                  "runtime.tar": archive}
        manifest = {"schema": tool["SCHEMA"], "revision": REV, "target": TARGET,
                    **{field: self.digest(bundle[key]) for key, field in tool["DIGESTS"].items()}}
        bundle["KIT.json"] = (json.dumps(manifest, sort_keys=True, separators=(",", ":")) + "\n").encode()
        raw = tool["canonical_zip"](bundle)
        path = self.work / name
        path.write_bytes(raw)
        return path, self.digest(raw)

    def test_p01_compare_distinguishes_identical_kits_and_executable_only_drift(self):
        native = bytes(linked_object())
        left = self.kit("a.zip", native)
        same = self.kit("same.zip", native)
        modified = self.kit("b.zip", native[:-1] + b"X")
        exact = self.tool["compare"](*left, *same, REV)
        diff = self.tool["compare"](*left, *modified, REV)
        self.assertTrue(exact["kit_byte_identical"] and exact["executable_byte_identical"])
        self.assertEqual(exact["changed_runtime_members"], [])
        self.assertFalse(diff["kit_byte_identical"] or diff["executable_byte_identical"])
        self.assertEqual(diff["changed_kit_members"], ["KIT.json", "runtime.tar"])
        self.assertEqual(diff["changed_runtime_members"], ["RUNTIME.json", "SHA256SUMS", PROGRAM])
        self.assertFalse(diff["executables_run"] or diff["build_environment_attributed"])
        self.assertEqual(diff["linux_abi"], {"left_floor": "2.34", "right_floor": "2.34", "same_floor": True,
                                            "scope": "gnu-libc-version-requirements-only"})
        with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
            self.tool["compare"](*left, modified[0], left[1], REV)

    def test_p01_compare_reports_distinct_gnu_symbol_floors(self):
        native = bytes(linked_object())
        a = self.kit("a.zip", native)
        b = self.kit("b.zip", native.replace(b"GLIBC_2.34", b"GLIBC_2.41"))
        result = self.tool["compare"](*a, *b, REV)
        self.assertEqual(result["linux_abi"]["left_floor"], "2.34")
        self.assertEqual(result["linux_abi"]["right_floor"], "2.41")
        self.assertFalse(result["linux_abi"]["same_floor"])

    def test_p01_compare_binds_receipts_to_distinct_exact_kits(self):
        native = bytes(linked_object())
        a = self.kit("a.zip", native)
        b = self.kit("b.zip", native[:-1] + b"X")

        def receipt(name, kit):
            identity = self.tool["inspect"](*kit, REV)[2]
            raw = json.dumps({**identity, "schema": "simumonde-p01-recipient-receipt-v1",
                              "scope": "fictional-runtime-qualification", "target": TARGET,
                              "revision": REV, "accepted": True, "installed": True,
                              "calculated_signed_nmol": [0, 4, -4], "exact_restart_suffix_steps": [1, 2]}).encode()
            path = self.work / name
            path.write_bytes(raw)
            return path, self.digest(raw)

        l, r = receipt("left.json", a), receipt("right.json", b)
        report = self.tool["compare"](*a, *b, REV, (l, r))
        self.assertTrue(report["prior_recipient_receipts"]["both_show_same_bounded_fictional_acceptance"])
        self.assertFalse(report["executables_run"])
        with self.assertRaisesRegex(ValueError, "does not bind"):
            self.tool["compare"](*a, *b, REV, (r, l))
        with self.assertRaisesRegex(ValueError, "receipt digest mismatch"):
            self.tool["compare"](*a, *b, REV, (l, (r[0], l[1])))


if __name__ == "__main__":
    unittest.main()
