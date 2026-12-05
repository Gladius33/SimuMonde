"""Privately stage exact upstream OSP native files; no downloader or redistribution."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import stat
import tarfile

PACKAGE="ospsuite_12.4.5.tar.gz"
PACKAGE_SHA256="d74aad1b45c5431e8ef3165ce13bd5ea507a93ff0f7e92b995b4444cead3a51b"
PACKAGE_LIMIT=85*1024*1024
MEMBER_LIMIT=4*1024*1024
LIBRARIES={
    "libOSPSuite.FuncParserNative.so":"e8ebe306161e14443ae300a4b0406657ae6acf05620f1e7d6cdcb5f7f2bdc297",
    "libOSPSuite.SimModelNative.so":"0ab0dc0fc2caac5b305ad3a240b7aac41a86dae0367f8082a6cdc900e524fa84",
    "libOSPSuite.SimModelSolver_CVODES.so":"b56e3fb2d3722f805be6697aa1f28c78a637634d2e7126a5c61f88d3ff8a0411",
}


def require(ok, message):
    if not ok:
        raise ValueError(message)


@contextmanager
def verified_file(file,limit,expected):
    info=file.lstat()
    require(stat.S_ISREG(info.st_mode) and 0<info.st_size<=limit,"invalid source file")
    with file.open("rb") as stream:
        source=os.fstat(stream.fileno())
        require((source.st_dev,source.st_ino,source.st_size)==(info.st_dev,info.st_ino,info.st_size),
                "source file changed before opening")
        require(hashlib.file_digest(stream,"sha256").hexdigest()==expected,"unexpected source file digest")
        stream.seek(0)
        yield stream


def archive_libraries(package):
    with verified_file(package,PACKAGE_LIMIT,PACKAGE_SHA256) as verified, tarfile.open(fileobj=verified,mode="r:gz") as tf:
        selected={}
        for entry in tf:
            name=entry.name.removeprefix("ospsuite/inst/lib/")
            if name not in LIBRARIES or entry.name!=f"ospsuite/inst/lib/{name}":
                continue
            require(name not in selected and entry.isfile() and 0<entry.size<=MEMBER_LIMIT,
                    "invalid or duplicate expected native member")
            with tf.extractfile(entry) as file:
                raw=file.read(MEMBER_LIMIT+1)
            require(len(raw)==entry.size and hashlib.sha256(raw).hexdigest()==LIBRARIES[name],
                    "unexpected native member bytes")
            selected[name]=raw
        require(set(selected)==set(LIBRARIES),"incomplete native runtime")
    return selected


def stage(package,work):
    contents=archive_libraries(package)
    work.mkdir(mode=0o700)
    for name,payload in contents.items():
        with (work/name).open("xb") as file:
            file.write(payload)
        (work/name).chmod(0o500)
    receipt={"platform":"linux-x86_64", "provider":"osp-simmodel-native",
             "packaged_ospsuite_version":"12.4.5","upstream_archive_sha256":PACKAGE_SHA256,
             "libraries":LIBRARIES,"scope":"private-experimental-runtime",
             "native_executed":False,"distribution_authorized":False}
    with (work/"private-runtime-receipt.json").open("x",encoding="utf-8") as file:
        json.dump(receipt,file,sort_keys=True)
        file.write("\n")
    return receipt


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--operator-archive",type=Path,required=True)
    parser.add_argument("--work-dir",type=Path,required=True)
    args=parser.parse_args()
    try:
        print(json.dumps(stage(args.operator_archive,args.work_dir),sort_keys=True))
    except (OSError,ValueError,tarfile.TarError) as error:
        parser.exit(2,f"OSP runtime refused: {error}\n")


if __name__=="__main__":
    main()
