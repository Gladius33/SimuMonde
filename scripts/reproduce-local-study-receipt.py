#!/usr/bin/env python3
"""Verify or repeat a pinned fictional scenario from its original inputs."""
import argparse
import importlib.util
import subprocess
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace
import zipfile


sys.dont_write_bytecode=True
HERE=Path(__file__).parent
OPERATORS=("provider_runtime","provider_runtime_sha256","provider_data",
           "provider_data_sha256","biogears_libdir")
SUPPORTED=("pulse-4.4.0","biogears-8.2.0")


def load(name,file):
    spec=importlib.util.spec_from_file_location(name,HERE/file)
    module=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


MATCH=load("_local_reproduce_comparator","compare-local-study-receipts.py")
RUN=load("_local_reproduce_runner","run-local-study-kit.py")
require=RUN.KIT.require


def checked_recipe(receipt, expected_receipt_sha, request, kit_sha, expected_revision):
    require(type(expected_receipt_sha) is str and bool(MATCH.DIGEST.fullmatch(expected_receipt_sha))
            and MATCH.sha(receipt)==expected_receipt_sha, "previous receipt bytes do not match the pinned digest")
    source=MATCH.checked(receipt)
    require(source["revision"]==expected_revision and source["kit_sha256"]==kit_sha,
            "previous run belongs to a different kit or revision")
    require(source["selected_engine"] in SUPPORTED, "unsupported provider for fresh reproduction")
    require(0<len(request)<=65536 and request.isascii() and MATCH.sha(request)==source["request_sha256"],
            "authored request differs from the previous run")
    header,split,_=request.partition(b"\n\n")
    wanted=f"simumonde-fictional-study-router-v1\nengine\t{source['selected_engine']}".encode("ascii")
    require(split and header==wanted,"previous provider is not the selected explicit owner")
    return source


def verify_preflight(previous, ready):
    require(all(previous[key]==ready[key] for key in
                ("revision","kit_sha256","runtime_sha256","program_sha256","request_sha256","selected_engine")),
            "installed preflight does not reproduce the original software and input identities")
    require(ready["native_executed"] is False and ready["provider_identity"] is None
            and ready["clinical_validation"] is False, "installed preflight exceeded its nonexecuting scope")
