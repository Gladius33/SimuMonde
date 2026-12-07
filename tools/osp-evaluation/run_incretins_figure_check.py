"""Reproduce published model outputs under a separately named clock derivation."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile

from incretins_figure_alignment import FIGURE_BRANCH_PINS, align
from incretins_figure_metrics import evaluate
from incretins_reference import ARCHIVE_SHA256, SOURCE_SHA256, read_source, require
from private_osp_runtime import PACKAGE_SHA256, stage


def run(models, runtime_archive):
    raw = read_source(models)
    branches = align(raw)
    worker = Path(__file__).with_name("incretins_native_worker.py").resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="simumonde-incretins-figure-check-") as directory:
        root = Path(directory)
        runtime = root / "runtime"
        stage(runtime_archive,runtime)
        env = {"HOME":str(root),"LC_ALL":"C","LD_LIBRARY_PATH":str(runtime),"PATH":"/no-programs-allowed"}
        for k,xml in branches.items():
            (root/f"{k}.xml").write_bytes(xml)

        def one(k):
            proc = subprocess.run([sys.executable,"-B","-E","-s","-S",worker,runtime,root/f"{k}.xml"],
                                  env=env,cwd=root,capture_output=True,timeout=140,check=False)
            require(proc.returncode==0 and not proc.stderr and 0<len(proc.stdout)<=90_001)
            return proc.stdout

        with ThreadPoolExecutor(max_workers=3) as pool:
            first = dict(zip(branches,pool.map(one,branches),strict=True))
            repeat = dict(zip(branches,pool.map(one,branches),strict=True))
        require(first==repeat)
        result = evaluate(first)
    return {
        "schema":"simumonde-osp-figure-number-reproduction-v1",
        "model_source_sha256":SOURCE_SHA256,"model_archive_sha256":ARCHIVE_SHA256,
        "runtime_sha256":PACKAGE_SHA256,
        "derived_model_sha256":FIGURE_BRANCH_PINS,
        "private_trace_sha256":{k:sha256(payload).hexdigest() for k,payload in first.items()},
        "exact_repeat_in_fresh_processes":True,"raw_trajectories_published":False,
        "clinical_validation":False,"release_authorized":False,
        **result,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator-model-archive",required=True,type=Path)
    parser.add_argument("--operator-runtime-archive",required=True,type=Path)
    args = parser.parse_args()
    try:
        require(sys.platform=="linux")
        result = run(args.operator_model_archive,args.operator_runtime_archive)
    except (OSError,ValueError,TypeError,ET.ParseError,zipfile.BadZipFile,subprocess.SubprocessError):
        parser.exit(2,"pinned-incretins-figure-check-refused\n")
    print(json.dumps(result,sort_keys=True,allow_nan=False))


if __name__ == "__main__":
    main()
