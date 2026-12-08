"""Private 2×2 numerical comparison; no patient, dose selection, or observed data."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import math
import re
from pathlib import Path
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

from gim_author_table import OVERLAY_PINS, TABLE_SHA256, workbook_reader_probe
from gim_pair_summary import integrated_delta_area, sampled_delta_bounds
from gim_profile_event import ARMS, derive, digest, verify_arm
from gim_sealed_reference import OBSERVERS, POINTS, SIZE, SOURCE_PIN, UNIT, require
from private_osp_runtime import PACKAGE_SHA256, stage, verified_file
from run_gim_meal_reference import open_trace
from simmodel_sealed_native import execute

CASES = tuple((profile, arm) for profile in OVERLAY_PINS for arm in ARMS)
FLOOR = 1e-12


def worker(rt, xml, profile, arm):
    with xml.open("rb") as f:
        raw = f.read(SIZE + 1024)
    require(0 < len(raw) < SIZE + 1024)
    verify_arm(raw, profile, arm)
    return execute(rt, xml, OBSERVERS, dict.fromkeys(OBSERVERS, UNIT), POINTS)


def _paired_arrays(raw):
    require(set(raw) == set(CASES))
    traces = {case: open_trace(payload) for case, payload in raw.items()}
    trends = {}
    report = {}
    for p in OVERLAY_PINS:
        control, event = (traces[p, arm] for arm in ARMS)
        require(all(control[k][0] == event[k][0] for k in OBSERVERS))
        trends[p] = {}
        for k in OBSERVERS:
            delta = [y - x for x, y in zip(control[k], event[k], strict=True)]
            require(all(math.isfinite(x) for x in delta))
            trends[p][k] = delta
        report[p] = {
            "arm_trace_sha256": {arm: digest(json.dumps(traces[p, arm], sort_keys=True, allow_nan=False).encode())
                                 for arm in ARMS},
            "nonzero_event_minus_control_points": {
                k: sum(abs(x) > FLOOR for x in trends[p][k]) for k in OBSERVERS
            },
        }
    interactions = {}
    for k in OBSERVERS:
        healthy, t1dm = (trends[p][k] for p in ("Healthy", "T1DM"))
        interaction = [y - x for x, y in zip(healthy, t1dm, strict=True)]
        require(all(math.isfinite(x) for x in interaction) and interaction[0] == 0)
        interactions[k] = interaction
    return report, trends, interactions


def pairs(raw):
    report, _, interactions = _paired_arrays(raw)
    return report, {k: sum(abs(x) > FLOOR for x in d) for k, d in interactions.items()}


def quantitative_profile_event(raw, window=(0, POINTS - 1)):
    """Summarize paired effects; never subtract unmatched absolute curves."""
    _, trends, interactions = _paired_arrays(raw)
    return _quantify(trends, interactions, window)


def valid_window(window):
    start, end = window
    require(type(start) is int and type(end) is int and 0 <= start < end < POINTS)
    return start, end


def _quantify(trends, interactions, window):
    start, end = valid_window(window)
    def metrics(observations):
        out = {}
        for k, values in observations.items():
            selected = values[start:end + 1]
            bounds = sampled_delta_bounds(selected)
            for summary in bounds.values():
                summary["minute"] += start
            out[k] = {**bounds, "linear_grid_area": integrated_delta_area(selected)}
        return out
    return {"time_unit": "minute", "sample_unit": "umol/L",
            "window": {"start_minute": start, "end_minute": end, "samples": end - start + 1},
            "area_unit": "umol*minute/L", "within_profile_sign": "event-minus-control",
            "across_profile_sign": "T1DM-minus-Healthy-within-profile-differences",
            "within_profile": {p: metrics(z) for p, z in trends.items()},
            "difference_of_differences": metrics(interactions)}



def run(model, table, archive, window=None):
    if window is not None:
        valid_window(window)
    with verified_file(model, SIZE, SOURCE_PIN) as f:
        stock = f.read(SIZE + 1)
    profiles = {p: derive(stock, table, p) for p in OVERLAY_PINS}
    entry = Path(__file__).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="simumonde-gim-profile-event-") as directory:
        root = Path(directory)
        rt = root / "runtime"
        stage(archive, rt)
        env = {"HOME": str(root), "LC_ALL": "C", "LD_LIBRARY_PATH": str(rt), "PATH": "/no-programs-allowed"}
        paths = {case: root / f"{case[0]}-{case[1]}.xml" for case in CASES}
        for (profile, arm), path in paths.items():
            path.write_bytes(profiles[profile][0][arm])

        def one(case):
            output = subprocess.run(
                [sys.executable, "-B", "-E", "-s", "-S", entry, "--private-worker", rt, paths[case], *case],
                env=env, cwd=root, capture_output=True, timeout=160, check=False,
            )
            require(output.returncode == 0 and not output.stderr and 0 < len(output.stdout) <= 40_000)
            return output.stdout

        with ThreadPoolExecutor(max_workers=4) as pool:
            first = dict(zip(CASES, pool.map(one, CASES), strict=True))
            repeat = dict(zip(CASES, pool.map(one, CASES), strict=True))
        require(first == repeat)
        comparisons, trends, interactions = _paired_arrays(first)
        contrast = {k: sum(abs(x) > FLOOR for x in d) for k, d in interactions.items()}
        require(any(contrast.values()) and all(any(x["nonzero_event_minus_control_points"].values())
                                               for x in comparisons.values()))
    result = {
        "schema": "simumonde-gim-source-profile-event-audit-v1",
        "scope": "virtual-profile-stock-event-numerical-interaction-only",
        "runtime_sha256": PACKAGE_SHA256, "model_source_sha256": SOURCE_PIN, "parameter_workbook_sha256": TABLE_SHA256,
        "arms": len(CASES), "observations_per_observer": POINTS,
        "reference_profiles": {p: profiles[p][1] for p in OVERLAY_PINS},
        "paired": comparisons, "nonzero_difference_of_differences_points": contrast,
        "initial_observations_match_within_profile": True, "repeat_exact_in_fresh_processes": True,
        "individual_data_used": False, "observed_data_comparison": False, "clinical_validation": False,
        "raw_trajectories_published": False, "release_authorized": False,
    }
    if window is not None:
        result["schema"] = "simumonde-gim-source-profile-event-window-summary-v1"
        result["numerical_summary"] = _quantify(trends, interactions, window)
    return result


def proof_wire(x):
    # Report only the tested reference scope; native rows never cross this interface.
    require(x["schema"] == "simumonde-gim-source-profile-event-audit-v1"
            and x["arms"] == 4 and x["observations_per_observer"] == POINTS
            and x["clinical_validation"] is False and x["observed_data_comparison"] is False
            and x["individual_data_used"] is False and x["release_authorized"] is False
            and x["raw_trajectories_published"] is False
            and x["initial_observations_match_within_profile"] is True
            and x["repeat_exact_in_fresh_processes"] is True)
    require(set(x["paired"]) == set(OVERLAY_PINS)
            and set(x["nonzero_difference_of_differences_points"]) == set(OBSERVERS))
    report = ["simumonde-gim-profile-event-proof-v1",
              f"model\t{SOURCE_PIN}", f"table\t{TABLE_SHA256}", f"runtime\t{PACKAGE_SHA256}",
              f"grid\t{POINTS}\t4\t3\tminute"]
    for p in OVERLAY_PINS:
        digests = x["paired"][p]["arm_trace_sha256"]
        require(set(digests) == set(ARMS)
                and all(type(h) is str and len(h) == 64 and set(h) <= set("0123456789abcdef")
                        for h in digests.values()))
        for arm in ARMS:
            report.append(f"arm\t{p}\t{arm}\t{digests[arm]}")
        counts = x["paired"][p]["nonzero_event_minus_control_points"]
        require(set(counts) == set(OBSERVERS)
                and all(type(n) is int and 0 <= n < POINTS for n in counts.values()))
        report.append("change\t" + p + "\t" + "\t".join(str(counts[k]) for k in OBSERVERS))
    contrast = x["nonzero_difference_of_differences_points"]
    require(all(type(n) is int and 0 <= n < POINTS for n in contrast.values()))
    report.append("contrast\t" + "\t".join(str(contrast[k]) for k in OBSERVERS))
    report.append("complete\texact-fresh-repeat\twithin-profile\tno-clinical-inference")
    return "\n".join(report) + "\n"


def numerical_window_wire(result):
    require(result["schema"] == "simumonde-gim-source-profile-event-window-summary-v1")
    require(result["repeat_exact_in_fresh_processes"] is True
            and result["initial_observations_match_within_profile"] is True
            and all(result[name] is False for name in
                    ("clinical_validation", "individual_data_used",
                     "release_authorized", "raw_trajectories_published")))
    proof_wire({**result, "schema": "simumonde-gim-source-profile-event-audit-v1"})
    summary = result["numerical_summary"]
    window = summary["window"]
    start, end = valid_window((window["start_minute"], window["end_minute"]))
    require(window["samples"] == end - start + 1)
    lines = ["simumonde-gim-factorial-window-proof-v1\tminute\tumol/L\tumol*minute/L",
             f"window-minute\t{start}\t{end}\t{end-start+1}"]
    for label, series in [
        *((p, summary["within_profile"][p]) for p in ("Healthy", "T1DM")),
        ("difference-of-differences", summary["difference_of_differences"]),
    ]:
        for name in ("glucose", "insulin", "glucagon"):
            row = series[name]
            lo, hi, last, area = (row[k] for k in ("minimum", "maximum", "final", "linear_grid_area"))
            require(last["minute"] == end)
            lines.append("\t".join(map(str, (label, name, lo["minute"], lo["difference"],
                                                   hi["minute"], hi["difference"], last["difference"],
                                                   area["above_zero"], area["below_zero_magnitude"],
                                                   area["signed_net"]))))
    lines.append("complete\tnative-exact-fresh-repeat\tno-clinical-inference")
    return "\n".join(lines) + "\n"


def minute_arg(raw):
    if re.fullmatch(r"0|[1-9][0-9]{0,2}", raw) is None:
        raise argparse.ArgumentTypeError("expected an unsigned whole minute")
    return int(raw)


def main():
    if sys.argv[1:] == ["--workbook-reader-check"]:
        workbook_reader_probe()
        return
    if len(sys.argv) == 6 and sys.argv[1] == "--private-worker":
        try:
            print(json.dumps(worker(Path(sys.argv[2]), Path(sys.argv[3]), *sys.argv[4:]), allow_nan=False))
        except (OSError, ValueError, TypeError, KeyError, ET.ParseError):
            raise SystemExit(2)
        return
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--proof-wire", action="store_true")
    modes.add_argument("--numerical-summary-window", type=minute_arg, nargs=2,
                       metavar=("START", "END"), help="summarize the common inclusive minute interval")
    modes.add_argument("--numerical-window-proof-wire", type=minute_arg, nargs=2,
                       metavar=("START", "END"), help="emit the bounded operator wire format")
    parser.add_argument("--operator-model-reference", required=True, type=Path)
    parser.add_argument("--operator-parameter-table", required=True, type=Path)
    parser.add_argument("--operator-runtime-archive", required=True, type=Path)
    a = parser.parse_args()
    try:
        require(sys.platform == "linux")
        window = a.numerical_summary_window or a.numerical_window_proof_wire
        if window is not None:
            valid_window(window)
        result = run(a.operator_model_reference, a.operator_parameter_table,
                     a.operator_runtime_archive, window=window)
        if a.proof_wire:
            output = proof_wire(result)
        elif a.numerical_window_proof_wire:
            output = numerical_window_wire(result)
        else:
            output = json.dumps(result, sort_keys=True, allow_nan=False) + "\n"
    except (OSError, ImportError, ValueError, TypeError, KeyError, ET.ParseError, subprocess.SubprocessError):
        parser.exit(2, "pinned-gim-profile-event-audit-refused\n")
    sys.stdout.write(output)


if __name__ == "__main__":
    main()
