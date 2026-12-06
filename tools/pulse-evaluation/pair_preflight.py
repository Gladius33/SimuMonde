#!/usr/bin/env python3
"""Check only a declared fictional pair request; never launch a provider."""
import argparse
import json
from pathlib import Path

from exercise_pair_contract import plan
from quiet_pair_contract import REQUEST_CAP, plan_offsets
from study_inputs import digest, read_regular

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=("quiet", "exercise"))
    parser.add_argument("request", type=Path)
    args = parser.parse_args()
    try:
        raw = read_regular(args.request, REQUEST_CAP)
        grid = plan_offsets(raw) if args.kind == "quiet" else plan(raw)[0]
    except (OSError,ValueError) as error:
        parser.exit(2, f"pair preflight refused: {error}\n")
    print(json.dumps({"schema":"simumonde-independent-pair-preflight-v1","kind":args.kind,
                      "request_sha256":digest(raw),"sample_pairs":len(grid),"native_executed":False,
                      "providers_combined":False,"clinical_validation":False},sort_keys=True))

if __name__ == "__main__":
    main()
