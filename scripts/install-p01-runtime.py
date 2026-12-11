#!/usr/bin/env python3
"""Install or test an already-built P01 runtime without Cargo, Rust or Git.

Both commands require an explicitly trusted archive SHA-256 and source revision.
An adjacent checksum file is not a trust source. This tool cannot authenticate
who supplied the expected values or qualify the fictional model for clinical use.
"""

import argparse
import hashlib
import hmac
import io
import json
import os
from pathlib import Path
import platform
import re
import stat
import struct
import subprocess
import tarfile
import tempfile

LIMIT = 32 * 1024 * 1024
SMALL = 8192
BIN = "simumonde-medical"
TARGETS = {
    "Linux": "unknown-linux-gnu",
    "Darwin": "apple-darwin",
    "Windows": "pc-windows-msvc",
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def read_regular(path, limit):
    before = path.lstat()
    require(stat.S_ISREG(before.st_mode), "expected a regular file, not a link")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    flags |= getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as source:
        actual = os.fstat(source.fileno())
        require(stat.S_ISREG(actual.st_mode) and 0 < actual.st_size <= limit,
                "file is empty, oversized, or not regular")
        data = source.read(limit + 1)
    require(len(data) == actual.st_size, "file size changed while reading")
    return data


def native():
    os_name = platform.system()
    machine = platform.machine().lower()
    machine = {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    require(os_name in TARGETS and machine in {"x86_64", "aarch64"},
            "unsupported native OS or architecture")
    executable = BIN + (".exe" if os_name == "Windows" else "")
    return f"{machine}-{TARGETS[os_name]}", executable


def gnu_libc_floor(binary, target):
    """Read the ELF loader's bounded version-need table without executing it."""
    machines = {"x86_64-unknown-linux-gnu": (62, b"/lib64/ld-linux-x86-64.so.2"),
                "aarch64-unknown-linux-gnu": (183, b"/lib/ld-linux-aarch64.so.1")}
    require(target in machines and isinstance(binary, bytes) and 64 <= len(binary) <= LIMIT,
            "unsupported GNU ELF runtime")
    machine, interpreter = machines[target]
    ident, kind, arch, version, _, ph_at, _, _, eh_size, ph_size, ph_count, *_ = struct.unpack_from(
        "<16sHHIQQQIHHHHHH", binary)
    require(ident[:7] == b"\x7fELF\x02\x01\x01" and kind in (2, 3) and arch == machine
            and version == 1 and eh_size == 64 and ph_size == 56 and 0 < ph_count <= 128
            and eh_size <= ph_at and ph_at + ph_size * ph_count <= len(binary),
            "invalid native GNU ELF header")
    loads, dynamic, loader = [], None, None
    for i in range(ph_count):
        tag, _, offset, addr, _, size, mem, _ = struct.unpack_from("<IIQQQQQQ", binary, ph_at + 56*i)
        if tag in (1, 2, 3):
            require(offset <= len(binary) and size <= len(binary)-offset and size <= mem,
                    "invalid GNU ELF segment")
        if tag == 1 and size:
            loads.append((addr, offset, size))
        elif tag == 2:
            require(dynamic is None and 16 <= size <= 65536 and size % 16 == 0,
                    "invalid GNU ELF dynamic segment")
            dynamic = (offset, size, addr)
        elif tag == 3:
            require(loader is None and size == len(interpreter)+1,
                    "unexpected GNU ELF interpreter")
            loader = binary[offset:offset+size]
    require(loader == interpreter+b"\0" and dynamic is not None, "missing native GNU ELF loader")

    def mapped(address, length):
        matches = [(offset + address-start, offset+size) for start,offset,size in loads
                   if start <= address and address-start+length <= size]
        require(len(matches) == 1, "invalid or ambiguous GNU ELF dynamic address")
        return matches[0]

    values = {}
    start, size, address = dynamic
    require(mapped(address,size)[0] == start, "GNU ELF dynamic bytes are not bound to a load segment")
    terminated = False
    for offset in range(start, start+size, 16):
        tag,val = struct.unpack_from("<qQ", binary, offset)
        if tag == 0:
            terminated = True
            break
        if tag in (5, 10, 0x6ffffffe, 0x6fffffff):  # STRTAB, STRSZ, VERNEED, VERNEEDNUM
            require(tag not in values, "duplicate GNU ELF version table field")
            values[tag] = val
    require(terminated and set(values) == {5,10,0x6ffffffe,0x6fffffff}
            and 0 < values[10] <= 1024*1024 and 0 < values[0x6fffffff] <= 64,
            "missing bounded GNU ELF version requirements")
    names_at,_ = mapped(values[5],values[10])
    names = binary[names_at:names_at+values[10]]

    def name(index):
        require(index < len(names), "GNU ELF version name is out of bounds")
        end = names.find(b"\0", index, min(len(names),index+129))
        require(end > index and re.fullmatch(rb"[A-Za-z0-9_.+-]+", names[index:end]),
                "invalid GNU ELF version name")
        return names[index:end]

    at, end = mapped(values[0x6ffffffe],16)
    origin = at
    end = min(end,at+1024*1024)
    libraries, occupied, requirements = set(), set(), []
    wanted = set()
    entries = 0

    def claim(offset):
        key = offset-origin
        require(0 <= key and key % 4 == 0 and offset+16 <= end, "unbounded GNU ELF version record")
        cells = set(range(key,key+16,4))
        require(not (cells & occupied), "overlapping GNU ELF version records")
        occupied.update(cells)

    count = values[0x6fffffff]
    for i in range(count):
        claim(at)
        ver, n, lib, aux, onward = struct.unpack_from("<HHIII",binary,at)
        entries += n
        file = name(lib)
        require(ver==1 and 0<n<=1024 and entries<=4096 and file not in libraries and aux>=16,
                "invalid GNU ELF library requirements")
        libraries.add(file)
        if i+1 == count:
            require(onward==0, "unexpected final GNU ELF version link")
        else:
            require(onward>=16 and at+onward+16<=end, "invalid GNU ELF version link")
        requirements.append((at+aux,n))
        at+=onward
    # Some linkers put library records side by side and the auxiliaries in
    # another part of the same table. Reject overlap, not that legal layout.
    for cursor,n in requirements:
        for j in range(n):
            claim(cursor)
            _,_,_,ref,jump=struct.unpack_from("<IHHII",binary,cursor)
            label=name(ref)
            if label.startswith(b"GLIBC_"):
                label=label[6:].decode("ascii")
                require(re.fullmatch(r"[0-9]{1,5}(?:\.[0-9]{1,5}){1,3}", label),
                        "unsupported nonnumeric GNU libc version requirement")
                wanted.add(label)
            if j+1==n:
                require(jump==0, "unexpected final GNU ELF requirement link")
            else:
                require(jump>=16, "invalid GNU ELF requirement link")
                cursor+=jump
    require(wanted, "GNU libc symbol floor could not be established")
    return max(wanted,key=lambda value: (libc_version_key(value),value))


def libc_version_key(version):
    require(isinstance(version,str) and re.fullmatch(r"[0-9]{1,5}(?:\.[0-9]{1,5}){1,3}",version),
            "invalid GNU libc version")
    parts=tuple(map(int,version.split(".")))
    return parts+(0,)*(4-len(parts))


def check_linux_host(binary,target):
    floor=gnu_libc_floor(binary,target)
    host=os.confstr("CS_GNU_LIBC_VERSION")
    require(isinstance(host,str) and host.startswith("glibc "), "GNU libc version unavailable on the host")
    actual=host[6:]
    return floor,actual,libc_version_key(actual)>=libc_version_key(floor)


def expected_members(program):
    return {
        "README.txt": SMALL,
        "RUNTIME.json": SMALL,
        "SHA256SUMS": SMALL,
        program: LIMIT,
    }


def archive_members(raw, program):
    allowed = expected_members(program)
    payload = {}
    # Do not let tarfile consume unbounded extension metadata before we see
    # a member. This archive format uses exactly four canonical USTAR
    # regular-file headers. Bound each header and its content before parsing.
    offset = 0
    for _ in range(len(allowed)):
        require(offset + tarfile.BLOCKSIZE <= len(raw), "incomplete tar header")
        header = raw[offset:offset + tarfile.BLOCKSIZE]
        require(header[156:157] == tarfile.REGTYPE and header[257:265] == b"ustar\x0000",
                "expected ordinary USTAR members, not extensions or links")
        member = tarfile.TarInfo.frombuf(header, encoding="ascii", errors="strict")
        require(member.name in allowed and member.name not in payload
                and 0 < member.size <= allowed[member.name],
                "unknown, duplicate or unbounded runtime member")
        begin = offset + tarfile.BLOCKSIZE
        end = begin + member.size
        require(end <= len(raw), "incomplete runtime member")
        payload[member.name] = raw[begin:end]
        offset = begin + ((member.size + 511) // 512) * 512
    require(set(payload) == set(allowed), "runtime is missing an expected member")
    return payload


def canonical_archive(files, program):
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for name, raw in sorted(files.items()):
            member = tarfile.TarInfo(name)
            member.size = len(raw)
            member.mode = 0o755 if name == program else 0o644
            member.mtime = member.uid = member.gid = 0
            tar.addfile(member, io.BytesIO(raw))
    raw = stream.getvalue()
    require(len(raw) <= LIMIT, "canonical runtime archive exceeds the bound")
    return raw


def validate(files, revision, target, program):
    manifest = json.loads(files["RUNTIME.json"].decode("ascii"))
    require(isinstance(manifest, dict), "runtime manifest is not a typed record")
    compiler = manifest.get("compiler")
    require(isinstance(compiler, str)
            and re.fullmatch(r"rustc [0-9]+\.[0-9]+\.[0-9]+ \([a-f0-9]+ [0-9-]+\)", compiler),
            "unsupported compiler provenance label")
    binary = files[program]
    expected = {
        "schema": 1,
        "package": "simumonde-p01-runtime",
        "revision": revision,
        "target": target,
        "compiler": compiler,
        "profile": "release",
        "executable": program,
        "executable_size": len(binary),
        "executable_sha256": sha256(binary),
        "intended_use": "fictional-simulation",
    }
    canonical = (json.dumps(expected, sort_keys=True, separators=(",", ":")) + "\n").encode("ascii")
    require(files["RUNTIME.json"] == canonical,
            "runtime manifest differs from the trusted revision, native target, or executable")
    sums = "".join(
        f"{sha256(raw)}  {name}\n"
        for name, raw in sorted(files.items()) if name != "SHA256SUMS"
    ).encode("ascii")
    require(hmac.compare_digest(files["SHA256SUMS"], sums), "runtime member checksums disagree")
    return expected


def write_members(directory, files, program):
    # Exclusive directory creation refuses any existing file, directory or
    # symlink. The caller should choose a parent directory they control.
    directory.mkdir(mode=0o700)
    created = []
    try:
        for name, raw in sorted(files.items()):
            path = directory / name
            with path.open("xb") as output:
                created.append(path)
                output.write(raw)
            if name == program and os.name != "nt":
                path.chmod(0o755)
    except BaseException:
        for path in reversed(created):
            path.unlink()
        try:
            directory.rmdir()
        except OSError:
            pass  # do not delete unexpected entries
        raise


def verified_bytes(raw, trust_sha, revision, target, program):
    """Authenticate in memory without executing or writing a package member."""
    require(0 < len(raw) <= LIMIT, "runtime archive is outside bounds")
    require(hmac.compare_digest(sha256(raw), trust_sha), "archive does not match the trusted SHA-256")
    files = archive_members(raw, program)
    manifest = validate(files, revision, target, program)
    require(raw == canonical_archive(files, program), "archive is not in canonical runtime format")
    return manifest, files


def verified_archive(archive, trust_sha, revision, target, program):
    return verified_bytes(read_regular(archive, LIMIT), trust_sha, revision, target, program)


def require_linux_host(files, program, target):
    if target.endswith("-unknown-linux-gnu"):
        floor,host,met=check_linux_host(files[program],target)
        require(met,f"GNU libc {host} is older than the runtime symbol floor {floor}")


def install(archive, directory, trust_sha, revision, target, program):
    manifest,files = verified_archive(archive, trust_sha, revision, target, program)
    require_linux_host(files, program, target)
    write_members(directory, files, program)
    return manifest


def smoke(directory, trust_sha, revision, target, program):
    require(stat.S_ISDIR(directory.lstat().st_mode), "installed runtime must be a real directory")
    allowed = expected_members(program)
    with os.scandir(directory) as entries:
        names = {entry.name for _, entry in zip(range(5), entries)}
    require(names == set(allowed), "installed directory has missing or unexpected entries")
    files = {name: read_regular(directory / name, limit) for name, limit in allowed.items()}
    # A mutable local manifest is not a trust anchor. Reconstruct the exact
    # archive from the installed bytes and check the same trusted digest.
    require(hmac.compare_digest(sha256(canonical_archive(files, program)), trust_sha),
            "installed files do not reproduce the trusted archive")
    manifest = validate(files, revision, target, program)
    require_linux_host(files, program, target)
    with tempfile.TemporaryDirectory(prefix="simumonde-runtime-smoke-") as root:
        work = Path(root) / "runtime"
        write_members(work, files, program)
        executable = work / program

        def run(*args):
            return subprocess.check_output([executable, *args], cwd=work, timeout=15)

        rows = run("calculated-scenario").decode("ascii").splitlines()
        data = [row.split("\t") for row in rows[5:]]
        require(len(rows) == 8 and rows[1] == "fixture=calculated-scenario"
                and [row[7:9] for row in data] == [
                    ["none", "0"], ["air-to-fluid", "4"], ["fluid-to-air", "4"]
                ] and [row[-1] for row in data] == ["100"] * 3,
                "installed runtime did not reproduce the calculated fixture")
        full = run("passive-scenario").splitlines(keepends=True)
        require(len(full) == 8 and full[1].strip() == b"fixture=passive-scenario",
                "wrong installed runtime passive trace")
        for split in (1, 2):
            save = work / f"split-{split}.bin"
            run("passive-save", str(split), save)
            before = read_regular(save, 4096)
            require(run("passive-resume", save) == b"".join(full[:5] + full[5 + split:])
                    and read_regular(save, 4096) == before,
                    "installed runtime did not resume the exact fixture suffix")
    return manifest | {"executed": True, "calculated_signed_nmol": [0, 4, -4],
                       "exact_restart_suffix_steps": [1, 2]}


def host_abi(archive, trust_sha, revision, target, program):
    require(target.endswith("-unknown-linux-gnu"), "standalone host ABI inspection requires Linux GNU")
    manifest,files = verified_archive(archive, trust_sha, revision, target, program)
    minimum,host,met=check_linux_host(files[program],target)
    return {
        "schema": "simumonde-p01-standalone-linux-host-abi-v1",
        "scope": "gnu-libc-version-requirements-only",
        "revision": revision, "target": target,
        "executable_sha256": manifest["executable_sha256"],
        "gnu_libc_symbol_floor": minimum, "host_gnu_libc": host,
        "host_has_declared_glibc_floor": met,
        "installed": False, "executed": False, "clinical_validation": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="operation", required=True)
    pack = modes.add_parser("install")
    pack.add_argument("archive", type=Path)
    pack.add_argument("--install-dir", type=Path, required=True)
    accept = modes.add_parser("smoke")
    accept.add_argument("--install-dir", type=Path, required=True)
    abi = modes.add_parser("host-abi", help="inspect GNU libc version requirements without extracting or running a trusted archive")
    abi.add_argument("archive", type=Path)
    for mode in (pack, accept, abi):
        mode.add_argument("--expect-sha256", required=True)
        mode.add_argument("--expect-revision", required=True)
    args = parser.parse_args()
    try:
        require(re.fullmatch(r"[a-f0-9]{64}", args.expect_sha256), "expected a lowercase archive SHA-256")
        require(re.fullmatch(r"[a-f0-9]{40}|[a-f0-9]{64}", args.expect_revision),
                "expected a full lowercase Git revision")
        target, program = native()
        if args.operation == "install":
            result = install(
                args.archive, args.install_dir, args.expect_sha256, args.expect_revision, target, program
            ) | {"installed": True, "executed": False}
        elif args.operation == "smoke":
            result = smoke(args.install_dir, args.expect_sha256, args.expect_revision, target, program)
        else:
            result = host_abi(args.archive, args.expect_sha256, args.expect_revision, target, program)
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"P01 runtime {args.operation} failed: {error}\n")
    print(json.dumps(result | {"archive_sha256": args.expect_sha256}, sort_keys=True))


if __name__ == "__main__":
    main()
