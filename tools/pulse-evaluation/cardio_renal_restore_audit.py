"""Audit native checkpoint samples without claiming equivalence or clinical validity."""
import math
import re
import struct
from dataclasses import dataclass

LIMIT = 32768
NATIVE = "simumonde-native-cardio-renal-pulmonary-v1"
AUDIT = "simumonde-native-cardio-renal-restore-audit-v1"
BOUNDARY = "sample-before-exercise-command"
FIELDS = (
    "oxygen-saturation:fraction", "arterial-oxygen-partial-pressure:mmHg",
    "arterial-carbon-dioxide-partial-pressure:mmHg", "cardiac-output:L/min",
    "pulmonary-ventilation:L/min", "mean-arterial-pressure:mmHg", "renal-blood-flow:mL/min",
    "native-glomerular-net-path-flow:mL/min", "native-averaged-ureter-path-flow:mL/min",
)
DECIMAL = re.compile(r"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?\Z")


def need(condition, reason):
    if not condition:
        raise ValueError(reason)


def number(value):
    need(len(value) <= 32 and DECIMAL.fullmatch(value), "invalid observation number")
    result = float(value)
    need(math.isfinite(result), "nonfinite observation")
    return result


def same(a, b):
    return struct.pack("!d", a) == struct.pack("!d", b)


@dataclass(frozen=True)
class Case:
    coeff: tuple
    onset: int
    withdrawal: int
    effort: float
    grid: tuple

    def phase(self, cut):
        need(cut in self.grid[1:-1] and cut not in (self.onset, self.withdrawal),
             "checkpoint must lie strictly inside a sampled phase")
        return "before" if cut < self.onset else "active" if cut < self.withdrawal else "after"


def read(raw, case, cut=None):
    """Match the exact native identity, requested inputs, and ordered row transitions."""
    need(len(raw) <= LIMIT and raw.endswith(b"\n"), "invalid audit length")
    lines = iter(raw[:-1].decode("ascii").split("\n"))
    head = next(lines).split("\t")
    mode = NATIVE if cut is None else AUDIT
    expected = [str(case.onset), str(case.withdrawal)]
    if cut is not None:
        case.phase(cut)
    need(len(head) == 13 + (cut is not None)
         and head[:4] == [mode, "pulse-4.4.0", "4.4.0", "5e29e5b"]
         and all(same(number(x), y) for x, y in zip(head[4:7], case.coeff, strict=True))
         and head[7:9] == expected and same(number(head[9]), case.effort)
         and head[10:] == ["20", str(len(case.grid)), BOUNDARY] + ([] if cut is None else [str(cut)]),
         "native identity, plan, or scope mismatch")

    def get():
        entry = next(lines, None)
        need(entry is not None, "truncated native result")
        return entry.split("\t")

    def observation(kind, time, epoch):
        row = get()
        need(len(row) == 12 and row[:2] == [kind, str(time)], "unexpected native sample")
        clock, *values = map(number, row[2:])
        need(clock >= 0 and (epoch is None or abs(clock - epoch - time / 1000) <= 1e-8)
             and all(v >= 0 and math.copysign(1, v) > 0 for v in values[:7])
             and values[0] <= 1 and values[1] > 0 and values[5] > 0,
             "invalid model clock or observation scope")
        return clock, tuple(values)

    reference, restored, epoch, snapshot = {}, {}, None, None
    for time in case.grid:
        clock, values = observation("observation", time, epoch)
        if epoch is None:
            need(time == 0, "missing time origin")
            epoch = clock
        reference[time] = (clock, values)
        if time == cut:
            row = get()
            need(len(row) == 3 and row[:2] == ["restore-checkpoint", str(time)]
                 and re.fullmatch(r"[1-9][0-9]{0,6}", row[2]), "invalid checkpoint marker")
            snapshot = int(row[2])
            need(snapshot <= 8 * 1024 * 1024, "checkpoint size exceeds bound")
        if cut is not None and time >= cut:
            restored[time] = observation("restored", time, epoch)
        if time in (case.onset, case.withdrawal):
            row = get()
            need(len(row) == 4 and row[:2] == ["exercise", str(time)]
                 and row[-1] == "accepted-by-model"
                 and same(number(row[2]), case.effort if time == case.onset else 0.),
                 "command trace does not match the sampled order")
    need(get() == ["complete", str(case.grid[-1]), BOUNDARY]
         and next(lines, None) is None, "unexpected final frontier or trailing output")
    return reference, restored, snapshot


def measure(baseline, audit, case, cut):
    reference, _, _ = read(baseline, case)
    uninterrupted, restored, size = read(audit, case, cut)

    def bits(series):
        return b"".join(struct.pack("!10d", clock, *v) for clock, v in series.values())

    need(bits(reference) == bits(uninterrupted),
         "capturing a checkpoint changed the reference run")
    return measure_suffix(reference, restored, case, cut, size)


def measure_suffix(reference, restored, case, cut, size, *, initial=False):
    need(tuple(restored) == tuple(t for t in case.grid if t >= cut), "wrong restored suffix")
    different = [0] * len(FIELDS)
    maximum = [0.] * len(FIELDS)
    first = [None] * len(FIELDS)
    clocks = 0
    for time, (clock, values) in restored.items():
        refclock, ref = reference[time]
        clocks += not same(clock, refclock)
        for i, (a, b) in enumerate(zip(ref, values, strict=True)):
            if not same(a, b):
                delta = abs(a - b)
                need(math.isfinite(delta), "comparison residual overflow")
                different[i] += 1
                maximum[i] = max(maximum[i], delta)
                if first[i] is None:
                    first[i] = time
    return {
        "cut_ms": cut, "phase": "initial" if initial else case.phase(cut), "checkpoint_bytes": size,
        "sampled_suffix_rows": len(restored), "clock_bit_mismatches": clocks,
        "all_values_bit_identical": clocks == 0 and not any(different),
        "signals": dict(zip(FIELDS, ({"bit_mismatches": n, "max_absolute_delta": d,
                                    "first_mismatch_ms": t}
                                    for n, d, t in zip(different, maximum, first, strict=True)), strict=True)),
    }


def measure_fresh(baseline, raw, case, cut, snapshot_bytes, *, initial=False):
    """Check a different process against the independently measured native epoch."""
    ref, _, _ = read(baseline, case)
    if initial:
        need(cut == 0 and case.grid[0] == 0 and case.onset > 0,
             "initial transfer requires a zero-time cut before the first command")
    else:
        case.phase(cut)
    header = ("simumonde-native-cardio-renal-initial-resume-v1" if initial else
              "simumonde-native-cardio-renal-fresh-resume-v1")
    need(isinstance(snapshot_bytes, int) and 0 < snapshot_bytes <= 8 * 1024 * 1024
         and 0 < len(raw) <= LIMIT and raw.endswith(b"\n"), "invalid fresh transcript")
    lines = iter(raw[:-1].decode("ascii").split("\n"))
    head = next(lines).split("\t")
    expect = baseline.split(b"\n", 1)[0].decode("ascii").split("\t")
    numeric = (4, 5, 6, 9)
    need(len(head) == 15
         and head[0] == header
         and all(same(number(head[i]), number(expect[i])) if i in numeric
                 else head[i] == expect[i] for i in range(1, 13))
         and head[13:] == [str(cut), str(snapshot_bytes)], "fresh identity or handoff differs")
    restored = {}
    epoch = ref[0][0]
    for time in (t for t in case.grid if t >= cut):
        row = next(lines, "").split("\t")
        need(len(row) == 12 and row[:2] == ["restored", str(time)], "invalid fresh sample order")
        clock, *values = map(number, row[2:])
        need(abs(clock-epoch-time/1000.) <= 1e-8
             and all(v >= 0 and math.copysign(1, v) > 0 for v in values[:7])
             and values[0] <= 1 and values[1] > 0 and values[5] > 0, "invalid fresh clock or signal")
        restored[time] = (clock, tuple(values))
        if time in (case.onset, case.withdrawal):
            event = next(lines, "").split("\t")
            need(len(event) == 4 and event[:2] == ["exercise", str(time)]
                 and same(number(event[2]), case.effort if time == case.onset else 0.)
                 and event[3] == "accepted-by-model", "lost or repeated future command")
    need(next(lines, "") == f"complete\t{case.grid[-1]}\t{BOUNDARY}"
         and next(lines, None) is None, "fresh transcript has wrong completion")
    return measure_suffix(ref, restored, case, cut, snapshot_bytes, initial=initial)


def contrast_builds(pristine, candidate):
    """Align comparable cases and count repaired, persistent and new residuals."""
    need(len(pristine) == len(candidate) and len(pristine) > 0, "unequal case coverage")
    need(len({c["input_sha256"] for c in pristine}) == len(pristine), "duplicate case identity")
    results = []
    for before, after in zip(pristine, candidate, strict=True):
        need(before["input_sha256"] == after["input_sha256"], "case identity changed")
        need(len(before["cuts"]) == len(after["cuts"]) and len(before["cuts"]) > 0,
             "unequal checkpoint coverage")
        same_baseline = before["baseline_sha256"] == after["baseline_sha256"]
        rows = []
        for prior, next_ in zip(before["cuts"], after["cuts"], strict=True):
            keys = ("cut_ms", "phase", "sampled_suffix_rows")
            need(all(prior[k] == next_[k] for k in keys), "checkpoint coverage changed")
            def count(row):
                return row["clock_bit_mismatches"] + sum(row["signals"][k]["bit_mismatches"] for k in FIELDS)

            old, new = count(prior), count(next_)
            status = ("uncomparable-baseline" if not same_baseline else
                      "sampled-residuals-removed" if old and not new else
                      "sampled-new-residuals" if not old and new else
                      "sampled-residuals-remain" if old else "sampled-exact-in-both")
            rows.append({**{k: prior[k] for k in keys}, "pristine_bit_mismatches": old,
                         "experimental_bit_mismatches": new, "status": status})
        results.append({"input_sha256": before["input_sha256"],
                        "same_uninterrupted_observations": same_baseline, "cuts": rows})
    return results


def sampled_repair_gate(comparison):
    """Require demonstrated improvement and no residual at any covered point."""
    if not comparison:
        return False
    rows = [cut for case in comparison for cut in case["cuts"]]
    return (any(row["status"] == "sampled-residuals-removed" for row in rows)
            and all(row["status"] in ("sampled-residuals-removed", "sampled-exact-in-both")
                    for row in rows))
