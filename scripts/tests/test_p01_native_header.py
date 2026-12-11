"""Check static native header matching independent of host tools and OS."""
from pathlib import Path
import runpy
import struct
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
HEADER = runpy.run_path(str(SCRIPTS / "p01_native_header.py"))
verify = HEADER["verify_header"]


def fixture(target):
    arch, profile = target.split("-", 1)
    elf, mach, pe = HEADER["ARCH"][arch]
    if profile == "unknown-linux-gnu":
        result = bytearray(120)
        result[:7] = b"\x7fELF\x02\x01\x01"
        struct.pack_into("<HHI", result, 16, 3, elf, 1)
        struct.pack_into("<Q", result, 32, 64)
        struct.pack_into("<HHH", result, 52, 64, 56, 1)
    elif profile == "apple-darwin":
        result = bytearray(48)
        result[:4] = b"\xcf\xfa\xed\xfe"
        struct.pack_into("<IIIII", result, 4, mach, 0, 2, 2, 16)
        struct.pack_into("<IIII", result, 32, 0x18, 8, 0x02, 8)
    elif profile == "pc-windows-msvc":
        result = bytearray(240)
        result[:2] = b"MZ"
        struct.pack_into("<I", result, 60, 64)
        result[64:68] = b"PE\0\0"
        struct.pack_into("<HHIIIHH", result, 68, pe, 1, 0, 0, 0, 112, 2)
        struct.pack_into("<H", result, 88, 0x020B)
    else:
        raise AssertionError("unexpected test profile")
    return bytes(result)


class NativeHeader(unittest.TestCase):
    def test_native_headers_refuse_other_architectures_and_non_native_inputs(self):
        for profile, label in (("unknown-linux-gnu", "elf64"), ("apple-darwin", "mach-o64"),
                               ("pc-windows-msvc", "pe32-plus")):
            for arch, other in (("x86_64", "aarch64"), ("aarch64", "x86_64")):
                target = f"{arch}-{profile}"
                image = fixture(target)
                with self.subTest(target=target):
                    self.assertEqual(verify(image, target), {"format": label, "architecture": arch})
                    for bad in (image[:-1], fixture(f"{other}-{profile}"), b"#!/usr/bin/env python3"):
                        with self.assertRaises(ValueError):
                            verify(bad, target)

    def test_native_headers_refuse_malformed_tables_before_following_offsets(self):
        for target, offset, fmt, value in (
            ("x86_64-unknown-linux-gnu", 32, "<Q", 2**64 - 1),
            ("aarch64-apple-darwin", 36, "<I", 7),
            ("aarch64-apple-darwin", 44, "<I", 0x40000000),
            ("x86_64-pc-windows-msvc", 60, "<I", 0xFFFFFFFE),
            ("x86_64-pc-windows-msvc", 86, "<H", 0x2002),
        ):
            image = bytearray(fixture(target))
            struct.pack_into(fmt, image, offset, value)
            with self.subTest(target=target, offset=offset), self.assertRaises(ValueError):
                verify(bytes(image), target)
