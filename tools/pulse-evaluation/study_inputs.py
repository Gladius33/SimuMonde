"""Bounded identity checks and private input snapshots for training-study replay."""
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat

REVISION = "5e29e5b13710a08cec90874be7d36ecb192ebcda"
WORKBOOK_SHA = "a87b41c3a7cf68a597ed117c492bc3f9c46abcd91fa42c8df99597f99838c185"
MANIFEST = "technical-data-manifest.json"
REQUEST_LIMIT = 32768
RECEIPT_LIMIT = 131072
MAX_ASSET = 2 * 1024 * 1024
MAX_BUNDLE = 32 * 1024 * 1024
MAX_BINARY = 128 * 1024 * 1024
SCHEMA = b"simumonde-synthetic-airway-support-set-v1\n"
SHA_RE = re.compile(r"[0-9a-f]{64}")
PATH_COMPONENT = re.compile(r"[A-Za-z0-9_.-]+")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def read_regular(path, limit):
    details = path.lstat()
    require(stat.S_ISREG(details.st_mode) and details.st_size <= limit, "invalid input file")
    with path.open("rb") as stream:
        raw = stream.read(limit + 1)
    require(0 < len(raw) <= limit, "empty or oversized input file")
    return raw


def unique_object(pairs):
    out = {}
    for key, value in pairs:
        require(key not in out, "duplicate JSON key")
        out[key] = value
    return out


NEUTRAL_SCHEMA = b"simumonde-fictional-experiment-v1"
STUDY_MODELS = {
    b"inhaled-exposure-study-v1": b"simumonde-api-inhaled-exposure-v1",
    b"pulmonary-shunt-window-v1": b"simumonde-api-shunt-course-v1",
    b"ambient-temperature-course-v1": b"simumonde-api-ambient-course-v1",
    b"copd-support-comparison-v1": b"simumonde-api-copd-support-v1",
    b"copd-roundtrip-audit-v1": b"simumonde-api-copd-roundtrip-v1",
    b"fibrosis-process-restore-audit-v1": b"simumonde-api-fibrosis-process-restore-v1",
    b"sinus-rhythm-transition-v1": b"simumonde-api-sinus-rhythm-transition-v1",
}


def study_result_schema(raw):
    require(0 < len(raw) <= REQUEST_LIMIT and raw.isascii() and raw.endswith(b"\n"),
            "invalid bounded study input")
    if raw.startswith(SCHEMA):
        return b"simumonde-api-airway-support-set-v1"
    header, profile, model, rest = (raw.split(b"\n", 3) + [b""] * 4)[:4]
    require(header == NEUTRAL_SCHEMA and profile.startswith(b"profile\t")
            and model.startswith(b"model\t") and rest,
            "study input is not a supported fictional document")
    schema = STUDY_MODELS.get(model.removeprefix(b"model\t"))
    require(schema is not None, "fictional model is not enabled for offline study")
    return schema


def request_body(raw):
    study_result_schema(raw)
    return raw


def safe_relative(raw):
    require(isinstance(raw, str) and len(raw) <= 200, "invalid manifest path")
    path = PurePosixPath(raw)
    require(path.as_posix() == raw and not path.is_absolute() and path.suffix == ".json"
            and 1 <= len(path.parts) <= 4
            and all(part not in {".", ".."} and PATH_COMPONENT.fullmatch(part)
                    for part in path.parts), "invalid manifest path")
    return path


def native_identity(rust, pulse):
    return {"rust_api_sha256": digest(read_regular(rust, MAX_BINARY)),
            "pulse_probe_sha256": digest(read_regular(pulse, MAX_BINARY))}


def snapshot_native(rust, pulse, dest, expected):
    """Use only the exact copied bytes measured against externally trusted digests."""
    bodies = {"rust_api_sha256": read_regular(rust, MAX_BINARY),
              "pulse_probe_sha256": read_regular(pulse, MAX_BINARY)}
    require({key: digest(value) for key,value in bodies.items()} == expected,
            "configured executables do not match trusted identities")
    dest.mkdir(mode=0o700)
    suffix = ".exe" if os.name == "nt" else ""
    tools = [dest / ("simumonde-api"+suffix), dest / ("pulse-probe"+suffix)]
    for target, body in zip(tools, bodies.values()):
        with target.open("xb") as file:
            file.write(body)
        target.chmod(0o500)
    return tuple(tools)


def snapshot_data(root, dest):
    require(stat.S_ISDIR(root.lstat().st_mode), "technical data root is not a directory")
    raw = read_regular(root / MANIFEST, MAX_ASSET)
    m = json.loads(raw, object_pairs_hook=unique_object)
    require(isinstance(m, dict) and set(m) == {"source_revision", "source_workbook_sha256", "files"}
            and m["source_revision"] == REVISION and m["source_workbook_sha256"] == WORKBOOK_SHA
            and isinstance(m["files"], list) and 1 <= len(m["files"]) <= 512,
            "unsupported training data manifest")
    dest.mkdir(mode=0o700)
    seen = set()
    total = 0
    for entry in m["files"]:
        require(isinstance(entry, list) and len(entry) == 2, "invalid manifest entry")
        name, expected = entry
        path = safe_relative(name)
        require(name != MANIFEST and name.casefold() not in seen and isinstance(expected, str)
                and SHA_RE.fullmatch(expected), "duplicate manifest path or invalid digest")
        seen.add(name.casefold())
        parent = root
        for part in path.parts[:-1]:
            parent = parent / part
            require(stat.S_ISDIR(parent.lstat().st_mode), "invalid manifest directory")
        body = read_regular(root / path, MAX_ASSET)
        total += len(body)
        require(total <= MAX_BUNDLE and digest(body) == expected, "technical asset hash or size mismatch")
        out = dest / path
        out.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        with out.open("xb") as file:
            file.write(body)
    (dest / MANIFEST).write_bytes(raw)
    return digest(raw), len(seen)
