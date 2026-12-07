"""Frozen numerical reproduction metric; the targets are modeled, not observed."""
from decimal import Decimal
import math

from incretins_figure_alignment import ALIGNED, FIGURE_LABELS
from incretins_reference import require
from run_incretins_reference import trace

MODELED_ROUNDED_PEAKS = {"control":22,"middle":36,"upper":40}
COMPARISON_TOLERANCE = Decimal("0.1")
FIGURE_DOI = "10.1002/psp4.12520"


def evaluate(traces):
    require(set(traces)==set(FIGURE_LABELS))
    anchor, events, _ = ALIGNED
    phase = events[0]
    start, stop = anchor+phase.start, anchor+phase.start+phase.duration
    summary = {}
    for branch in FIGURE_LABELS:
        times, observed = trace(traces[branch])
        require(times==list(range(461)))
        points = [(time,value) for time,value in zip(times,observed["active_glp1"],strict=True)
                  if start<=time<=stop]
        require(len(points)==phase.duration+1)
        time, peak = max(points,key=lambda x:x[1])
        converted = Decimal(str(peak))*Decimal(1_000_000)
        expected = Decimal(MODELED_ROUNDED_PEAKS[branch])
        error = abs(converted-expected)/expected
        simple = float(converted)
        require(math.isfinite(simple))
        summary[branch] = {
            "peak_pmol_per_l":simple,"peak_model_minute":time,
            "reported_modeled_approx_peak_pmol_per_l":int(expected),
            "absolute_fractional_error":float(error),
            "within_prespecified_band":error<=COMPARISON_TOLERANCE,
        }
    return {
        "time_points_per_branch":461,"window_clock":"model-minutes",
        "closed_phase_minutes":[start,stop],"samples_in_phase_per_branch":phase.duration+1,
        "relative_error_tolerance":float(COMPARISON_TOLERANCE),
        "aligned_model_scope":"article-clock-and-active-event-aligned-derivation-only",
        "comparator_kind":"rounded-simulated-peaks-from-model-authors",
        "comparator_doi":FIGURE_DOI,
        "branches":summary,"all_in_band":all(r["within_prespecified_band"] for r in summary.values()),
        "observed_data_comparison":False,"individual_data_used":False,"clinical_validation":False,
    }
