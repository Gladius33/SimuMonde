#!/usr/bin/env python3
"""Build a fresh native portable core candidate locally without releasing it."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
SCHEMA = "simumonde-native-portable-core-candidate-v1"
SMOKE = {"tick": 2, "debt_ms": 25, "reopened": True, "replayed_without_write": True}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def canonical(record):
    return (json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")


def artifacts(pair, target, regular):
    require(pair["target"] == target, "rebuild returned the wrong target")
    runtime = Path(pair["runtime"])
    sdk = Path(pair["sdk"])
    require(runtime.name == f"simumonde-native-core-scenario-{target}.tar", "runtime name mismatch")
    require(re.fullmatch(r"simumonde-core-sdk-[0-9A-Za-z.+-]+\.tar", sdk.name) is not None, "SDK name mismatch")
    require(re.fullmatch(r"[0-9a-f]{64}", pair["binary_sha256"]) is not None, "invalid binary hash")
    files = {}
    for key, path, limit in (("runtime", runtime, 32 * 1024**2), ("sdk", sdk, 2 * 1024**2)):
        raw = regular(path, limit)
        pin = hashlib.sha256(raw).hexdigest()
        require(pin == pair[f"{key}_sha256"], f"{key} hash mismatch")
        sidecar = path.with_name(path.name + ".sha256")
        checksum = regular(sidecar, 192)
        require(checksum == f"{pin}  {path.name}\n".encode("ascii"), f"{key} sidecar mismatch")
        files[path.name] = raw
        files[sidecar.name] = checksum
    return files


def build_candidate(revision, target, rustc, output):
    require(re.fullmatch(r"(?:[a-f0-9]{40}|[a-f0-9]{64})", revision) is not None,
            "expected full lowercase Git revision")
    bundle = runpy.run_path(str(HERE / "verify-native-core-scenario-bundle.py"))
    system, _ = bundle["native_target"](target)
    builder = runpy.run_path(str(HERE / "native-core-scenario-rebuild.py"))
    installer = runpy.run_path(str(HERE / "install-native-core-scenario.py"))
    package = runpy.run_path(str(HERE / "package-native-core-scenario.py"))
    regular = installer["regular_bytes"]
    output = Path(output)
    name = output.name
    require(re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_. -]{0,79}", name)
            and not name.endswith((".", " "))
            and not re.fullmatch(r"(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])",
                                 name.split(".")[0].rstrip(), re.IGNORECASE),
            "output must have a portable fresh directory name")
    output = output.parent.resolve(strict=True) / name
    require(output.parent.is_dir(), "output parent must be an existing controlled directory")
    if os.path.lexists(output):
        raise FileExistsError(f"output already exists: {output}")
    rustc = Path(rustc).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix=".simumonde-portable-", dir=output.parent) as temp:
        work = Path(temp)
        first_dir, second_dir = work / "first", work / "second"
        first_dir.mkdir()
        second_dir.mkdir()
        first = builder["build_pair"](revision, target, rustc, first_dir)
        second = builder["build_pair"](revision, target, rustc, second_dir)
        compiled = first["compiler"]
        require(isinstance(compiled, str) and re.fullmatch(r"rustc [A-Za-z0-9 .()+_-]{1,160}", compiled),
                "invalid compiler provenance")
        require(all(first[key] == second[key] for key in
                    ("compiler", "binary_sha256", "runtime_sha256", "sdk_sha256")),
                "rebuild pins differ")
        files = artifacts(first, target, regular)
        require(files == artifacts(second, target, regular), "archive or sidecar bytes differ across builds")
        image = work / "candidate"
        image.mkdir()
        for member, raw in files.items():
            with (image / member).open("xb") as stream:
                stream.write(raw)
                stream.flush()
                os.fsync(stream.fileno())
        runtime = image / Path(first["runtime"]).name
        trial = work / "qualification"
        install = installer["install"](runtime, trial, target, first["runtime_sha256"], execute=True)
        smoke = install["smoke"]
        require(install["target"] == target and install["sha256"] == first["runtime_sha256"]
                and isinstance(smoke, dict) and canonical(smoke) == canonical(SMOKE),
                "actual native install/smoke not qualified")
        binary = "bin/" + package["executable_name"](target)
        require(install["binary"] == binary
                and hashlib.sha256(regular(trial / binary, 32 * 1024**2)).hexdigest() == first["binary_sha256"],
                "installed binary hash mismatch")
        receipt = {"schema": SCHEMA, "revision": revision, "target": target, "compiler": compiled,
                   "runtime_sha256": first["runtime_sha256"], "sdk_sha256": first["sdk_sha256"],
                   "binary_sha256": first["binary_sha256"], "rebuilt_byte_exact": True,
                   "installed_smoke": smoke, "publication_status": "not-authorized-by-this-record"}
        with (image / "candidate.json").open("xb") as stream:
            stream.write(canonical(receipt))
            stream.flush()
            os.fsync(stream.fileno())
        installer["publish_noreplace"](image, output, system)
        return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expect-revision", required=True)
    parser.add_argument("--expect-target", required=True)
    parser.add_argument("--rustc", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        receipt = build_candidate(args.expect_revision, args.expect_target, args.rustc, args.output)
    except (OSError, ValueError, tarfile.TarError, subprocess.SubprocessError) as error:
        print(f"candidate refused: {error}", file=sys.stderr)
        return 2
    sys.stdout.buffer.write(canonical(receipt))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
