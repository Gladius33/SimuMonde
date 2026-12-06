#!/usr/bin/env python3
"""Trusted optional private numerical worker, not a medical model service."""
import argparse
from contextlib import contextmanager
import ctypes
import math
import os
from pathlib import Path
import re
import runpy
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile

from project_trace import require

BASE=Path(__file__).resolve().parent
sample=runpy.run_path(str(BASE/"sample-cs-grid.py"))["sample"]
REQUEST=b"simumonde-windkessel-reference-stdin-v1"
SCHEMA="simumonde-windkessel-native-wire-v1"
LIMIT=128
OPTIONS={b"known-phase":(20,"known-periodic-boundaries"),b"uniform-fine":(4000,"uniform")}
DIGEST=re.compile(r"[a-f0-9]{64}")


def parse(raw):
    require(type(raw) is bytes and 0<len(raw)<=LIMIT and raw.isascii() and raw.endswith(b"\n"),
            "invalid fixed reference request")
    fields=raw[:-1].split(b"\n")
    require(len(fields)==2 and fields[0]==REQUEST and fields[1].startswith(b"setting\t"),
            "unsupported fixed reference shape")
    mode=fields[1][len(b"setting\t"):]
    require(mode in OPTIONS,"unsupported fixed reference setting")
    return mode


@contextmanager
def local_native_stdout():
    # The optional C solver can emit diagnostics directly through libc stdout.
    # Do not let them become bytes of the versioned numerical wire.
    libc=ctypes.CDLL(None)
    saved=os.dup(1)
    try:
        with tempfile.TemporaryFile() as logs:
            sys.stdout.flush()
            libc.fflush(None)
            os.dup2(logs.fileno(),1)
            try:
                yield
            finally:
                sys.stdout.flush()
                libc.fflush(None)
                os.dup2(saved,1)
            require(logs.tell()<=65536,"native diagnostics exceeded the valid local budget")
    finally:
        os.close(saved)


def wire(mode,expected,rows,fmi_calls):
    require(mode in OPTIONS and isinstance(expected,str) and DIGEST.fullmatch(expected),"invalid bound reference results")
    count=maximum_calls(mode)
    require(fmi_calls==count and len(rows)==251,"unexpected reference communication count or grid")
    out=[f"{SCHEMA}\tPhysiolibrary-3.0.0\t{expected}\tfixed-educational-component-only",
         f"setting\t{mode.decode('ascii')}\t{count}",
         "units\telapsed-ms\tPa\tm3/s\tPa\tPa"]
    for i,entry in enumerate(rows):
        require(len(entry)==5 and entry[0]==i/50 and all(math.isfinite(x) for x in entry),
                "bad fixed native grid or numerical signal")
        out.append(f"sample\t{i*20}\t"+"\t".join(format(x,".17g") for x in entry[1:]))
    out.append("complete\t251\tno-patient-treatment-or-outcomes")
    return ("\n".join(out)+"\n").encode("ascii")


def maximum_calls(mode):
    return {b"known-phase":5034,b"uniform-fine":1_000_000}[mode]


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fmu",type=Path,required=True)
    parser.add_argument("--expect-sha256",required=True)
    a=parser.parse_args()
    try:
        raw=sys.stdin.buffer.read(LIMIT+1)
        mode=parse(raw)
        factor,policy=OPTIONS[mode]
        with local_native_stdout():
            result,calls=sample(a.fmu,a.expect_sha256,factor,policy)
        sys.stdout.buffer.write(wire(mode,a.expect_sha256,result,calls))
    except (OSError,ValueError,TypeError,KeyError,ImportError,RuntimeError,zipfile.BadZipFile,ET.ParseError) as error:
        parser.exit(2,f"fixed numerical reference refused: {error}\n")


if __name__=="__main__":
    main()
