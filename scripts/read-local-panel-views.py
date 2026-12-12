#!/usr/bin/env python3
"""Read recorded fictional exercise or timing observations; never run a model."""
import math
import re


SCHEMA = "simumonde-fictional-exercise-panel-result-v1"
BRANCHES = ("reference", "low", "high", "low-delta", "high-delta")
CHANNELS = ("hr", "rr", "map")
UNITS = ("1/min", "1/min", "mmHg")
COLUMNS = ["columns", "offset-ms", "clock-s", *(
    f"{branch}-{channel}:{unit}" for branch in BRANCHES
    for channel, unit in zip(CHANNELS, UNITS, strict=True)
)]
TOKEN = re.compile(r"[A-Za-z0-9][A-Za-z0-9._+\-]{0,62}")
NUM = re.compile(r"-?(?:0|[1-9][0-9]{0,31})(?:\.[0-9]{1,40})?(?:[eE][+-]?[0-9]{1,3})?")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def numeric(value):
    require(NUM.fullmatch(value), "invalid observation number")
    number = float(value)
    require(math.isfinite(number), "nonfinite observation")
    return number


def project(output, document):
    """Project the exact authored order and retain native decimal spellings."""
    require(type(output) is str and 0 < len(output) <= 32768 and output.isascii()
            and output.endswith("\n") and "\r" not in output, "invalid panel output framing")
    lines = iter(output[:-1].split("\n"))
    engine = document["engine"]
    route = next(lines, "").split("\t")
    require(len(route) == 5 and route[:2] == ["simumonde-fictional-study-route-v1", engine]
            and route[3:] == ["native-result", "no-fallback-no-coupling"], "not the declared native route")
    head = next(lines, "").split("\t")
    require(len(head) == 5 and head[:2] == [SCHEMA, engine] and TOKEN.fullmatch(head[2])
            and re.fullmatch(r"[1-9][0-9]{0,5}", head[3])
            and head[4] == "boundary-observed-before-control", "incorrect native panel identity")
    start, stop = document["window_ms"]
    controls = next(lines, "").split("\t")
    require(len(controls) == 5 and controls[:3] == ["controls", str(start), str(stop)]
            and [numeric(x) for x in controls[3:]] == [numeric(x) for x in document["control_levels"]],
            "recorded control differs from authored panel")
    require(next(lines, "").split("\t") == COLUMNS, "unexpected measurements or units")
    grid = document["sample_ms"]
    subjects = []
    for subject in document["subjects"]:
        label = subject["label"]
        require(next(lines, "") == "case\t" + label, "recorded subject order or label differs")
        samples, previous_clock = [], None
        for expected in grid:
            fields = next(lines, "").split("\t")
            require(len(fields) == 18 and fields[:2] == ["sample", str(expected)],
                    "observations did not follow the exact authored sample grid")
            clock, *values = map(numeric, fields[2:])
            require(previous_clock is None or clock > previous_clock, "nonincreasing native clock")
            previous_clock = clock
            require(all(values[arm * 3 + j] - values[j] == values[(arm + 2) * 3 + j]
                        for arm in (1, 2) for j in range(3)), "inconsistent within-profile difference")
            rows = {branch:dict(zip(CHANNELS, fields[3+i*3:6+i*3], strict=True))
                    for i,branch in enumerate(BRANCHES)}
            samples.append({"offset_ms":expected,"reference_native_clock_s":fields[2],**rows})
        subjects.append({"label":label,"samples":samples})
    require(next(lines, "") == f"complete\t2\t{len(grid)}\twithin-profile-only-no-clinical-inference"
            and next(lines, None) is None, "incomplete or extended native output")
    return {"selected_engine":engine,"native_revision":head[2],"native_step_ms":int(head[3]),
            "window_ms":[start,stop],"control_levels":document["control_levels"],
            "units":dict(zip(CHANNELS, UNITS, strict=True)),
            "sampling":"boundary-observed-before-control","subjects":subjects}


def project_timing(output, document):
    """Project the already verified timing transcript, preserving decimal lexemes."""
    _, head, _, *rows = [line.split("\t") for line in output.splitlines()]
    contrasts, samples = [], []
    for row in rows:
        if row[0] == "contrast":
            _, subject, preset, offset, phase, delta = row
            contrasts.append({"subject":subject,"preset":preset,"offset_ms":int(offset),
                              "phase":phase,"oxygen_fraction_late_minus_early":delta})
        elif row[0] == "sample":
            _, subject, preset, schedule, offset, clock, selection, hr, rr, tv, er, sat = row
            samples.append({"subject":subject,"preset":preset,"schedule":schedule,
                            "offset_ms":int(offset),"native_clock_s":clock,"modeled_selection":selection,
                            "heart_per_min":hr,"breaths_per_min":rr,"tidal_volume_ml":tv,
                            "expiratory_resistance_cmh2o_s_per_l":er,"oxygen_saturation_fraction":sat})
    return {"selected_engine":head[1],"native_revision":head[2],"native_step_ms":int(head[3]),
            "withdrawal_ms":document["withdrawal_ms"],"selection_start_ms":document["selection_start_ms"],
            "samples":samples,"contrasts":contrasts}


def load_local(name, filename):
    import importlib.util
    from pathlib import Path
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(filename))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def readout(document, document_pin, receipt, receipt_pin):
    """Check both pinned inputs and project measurements without a kit or provider."""
    import json
    from hashlib import sha256
    require(type(document) is bytes and 0 < len(document) <= 16384
            and sha256(document).hexdigest() == document_pin, "incorrect pinned document bytes")
    checks = load_local("_panel_readout_receipt", "reproduce-local-study-receipt.py")
    verified, _ = checks.checked_structured_receipt(receipt, receipt_pin, document)
    source = checks.MATCH.checked(verified)
    authored = json.loads(document)
    require(authored["engine"] == source["selected_engine"], "not a matching fictional panel")
    if authored["schema"] == "simumonde-fictional-exercise-panel-json-v1":
        schema = "simumonde-fictional-exercise-panel-readout-v1"
        observations = project(source["rendered_output"], authored)
    elif authored["schema"] == "simumonde-fictional-copd-timing-panel-trajectory-json-v2":
        # checked_structured_receipt already validated the full native transcript.
        schema = "simumonde-fictional-copd-timing-trajectory-readout-v1"
        observations = project_timing(source["rendered_output"], authored)
    else:
        raise ValueError("not a supported fictional panel for readout")
    return checks.MATCH.canonical({
        "schema":schema,
        "document_sha256":document_pin,"receipt_sha256":receipt_pin,
        "request_sha256":source["request_sha256"],"native_output_sha256":source["output_sha256"],
        "observations":observations,
        "native_executed_by_readout":False,"receipt_authenticity_established":False,
        "clinical_validation":False,
    })


def main():
    import argparse
    from pathlib import Path
    import sys
    sys.dont_write_bytecode = True
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("document", type=Path)
    args.add_argument("--document-sha256", required=True)
    args.add_argument("--receipt", type=Path, required=True)
    args.add_argument("--receipt-sha256", required=True)
    options = args.parse_args()
    checks = load_local("_panel_readout_bounds", "reproduce-local-study-receipt.py")
    try:
        document = checks.RUN.KIT.read_regular(options.document, 16384)
        receipt = checks.RUN.KIT.read_regular(options.receipt, checks.MATCH.MAX_RECEIPT)
        result = readout(document, options.document_sha256, receipt, options.receipt_sha256)
    except (OSError, ValueError, TypeError, KeyError, RecursionError, OverflowError) as error:
        print(f"Panel readout refused: {error}", file=sys.stderr)
        return 2
    sys.stdout.buffer.write(result)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
