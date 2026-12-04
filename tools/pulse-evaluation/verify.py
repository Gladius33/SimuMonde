#!/usr/bin/env python3
"""Verify the same real local Pulse model behind the Rust probe. No clinical evaluation."""
from concurrent.futures import ThreadPoolExecutor
import argparse
import hashlib
import json
import math
from pathlib import Path
import subprocess

REVISION = "5e29e5b13710a08cec90874be7d36ecb192ebcda"
CONDITIONS = (("none", "0"), ("exercise", "0.15"), ("acute-stress", "0.15"))
PROFILES = (("male", "30", "1.78", "75"), ("female", "39", "1.66", "63"))


def output(command, cwd, timeout):
    result = subprocess.run(command, cwd=cwd, capture_output=True, check=False, timeout=timeout)
    if result.returncode:
        raise RuntimeError(f"probe returned {result.returncode} ({Path(command[0]).name}): "
                           + result.stderr.decode(errors="replace")[-2000:])
    return [line.split("\t") for line in result.stdout.decode("ascii").splitlines()]


def verify_data(root):
    manifest = json.loads((root / "technical-data-manifest.json").read_bytes())
    assert manifest["source_revision"] == REVISION
    assert manifest["source_workbook_sha256"] == "a87b41c3a7cf68a597ed117c492bc3f9c46abcd91fa42c8df99597f99838c185"
    for relative, expected in manifest["files"]:
        path = root / relative
        assert path.resolve().is_relative_to(root) and not path.is_symlink()
        assert hashlib.sha256(path.read_bytes()).hexdigest() == expected
    return hashlib.sha256((root / "technical-data-manifest.json").read_bytes()).hexdigest()


def close(a, b):
    return math.isclose(a, b, rel_tol=1e-9, abs_tol=1e-8)


def compare(pulse, rust, data, profile):
    events = [value for action in CONDITIONS for value in action]
    return output([str(rust), "compare", str(pulse), str(data), *profile, "10000", *events],
                  cwd=data, timeout=450)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pulse_probe", type=Path)
    parser.add_argument("rust_probe", type=Path)
    parser.add_argument("data_root", type=Path)
    parser.add_argument("--require-observed-change", action="store_true",
                        help="fail if any non-control alternative changes neither selected output")
    args = parser.parse_args()
    pulse, rust, data = [p.resolve(strict=True) for p in (args.pulse_probe, args.rust_probe, args.data_root)]
    pin = verify_data(data)
    plans = []
    with ThreadPoolExecutor(max_workers=4) as pool:
        comparison = [pool.submit(compare, pulse, rust, data, p) for p in PROFILES]
        native = [[pool.submit(output, [str(pulse), str(data), *profile, action, intensity, "10"],
                               data, 150) for action, intensity in CONDITIONS] for profile in PROFILES]
        for index, (runner, oracles) in enumerate(zip(comparison, native)):
            rows = runner.result()
            assert len(rows) == 3
            for (action, _), future, observed in zip(CONDITIONS, oracles, rows):
                direct_result = future.result()
                assert len(direct_result) == 1
                direct = direct_result[0]
                assert direct[:2] == ["pulse-candidate-v1", "4.4.0"] and REVISION.startswith(direct[2])
                assert len(direct) == 13 and direct[9] in {"replay-within-probe-tolerance", "replay-drift-observed"}
                assert len(observed) == 13 and observed[0] == action and observed[2] == "pulse-4.4.0"
                assert observed[9] == direct[9]
                a, b = [float(v) for v in direct[3:9]], [float(v) for v in observed[3:9]]
                delta_core, delta_rust = [float(v) for v in direct[10:]], [float(v) for v in observed[10:]]
                assert all(math.isfinite(v) for v in a + b + delta_core + delta_rust)
                assert all(close(p, q) for p, q in zip(a + delta_core, b + delta_rust))
                assert close(a[3] - a[0], 10.0)
                plans.append({"fixture": index + 1, "action": action, "output": a,
                              "restart_delta": delta_core, "restart_verdict": direct[9]})

    assert plans[0]["output"] != plans[3]["output"], "profiles not distinguished"
    by_fixture = {}
    for start in (0, 3):
        # Both alternatives start from the same fresh synthetic profile observations.
        for offset in (1, 2):
            assert all(close(a, b) for a, b in zip(plans[start]["output"][:3], plans[start+offset]["output"][:3]))
            by_fixture[str(start//3+1)+":"+plans[start+offset]["action"]] = not all(
                close(x, y) for x, y in zip(plans[start]["output"][4:], plans[start+offset]["output"][4:])
            )
    refused = subprocess.run([str(rust), str(pulse), str(data), "male", "30", "1.78", "75",
                              "unsupported-test-input", "0", "1000"], capture_output=True, check=False, timeout=6)
    assert refused.returncode != 0 and not refused.stdout and b"UnsupportedAction" in refused.stderr
    residual = [max(p["restart_delta"][i] for p in plans) for i in range(3)]
    within = sum(p["restart_verdict"] == "replay-within-probe-tolerance" for p in plans)
    print(json.dumps({"scope": "simumonde-pulse-optional-technical-probe-v1",
                      "pulse_revision": REVISION, "data_manifest_sha256": pin,
                      "observed_change_in_selected_outputs": by_fixture, "checked_profiles": 2, "checked_action_branches": 6,
                      "external_comparison": "direct-versus-rust-probe", "unsupported_refused": True,
                      "restart_branches_within_tolerance": within,
                      "restart_max_absolute_deltas": dict(zip(("seconds", "heart_rate_per_min", "breaths_per_min"), residual)),
                      "clinical_validation": False}, sort_keys=True))
    if args.require_observed_change and not all(by_fixture.values()):
        raise SystemExit("not every action changed a selected observation within the fixed test horizon")


if __name__ == "__main__":
    main()
