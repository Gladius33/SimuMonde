"""Private canonical wire for the Rust anonymous transport reference verifier."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from native_transport_worker import STATE_IDS, OBSERVER_IDS, SAMPLE_COUNT, WIRE_LIMIT
from private_osp_runtime import PACKAGE_SHA256, require
from transport_reference import FIXTURES, collect_native, evaluate
from verify_transport_reference import INTENT

REQUEST = b"simumonde-osp-transport-reference-request-v1\nstudy\tvendor-anonymous-pair-v1\n"


def matrix(outputs):
    require(set(outputs)==set(FIXTURES),"both immutable cases are required")
    labels=[*(f"anonymous-state-{i}" for i in STATE_IDS),
            *(f"anonymous-observer-{i}" for i in OBSERVER_IDS)]
    result=[f"simumonde-native-osp-case-matrix-v1\tosp-simmodel-native\t{INTENT}",
            f"archive-sha256\t{PACKAGE_SHA256}",
            "units\tnative-model-time-unspecified\tnative-model-quantity-unspecified",
            "columns\tordinal\tnative-date\t"+"\t".join(labels)]
    for case,(_,digest) in FIXTURES.items():
        raw=outputs[case]
        evaluate(raw)
        data=json.loads(raw)
        series=[*(data["states"][str(i)] for i in STATE_IDS),
                *(data["observers"][str(i)] for i in OBSERVER_IDS)]
        result.append(f"case\t{case}\t{digest}")
        for index,date in enumerate(data["dates"]):
            fields=[row[0] if len(row)==1 else row[index] for row in series]
            result.append(f"sample\t{index}\t{date}\t"+"\t".join(map(str,fields)))
        result.append(f"complete-case\t{case}\t{SAMPLE_COUNT}")
    result.append("complete\t2\t241\t35\tno-patient-treatment-or-outcomes-inferred")
    raw=("\n".join(result)+"\n").encode("ascii")
    require(0 < len(raw) < WIRE_LIMIT,"transport matrix exceeds its wire bound")
    return raw


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime",type=Path,required=True)
    parser.add_argument("--fixtures",type=Path,required=True)
    a=parser.parse_args()
    try:
        require(sys.stdin.buffer.read(len(REQUEST)+1)==REQUEST,"unrecognized immutable reference request")
        result=matrix(collect_native(a.runtime,a.fixtures))
    except (OSError,ValueError,TypeError,subprocess.SubprocessError):
        parser.exit(2,"private native transport reference refused\n")
    sys.stdout.buffer.write(result)


if __name__=="__main__":
    main()
