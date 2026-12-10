"""Path-free fingerprints of observed inputs to one local GNU build.

This is not a hermetic sysroot inventory, a toolchain attestation, or
evidence that a particular linker executable was reached by Rust.
"""

import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import stat

LIMIT = 128 * 1024 * 1024
SCHEMA = "simumonde-p01-linux-build-inputs-v1"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def fingerprint(path):
    resolved = Path(path).resolve(strict=True)
    metadata = resolved.stat()
    require(stat.S_ISREG(metadata.st_mode) and 0 < metadata.st_size <= LIMIT,
            "unsupported local build input type or size")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    digest = hashlib.sha256()
    with os.fdopen(os.open(resolved, flags), "rb") as stream:
        opened = os.fstat(stream.fileno())
        require(os.path.samestat(metadata, opened) and metadata.st_size == opened.st_size,
                "build input changed while opening")
        remaining = opened.st_size
        while remaining:
            block = stream.read(min(remaining, 1024 * 1024))
            require(block, "build input was truncated")
            remaining -= len(block)
            digest.update(block)
        final = os.fstat(stream.fileno())
        require(not stream.read(1) and final.st_size == opened.st_size
                and final.st_mtime_ns == opened.st_mtime_ns,
                "build input changed while hashing")
    return digest.hexdigest()


def describe(cargo, rustc):
    require(platform.system() == "Linux", "this local inventory is Linux GNU only")
    glibc = os.confstr("CS_GNU_LIBC_VERSION")
    require(isinstance(glibc, str) and re.fullmatch(r"glibc [0-9]+\.[0-9]+", glibc),
            "this local inventory requires GNU libc")
    host = {"amd64": "x86_64", "arm64": "aarch64"}.get(platform.machine(), platform.machine())
    require(host in {"x86_64", "aarch64"}, "unsupported Linux host architecture")
    cc, ld = shutil.which("cc"), shutil.which("ld")
    require(cc and ld, "native C driver or system linker not found on PATH")
    rustc = Path(rustc).resolve(strict=True)
    rust_lld = rustc.parent.parent / "lib" / "rustlib" / (host + "-unknown-linux-gnu") / "bin" / "rust-lld"
    observed = {"cargo": fingerprint(cargo), "rustc": fingerprint(rustc),
                "cc_on_path": fingerprint(cc), "ld_on_path": fingerprint(ld),
                "rust_lld_in_toolchain": fingerprint(rust_lld) if rust_lld.exists() else None}
    return {"schema": SCHEMA, "scope": "observed-local-gnu-build-inputs",
            "host": host + "-unknown-linux-gnu", "host_libc": glibc,
            "tools": observed, "complete_build_environment": False}


def identity(record):
    canonical = (json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
                 + "\n").encode("ascii")
    return hashlib.sha256(canonical).hexdigest()


def observe(cargo, rustc, expected=None):
    if expected is not None:
        require(re.fullmatch(r"[a-f0-9]{64}", expected), "expected a lowercase build input SHA-256")
    record = describe(cargo, rustc)
    current = identity(record)
    require(expected is None or expected == current, "local GNU build inputs differ from the expected pin")
    return {"inputs": record, "inputs_sha256": current}
