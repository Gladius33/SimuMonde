#!/usr/bin/env python3
"""Private local worker driven only by the bounded Rust inert request."""
import sys

from inert_exchange import LIMIT, PROGRAM_BOUNDARY, PROGRAM_RESULT, evaluate, parse, verify_rows


def main():
    case = parse(sys.stdin.buffer.read(LIMIT+1))
    rows = evaluate(case)
    verify_rows(case, rows)
    suffix=f"\t{PROGRAM_BOUNDARY}" if case.changes else ""
    schema=PROGRAM_RESULT if case.changes else "simumonde-native-inert-exchange-v1"
    print(f"{schema}\tlibroadrunner-cvode\t2.11.0\tinert-mathematical-reference-only{suffix}")
    changes=dict(case.changes)
    print("units\telapsed-ms\tmodel-sec\tmol")
    for ms, (t,a,b) in zip(case.grid_ms,rows,strict=True):
        print(f"sample\t{ms}\t{t:.17g}\t{a:.17g}\t{b:.17g}")
        if ms in changes:
            print(f"rate-applied\t{ms}\t{changes[ms]:.17g}\t{PROGRAM_BOUNDARY}")
    print(f"complete\t{len(rows)}")


if __name__ == "__main__":
    try:
        main()
    except (ValueError,RuntimeError,ImportError):
        sys.exit(2)
