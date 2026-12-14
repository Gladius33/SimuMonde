#!/usr/bin/env python3
"""Verify and install a pinned native core-scenario bundle into a fresh prefix."""
import argparse
import ctypes
import hashlib
import io
import json
import os
from pathlib import Path
import re
import runpy
import stat
import subprocess
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
LIMIT = 32 * 1024 * 1024


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def regular_bytes(path, maximum):
    # The caller uses trusted local directories, not a hostile mutable tree.
    before = path.lstat()
    require(stat.S_ISREG(before.st_mode)
            and not getattr(before, "st_file_attributes", 0) & 0x400,
            "archive input must be an ordinary file, not a link or reparse point")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    flags |= getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        opened = os.fstat(stream.fileno())
        require(stat.S_ISREG(opened.st_mode) and os.path.samestat(before, opened)
                and 0 < opened.st_size <= maximum, "archive input is not a bounded regular file")
        data = stream.read(opened.st_size + 1)
    require(len(data) == opened.st_size, "archive input changed size during read")
    return data


def verify(archive, target, binary, pinned):
    expected_name = f"simumonde-native-core-scenario-{target}.tar"
    require(archive.name == expected_name, "archive filename/profile does not match the requested target")
    require(re.fullmatch(r"[a-f0-9]{64}", pinned), "independent SHA-256 pin must be 64 lowercase hex digits")
    sums_path = archive.with_suffix(".tar.sha256")
    require(regular_bytes(sums_path, 192) == f"{pinned}  {expected_name}\n".encode("ascii"),
            "archive sidecar does not match the independent pin")
    raw = regular_bytes(archive, LIMIT)
    require(hashlib.sha256(raw).hexdigest() == pinned, "archive bytes do not match the independent pin")
    return verify_archive_bytes(raw, binary)


def verify_archive_bytes(raw, binary):
    """Check canonical package contents after the caller has verified its pin."""
    require(0 < len(raw) <= LIMIT, "runtime archive is outside its size bound")
    member = runpy.run_path(str(HERE / "package-native-clock.py"))["member"]
    source = io.BytesIO(raw)
    contents, modes = {}, {}
    sums = bytearray()

    def exact(size):
        data = source.read(size)
        require(len(data) == size, "truncated archive")
        return data

    for name in [*sorted(["QUICKSTART.md", "plans/smoke.plan", binary]), "SHA256SUMS"]:
        header = exact(tarfile.BLOCKSIZE)
        info = tarfile.TarInfo.frombuf(header, "ascii", "strict")
        mode = 0o755 if name == binary else 0o644
        maximum = LIMIT if name == binary else (1024 if name == "SHA256SUMS" else 256 * 1024)
        require(info.name == name and 0 < info.size <= maximum
                and header == member(name, info.size, mode).tobuf(tarfile.USTAR_FORMAT),
                f"noncanonical or unexpected archive member: {name}")
        data = exact(info.size)
        padding = (-info.size) % tarfile.BLOCKSIZE
        require(exact(padding) == bytes(padding), "nonzero member padding")
        if name == "SHA256SUMS":
            require(data == sums, "member SHA-256 roster differs")
        else:
            sums.extend(f"{hashlib.sha256(data).hexdigest()}  {name}\n".encode("ascii"))
        contents[name], modes[name] = data, mode

    end = 2 * tarfile.BLOCKSIZE
    end += (-(source.tell() + end)) % tarfile.RECORDSIZE
    require(exact(end) == bytes(end) and not source.read(1), "noncanonical archive terminator or trailing bytes")
    return contents, modes


def publish_noreplace(source, destination, system):
    """Same-volume atomic fresh directory publication. Never fall back to replacing rename."""
    if system == "Windows":
        move = ctypes.WinDLL("kernel32", use_last_error=True).MoveFileExW
        move.argtypes = [ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_ulong]
        move.restype = ctypes.c_int
        # No MOVEFILE_REPLACE_EXISTING or MOVEFILE_COPY_ALLOWED.
        if not move(str(source), str(destination), 0):
            raise ctypes.WinError(ctypes.get_last_error())
    elif system == "Darwin":
        try:
            move = ctypes.CDLL(None, use_errno=True).renamex_np
        except AttributeError as error:
            raise OSError("the macOS runtime must provide renamex_np(RENAME_EXCL)") from error
        move.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint]
        move.restype = ctypes.c_int
        if move(os.fsencode(source), os.fsencode(destination), 0x00000004) != 0:  # RENAME_EXCL
            code = ctypes.get_errno()
            raise OSError(code, os.strerror(code), destination)
    else:
        rename = runpy.run_path(str(HERE / "install-native-headless.py"))["rename_noreplace"]
        with_directory = os.O_RDONLY | os.O_DIRECTORY
        src_fd = os.open(source.parent, with_directory)
        try:
            dst_fd = os.open(destination.parent, with_directory)
            try:
                rename(src_fd, source.name, dst_fd, destination.name)
            finally:
                os.close(dst_fd)
        finally:
            os.close(src_fd)


def smoke(cli, plan, scratch):
    """Opt-in execution: isolated scratch, no installation or user checkpoint writes."""
    checkpoint = scratch / "smoke checkpoint"

    def run(*values):
        return json.loads(subprocess.check_output([cli, *values], cwd=scratch, timeout=12))

    initial = run("init", checkpoint, "50", "1", plan)
    first = run("advance", checkpoint, "installer-smoke-01", "125")
    live = checkpoint.read_bytes()
    verified = run("verify", checkpoint)
    replayed = run("advance", checkpoint, "installer-smoke-01", "125")
    state = first["result"]["state"]
    require(initial["tick"] == 0 and state["tick"] == 2 and state["debt_ms"] == 25
            and first["outcome"] == "applied" and verified["verified"]
            and verified["state"] == state and verified["retained_receipts"] == 1
            and replayed == {"outcome": "replayed", "result": first["result"]}
            and checkpoint.read_bytes() == live, "fresh native scenario smoke did not survive reopen/replay")
    return {"tick": 2, "debt_ms": 25, "reopened": True, "replayed_without_write": True}


def install(archive, prefix, target, pinned, execute=False):
    bundle = runpy.run_path(str(HERE / "verify-native-core-scenario-bundle.py"))
    system, _ = bundle["native_target"](target)
    package = runpy.run_path(str(HERE / "package-native-core-scenario.py"))
    binary = f"bin/{package['executable_name'](target)}"
    require(re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_. -]{0,79}", prefix.name)
            and not prefix.name.endswith((".", " "))
            and not re.fullmatch(r"(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])",
                                 prefix.name.split(".")[0].rstrip(), re.IGNORECASE),
            "prefix must have a portable fresh directory name")
    destination = prefix.parent.resolve(strict=True) / prefix.name
    require(destination.parent.is_dir(), "prefix parent must be an existing directory")
    if os.path.lexists(destination):
        raise FileExistsError(f"prefix already exists: {destination}")
    contents, modes = verify(archive, target, binary, pinned)
    with tempfile.TemporaryDirectory(prefix=".simumonde-stage-", dir=destination.parent) as temp:
        staging = Path(temp)
        image = staging / "image"
        for name, data in contents.items():
            path = image / name
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as output:
                output.write(data)
                output.flush()
                if system != "Windows":
                    os.fchmod(output.fileno(), modes[name])
                os.fsync(output.fileno())
        bundle["executable_header"](image / binary, target)
        smoke_result = smoke(image / binary, image / "plans/smoke.plan", staging) if execute else None
        publish_noreplace(image, destination, system)
    return {"prefix": str(destination), "target": target, "sha256": pinned,
            "binary": binary, "members": sorted(contents), "smoke": smoke_result}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--prefix", required=True, type=Path)
    parser.add_argument("--target", required=True)
    parser.add_argument("--sha256", required=True, help="independently obtained trusted archive pin")
    parser.add_argument("--smoke", action="store_true", help="explicitly run the pinned executable in temporary scratch")
    args = parser.parse_args()
    try:
        result = install(args.archive, args.prefix, args.target, args.sha256, args.smoke)
    except (OSError, ValueError, tarfile.TarError, subprocess.SubprocessError, KeyError) as error:
        parser.exit(1, f"core scenario install refused: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
