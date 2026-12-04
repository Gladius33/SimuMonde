#!/usr/bin/env python3
"""Check both optional linked identities and explicit provider selection on Linux."""

import argparse
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory


def invoke(args, directory):
    return subprocess.run(args, cwd=directory, capture_output=True, timeout=10)


def row(args, directory):
    output = invoke(args, directory)
    if output.returncode:
        raise RuntimeError(output.stderr.decode(errors="replace")[-512:])
    assert not output.stderr
    value = output.stdout.decode("ascii").splitlines()
    assert len(value) == 1
    return value[0].split("\t")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pulse_probe", type=Path)
    parser.add_argument("pulse_data_root", type=Path)
    parser.add_argument("biogears_probe", type=Path)
    parser.add_argument("rust_probe", type=Path)
    args = parser.parse_args()
    pulse, data, bio, rust = [str(x.resolve(strict=True)) for x in
                              (args.pulse_probe, args.pulse_data_root, args.biogears_probe, args.rust_probe)]
    with TemporaryDirectory() as work:
        native_pulse = row([pulse, "--probe-info"], work)
        native_bio = row([bio, "--probe-info"], work)
        assert native_pulse == ["simumonde-native-probe-v1", "pulse-4.4.0", "4.4.0", "5e29e5b",
                                "run,series,program,observe,condition-baseline,condition-program"]
        assert native_bio == ["simumonde-native-probe-v1", "biogears-8.2.0", "8.2.0+1", "4195c28b", "run,observe,condition-baseline"]
        assert row([rust, "probe-info", pulse, data], work) == [
            "simumonde-local-provider-v1", *native_pulse[1:], "data-layout-checked", "synthetic-technical-only"]
        assert row([rust, "biogears", "probe-info", bio, work], work) == [
            "simumonde-local-provider-v1", *native_bio[1:], "work-root-checked", "synthetic-technical-only"]
        for command in ([rust, "probe-info", bio, data], [rust, "biogears", "probe-info", pulse, work]):
            result = invoke(command, work)
            assert result.returncode and not result.stdout and b"UnexpectedProvider" in result.stderr
        assert not list(Path(work).iterdir())
    print(json.dumps({"scope": "simumonde-local-provider-inspection-v1",
                      "matching_adapters": ["Pulse 4.4.0", "BioGears 8.2.0+1"],
                      "swapped_providers_refused": 2, "simulation_requested": False,
                      "signature_verified": False, "clinical_validation": False}, sort_keys=True))


if __name__ == "__main__":
    main()
