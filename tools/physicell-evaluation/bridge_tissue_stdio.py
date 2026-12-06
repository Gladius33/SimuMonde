"""Private wire adapter for the bounded tissue seed-sensitivity fixture."""
import argparse
from pathlib import Path
import subprocess
import sys

from authored_tissue import LIMIT, parse
from fixture_runtime import require
from verify_authored_tissue import INTENT, capture, verify


def matrix(body):
    result,request=verify(body)
    assay=parse(request)
    out=[f"simumonde-native-tissue-assay-v1\tPhysiCell\t1.14.2\t{INTENT}",
         f"horizon-min\t{assay.horizon}",
         "columns\tminute\ttotal\tlive\tdead\tnative-scalar-min\tnative-scalar-max\tcell-sha256\tfield-sha256"]
    for case in result["cases"]:
        out.append(f"case\t{case['id']}\t{case['seed']}")
        for row in case["observations"]:
            fields=(row[k] for k in ("elapsed_simulation_minutes","total_agents","live_agents","dead_agents",
                                    "native_oxygen_scalar_min","native_oxygen_scalar_max",
                                    "cell_matrix_sha256","field_matrix_sha256"))
            out.append("sample\t"+"\t".join(map(str,fields)))
    for row in result["contrasts"]:
        out.append(f"contrast\t{row['elapsed_simulation_minutes']}\t{row['right_minus_left_total_agents']}\t{row['right_minus_left_dead_agents']}")
    out.append(f"complete\t2\t{len(assay.dates)}\tno-patient-treatment-or-outcomes-inferred")
    raw=("\n".join(out)+"\n").encode("ascii")
    require(0<len(raw)<16384,"assay matrix exceeds its wire bound")
    return raw


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",required=True,type=Path)
    parser.add_argument("--binary-sha256",required=True)
    parser.add_argument("--upstream-config",required=True,type=Path)
    a=parser.parse_args()
    try:
        request=sys.stdin.buffer.read(LIMIT+1)
        result=matrix(capture(a.binary,a.binary_sha256,a.upstream_config,request))
    except (OSError,ValueError,TypeError,KeyError,RecursionError,subprocess.SubprocessError):
        parser.exit(2,"private fictional tissue assay refused\n")
    sys.stdout.buffer.write(result)


if __name__=="__main__":
    main()
