"""Optional OSP transport reference for pinned, anonymous upstream fixtures."""
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile

from private_osp_runtime import LIBRARIES, MEMBER_LIMIT, PACKAGE_SHA256, require, verified_file
from native_transport_worker import WIRE_LIMIT

UPSTREAM_REVISION = "a83d48c181038ad303bb63d952e864dc68e03dbc"
FIXTURES = {
    "case-01": ("PKModelCoreCaseStudy_01.xml", "6a8b8155a5a9e14c54248f9c142050bb1291b2f4a14fd5367ab95189f4415a8d"),
    "case-02": ("PKModelCoreCaseStudy_02.xml", "99b622f803fee47a6709edd0032f2ff366dc2b44d4ee1469309401140a5fda90"),
}
FIXTURE_LIMIT = 64 * 1024


def canonical(value):
    return (json.dumps(value,separators=(",",":"),sort_keys=True,allow_nan=False)+"\n").encode("ascii")


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def verified_bytes(path, limit, expected):
    with verified_file(path, limit, expected) as item:
        bytes_read = item.read(limit+1)
    require(0 < len(bytes_read) <= limit and sha(bytes_read)==expected, "pinned source changed")
    return bytes_read


def collect_native(runtime, fixtures):
    require(sys.platform=="linux" and platform.machine()=="x86_64", "local native reference is Linux x86-64 only")
    # Fully verify both XML files before making any model eligible for execution.
    inputs = {key:verified_bytes(fixtures/name,FIXTURE_LIMIT,digest) for key,(name,digest) in FIXTURES.items()}
    dependencies = {key:verified_bytes(runtime/key,MEMBER_LIMIT,digest) for key,digest in LIBRARIES.items()}
    worker = Path(__file__).with_name("native_transport_worker.py").resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="simumonde-osp-transport-") as work:
        root = Path(work)
        for key, raw in dependencies.items():
            (root/key).write_bytes(raw)
            (root/key).chmod(0o500)
        output = {}
        env={"LD_LIBRARY_PATH":str(root),"LC_ALL":"C","PATH":os.defpath,"HOME":str(root),"TMPDIR":str(root)}
        for key, raw in inputs.items():
            xml = root / (key+".xml")
            xml.write_bytes(raw)
            xml.chmod(0o400)
            stdout, stderr = root/(key+".result"), root/(key+".diagnostic")
            with stdout.open("xb") as out, stderr.open("xb") as err:
                proc=subprocess.run([sys.executable,"-I",str(worker),str(root),str(xml)],cwd=root,
                                    env=env,stdin=subprocess.DEVNULL,stdout=out,stderr=err,
                                    timeout=20,check=False)
            require(proc.returncode==0 and stderr.stat().st_size==0, "native transport worker did not complete")
            require(0 < stdout.stat().st_size < WIRE_LIMIT, "empty or oversized native response")
            output[key]=stdout.read_bytes()
            require(all(sha((root/n).read_bytes())==expected for n,expected in LIBRARIES.items())
                    and sha(xml.read_bytes())==FIXTURES[key][1], "native worker changed pinned inputs")
    return output
