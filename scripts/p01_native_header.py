"""Bounded native executable identity check, without executing archive members."""
import struct


MAX_IMAGE = 32 * 1024 * 1024
ARCH = {
    "x86_64": (62, 0x01000007, 0x8664),
    "aarch64": (183, 0x0100000C, 0xAA64),
}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def elf(binary, machine):
    require(len(binary) >= 64 and binary[:7] == b"\x7fELF\x02\x01\x01",
            "expected a little-endian ELF64 image")
    kind, observed, version = struct.unpack_from("<HHI", binary, 16)
    table_at, = struct.unpack_from("<Q", binary, 32)
    header_size, item_size, count = struct.unpack_from("<HHH", binary, 52)
    require(kind in (2, 3) and observed == machine and version == 1
            and header_size == 64 and item_size == 56 and 0 < count <= 128
            and 64 <= table_at <= len(binary) - item_size * count,
            "ELF64 type, architecture or program header extent does not match")
    return "elf64"


def mach(binary, machine):
    require(len(binary) >= 32 and binary[:4] == b"\xcf\xfa\xed\xfe",
            "expected a thin little-endian Mach-O64 image")
    observed, _, kind, count, size = struct.unpack_from("<IIIII", binary, 4)
    require(observed == machine and kind == 2 and 0 < count <= 512
            and 8 * count <= size <= min(len(binary) - 32, 1024 * 1024),
            "Mach-O64 type, architecture or command extent does not match")
    pos, end = 32, 32 + size
    for _ in range(count):
        require(pos + 8 <= end, "truncated Mach-O64 command")
        _, step = struct.unpack_from("<II", binary, pos)
        require(8 <= step <= end - pos and step % 8 == 0, "invalid Mach-O64 command size")
        pos += step
    require(pos == end, "unclaimed Mach-O64 command bytes")
    return "mach-o64"


def pe(binary, machine):
    require(len(binary) >= 64 and binary[:2] == b"MZ", "expected a PE32+ image")
    table_at, = struct.unpack_from("<I", binary, 60)
    require(64 <= table_at <= min(len(binary) - 24, 1024 * 1024)
            and binary[table_at:table_at + 4] == b"PE\0\0", "invalid PE signature extent")
    observed, count, _, _, _, optional, flags = struct.unpack_from("<HHIIIHH", binary, table_at + 4)
    start = table_at + 24
    require(observed == machine and 0 < count <= 96 and optional >= 112
            and bool(flags & 0x0002) and not (flags & 0x2000)
            and start + optional + count * 40 <= len(binary),
            "PE type, architecture or section extent does not match")
    require(binary[start:start + 2] == b"\x0b\x02", "expected the PE32+ optional header")
    return "pe32-plus"


def verify_header(binary, target):
    """Match only the image format, declared machine and basic header bounds."""
    require(isinstance(binary, bytes) and 0 < len(binary) <= MAX_IMAGE, "invalid native image length")
    arch, separator, profile = target.partition("-")
    require(separator and arch in ARCH, "unknown runtime architecture")
    formats = {
        "unknown-linux-gnu": (elf, ARCH[arch][0]),
        "apple-darwin": (mach, ARCH[arch][1]),
        "pc-windows-msvc": (pe, ARCH[arch][2]),
    }
    require(profile in formats, "unknown runtime target profile")
    check, machine = formats[profile]
    return {"format": check(binary, machine), "architecture": arch}
