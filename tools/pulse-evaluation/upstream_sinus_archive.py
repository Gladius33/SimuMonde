"""Reproduce the observed sampling of a pinned Pulse vendor verification archive."""
import csv
from decimal import Decimal
import hashlib
import io
import re
import zipfile

from study_inputs import read_regular, require

ARCHIVE_SHA512 = "dc2ab010ba57fc9274e9d0481318a3856e25bfdaedcb2517d3ea30deaf46a79c41b7c17a0ed06e40929a2f9d5f0590d64a8779be8f0a30172650e1140da746c9"
CSV = "scenarios/acls/NormalSinusToSinusTachycardiaResults.csv"
LOG = "scenarios/acls/NormalSinusToSinusTachycardia.log"
SAMPLE_MS = (0, 30000, 60000, 120000, 150000, 180000, 240000, 390000)
# Native probe row order; values in these units are already shared by CSV.
COLUMNS = ("OxygenSaturation", "HeartRate(1/min)", "MeanArterialPressure(mmHg)",
           "CardiacOutput(L/min)", "CentralVenousPressure(mmHg)", "HeartStrokeVolume(mL)")
NUMBER = re.compile(r"[+-]?[0-9]+(?:\.[0-9]+)?")


def printed(text):
    require(len(text) <= 23 and NUMBER.fullmatch(text), "nondecimal or unbounded vendor cell")
    value = Decimal(text)
    require(value.is_finite(), "nonfinite vendor cell")
    return value


def reference_rows(path):
    raw = read_regular(path, 8 * 1024 * 1024)
    require(hashlib.sha512(raw).hexdigest() == ARCHIVE_SHA512, "archive did not match pinned upstream SHA-512")
    expected = {Decimal(n)/1000: n for n in SAMPLE_MS}
    observed = {}
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        members = archive.infolist()
        require(len(members) == 2 and {m.filename for m in members} == {CSV, LOG},
                "upstream archive layout changed")
        require(0 < archive.getinfo(CSV).file_size <= 16 * 1024 * 1024, "upstream CSV out of bounds")
        with archive.open(CSV) as stream:
            rows = csv.reader(io.TextIOWrapper(stream,encoding="ascii",newline=""))
            columns = next(rows)
            require(len(columns) == 119 and len(columns) == len(set(columns)) and columns[0] == "Time(s)"
                    and all(key in columns for key in COLUMNS), "upstream CSV column contract changed")
            indices = [columns.index(key) for key in COLUMNS]
            count = 0
            for index,row in enumerate(rows):
                require(index < 19501 and len(row) == len(columns), "bad archived row count or width")
                position = printed(row[0])
                require(position == Decimal(index)/50, "archived grid does not match the fixed 20 ms clock")
                if position in expected:
                    observed[expected[position]] = tuple(printed(row[i]) for i in indices)
                count += 1
            require(count == 19501 and tuple(observed) == SAMPLE_MS, "missing registered archival comparison points")
    return observed


def native_values(trace):
    require(0 < len(trace) <= 16384 and trace.isascii() and trace.endswith(b"\n"), "invalid native trace size or encoding")
    lines = iter(trace.decode("ascii")[:-1].split("\n"))
    expected_header = ("simumonde-native-upstream-standard-sinus-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t"
                       "30000\t150000\t0.5\t20\t8\tsample-before-action")
    require(next(lines,None) == expected_header, "wrong upstream technical protocol")
    rows = {}
    for at in SAMPLE_MS:
        row = next(lines,"").split("\t")
        require(len(row) == 10 and row[:2] == ["observation",str(at)], "unexpected native comparison point")
        actual_t = printed(row[2])
        require(abs(actual_t-Decimal(at)/1000) <= Decimal("0.00000001"), "native clock not aligned to the archive")
        values = tuple(printed(x) for x in row[3:9])
        require(all(v >= 0 for v in values) and values[0] <= 1, "invalid native physiological signal")
        rows[at] = values
        if at in (30000,150000):
            receipt = "0.5\tapplied" if at == 30000 else "0\twithdrawn"
            require(next(lines,None) == f"action\t{at}\t{receipt}", "native command not at fixed upstream boundary")
    require(next(lines,None) == "complete\t390000\tsample-before-action" and next(lines,None) is None,
            "unsupported footer or additional native data")
    return rows


def compare(reference, candidate):
    require(tuple(reference) == tuple(candidate) == SAMPLE_MS, "unmatched technical sample grid")
    counts = {key: 0 for key in COLUMNS}
    max_bins = {key: Decimal(0) for key in COLUMNS}
    for at in SAMPLE_MS:
        for key, archived, live in zip(COLUMNS,reference[at],candidate[at],strict=True):
            half_bin = Decimal("0.5").scaleb(archived.as_tuple().exponent)
            ratio = abs(live-archived)/half_bin
            counts[key] += ratio <= 1
            max_bins[key] = max(max_bins[key],ratio)
    return {
        "samples": len(SAMPLE_MS), "comparisons": len(SAMPLE_MS)*len(COLUMNS),
        "comparisons_within_printed_half_bin": sum(counts.values()), "within_by_column": counts,
        "max_half_bin_ratio_by_column": {k:str(v) for k,v in max_bins.items()},
        "comparison_kind": "same-vendor-archived-rounded-regression",
        "independent_clinical_validation": False,
    }
