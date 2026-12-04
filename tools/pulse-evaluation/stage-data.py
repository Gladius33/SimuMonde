#!/usr/bin/env python3
"""Stage version-matched upstream synthetic fixtures for the optional probe."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys

REVISION = "5e29e5b13710a08cec90874be7d36ecb192ebcda"
WORKBOOK_SHA = "a87b41c3a7cf68a597ed117c492bc3f9c46abcd91fa42c8df99597f99838c185"
REQUIRED = (
    "patients/StandardMale.json", "patients/StandardFemale.json",
    "environments/Standard.json", "substances/Oxygen.json",
    "substances/CarbonDioxide.json", "substances/Nitrogen.json",
)


def regular(path):
    if not stat.S_ISREG(path.lstat().st_mode):
        raise ValueError(f"{path.name} is not a regular file")
    return path


def digest(path):
    return hashlib.sha256(regular(path).read_bytes()).hexdigest()


def stage(source, install, java, output):
    if not sys.platform.startswith("linux"):
        raise ValueError("fixture generation is verified only on Linux in this probe")
    source, install, java = (path.resolve(strict=True) for path in (source, install, java))
    revision = subprocess.run(
        ["git", "-C", str(source), "rev-parse", "HEAD"], capture_output=True,
        text=True, check=True, timeout=15,
    ).stdout.strip()
    workbook = source / "data/Data.xlsx"
    if revision != REVISION or digest(workbook) != WORKBOOK_SHA:
        raise ValueError("source revision or workbook does not match the probe pin")

    jar = regular(install / "bin/Pulse.jar")
    run_config = regular(install / "bin/run.config")
    if f"data_dir={source / 'data'}" not in run_config.read_text().splitlines():
        raise ValueError("upstream installation was built against a different source tree")
    native = next(
        (path for path in (install / "lib/libPulseJNI.so", install / "bin/libPulseJNI.so") if path.is_file()),
        None,
    )
    if native is None:
        raise ValueError("upstream Java API library is absent")
    regular(native)

    # The upstream generator clears relative directories. Never point it
    # at an existing installation, output directory or project checkout.
    output.mkdir(mode=0o700, parents=False, exist_ok=False)
    output = output.resolve(strict=True)
    shutil.copyfile(run_config, output / "run.config")
    shutil.copyfile(regular(source / "bin/PulseConfiguration.json"), output / "PulseConfiguration.json")
    with (output / "generation.log").open("xb") as log:
        subprocess.run(
            [str(java), f"-Djava.library.path={native.parent}", "-cp",
             os.pathsep.join((str(jar), str(source / "src/java/jar/*"))),
             "com.kitware.pulse.dataset.DataSetReader"],
            cwd=output, env={"HOME": str(output), "LANG": "C", "PATH": "/usr/bin:/bin",
                         "LD_LIBRARY_PATH": str(install / "lib")},
            stdout=log, stderr=subprocess.STDOUT, check=True, timeout=180,
        )
    for item in REQUIRED:
        if not isinstance(json.loads(regular(output / item).read_bytes()), dict):
            raise ValueError("upstream generator did not produce the required JSON objects")
    data = [output / "PulseConfiguration.json"]
    for directory in sorted(p for p in output.iterdir() if p.is_dir()):
        data.extend(sorted(directory.rglob("*.json")))
    if len(data) <= 30:
        raise ValueError("upstream generator produced an incomplete bundle")
    entries = []
    for path in data:
        if not path.resolve().is_relative_to(output):
            raise ValueError("generated fixture escaped its staging directory")
        body = regular(path).read_bytes()
        json.loads(body)
        entries.append((str(path.relative_to(output)), hashlib.sha256(body).hexdigest()))
    payload = {"source_revision": revision, "source_workbook_sha256": WORKBOOK_SHA, "files": entries}
    raw = (json.dumps(payload, sort_keys=True, separators=(",", ":")) + "\n").encode()
    with (output / "technical-data-manifest.json").open("xb") as manifest:
        manifest.write(raw)
    return {"directory": str(output), "files": len(entries), "manifest_sha256": hashlib.sha256(raw).hexdigest()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("source", "install", "java", "output"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = vars(parser.parse_args())
    try:
        print(json.dumps(stage(**args), sort_keys=True))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(2, f"fixture generation refused: {error}\n")


if __name__ == "__main__":
    main()
