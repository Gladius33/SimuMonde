"""Private, explicitly pinned GNU userspace for a disposable Linux acceptance run."""
import hashlib
import json
import os
from pathlib import Path
import re
import stat


NAMES = ("ld-linux-x86-64.so.2", "libc.so.6", "libgcc_s.so.1", "libm.so.6")
SCHEMA = "simumonde-alternate-gnu-userspace-v1"
DIGEST = re.compile(r"[0-9a-f]{64}")
LIMIT = 8 * 1024 * 1024


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def read_regular(path, limit):
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    require(not path.is_symlink() and path.is_file(), "not a regular userspace input")
    with os.fdopen(os.open(path, flags), "rb") as file:
        observed = os.fstat(file.fileno())
        require(stat.S_ISREG(observed.st_mode) and 0 < observed.st_size <= limit,
                "invalid userspace input size or type")
        raw = file.read(limit + 1)
    require(len(raw) == observed.st_size, "userspace input size changed")
    return raw


def decode(raw, expected_sha):
    require(DIGEST.fullmatch(expected_sha) and sha(raw) == expected_sha, "userspace manifest digest mismatch")
    data = json.loads(raw.decode("ascii"))
    require(isinstance(data, dict) and set(data) == {"schema", "glibc", "members"}
            and data["schema"] == SCHEMA, "invalid userspace manifest schema")
    require((json.dumps(data, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode() == raw,
            "noncanonical userspace manifest")
    version, members = data["glibc"], data["members"]
    require(isinstance(version, str) and re.fullmatch(r"2\.(?:[1-9][0-9]{0,2}|0)", version)
            and isinstance(members, dict) and set(members) == set(NAMES)
            and all(isinstance(d, str) and DIGEST.fullmatch(d) for d in members.values()),
            "invalid userspace version or member pins")
    return data


def prepare(source, manifest, expected_sha, private):
    """Copy only verified bytes, with no executable permission on support libraries."""
    data = decode(read_regular(manifest, 4096), expected_sha)
    require(source.is_dir() and not source.is_symlink(), "invalid userspace source directory")
    private.mkdir(mode=0o700)
    for name in NAMES:
        body = read_regular(source / name, LIMIT)
        require(sha(body) == data["members"][name], "userspace member digest mismatch")
        with (private / name).open("xb") as file:
            file.write(body)
        (private / name).chmod(0o500 if name == NAMES[0] else 0o400)
    return data


def verified_dependencies(raw, private):
    """Reject resolution to any library outside the pinned disposable directory."""
    require(isinstance(raw, bytes) and raw.endswith(b"\n") and 0 < len(raw) <= 8192,
            "invalid GNU loader dependency listing")
    records, vdso = {}, False
    for line in raw.decode("ascii").splitlines():
        if re.fullmatch(r"\s*linux-vdso\.so\.1 \(0x[0-9a-f]+\)", line):
            require(not vdso, "duplicate kernel vDSO")
            vdso = True
            continue
        row = re.fullmatch(r"\s*(\S+) => (.+) \(0x[0-9a-f]+\)", line)
        require(row is not None, "malformed GNU loader dependency")
        name, path = row.groups()
        if name == "/lib64/ld-linux-x86-64.so.2":
            name = NAMES[0]
        require(name in NAMES and name not in records, "unlisted or duplicate GNU dependency")
        require(path == str(private / name), "GNU dependency resolved outside the pinned userspace")
        records[name] = path
    require(set(records) == set(NAMES), "incomplete pinned GNU dependency set")
    return sorted(records)
