"""Private fictional engine regression; no clinical measurements or assertions."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import math
import os
from pathlib import Path
import struct
import subprocess
import tempfile

from oxygen_cycle_matrix import Case, LIMIT as MATRIX_LIMIT, parse_matrix, summarize
from study_inputs import MAX_BINARY, REVISION, SHA_RE, digest, read_regular, require, snapshot_data
from support_window_audit import ARMS as WINDOW_ARMS, SIGNALS as WINDOW_SIGNALS, measured_differences, prepare, read_trace

CASES = (
    (("female", "43", "1.68", "65"), "0.3", 1000, 10000,
     (0,1000,10000,10100,10200,10300,10400,10500,11000,12000,15000,20000,30000,60000)),
    (("male", "39", "1.76", "72"), "0.25", 2000, 20000,
     (0,2000,20000,20100,20200,20300,20500,21000,22000,25000,30000,40000,60000)),
)
BASE_FIELDS = ("time","oxygen-saturation","arterial-o2","venous-o2","arterial-co2",
               "cardiac-output","pulmonary-ventilation")
FIELDS = BASE_FIELDS + ("heart-rate","stroke-volume","baseline-rate","baroreceptor-enabled",
                        "baroreceptor-scale","chemoreceptor-enabled","chemoreceptor-scale",
                        "mean-cycle-arterial-o2","mean-cycle-arterial-co2","mean-cycle-arterial-o2-delta")
BASE_WIDTH = len(BASE_FIELDS)
PATCH_SCOPE = "fictional-pulse-oxygen-cycle-experiment-no-general-replay"
MANIFEST_SHA = "108bf3b2db3c286db762c08da2dfdc163329fe632ff398a45332763bbe40ab52"

def packed(values):
    return struct.pack(f"!{len(values)}d", *values)

def native(probe, mode, args, data=None):
    work = probe.parent
    env = {"PATH":os.defpath, "LC_ALL":"C", "HOME":str(work), "TMPDIR":str(work)}
    result = subprocess.run([str(probe), mode, *args], input=data, capture_output=True,
                            check=True, timeout=160, cwd=work, env=env)
    require(not result.stderr and 0 < len(result.stdout) <= 8*1024*1024+32768,
            "unexpected native output")
    return result.stdout


def header(raw, mode, commit):
    first = raw.partition(b"\n")[0].split(b"\t")
    require(first[:4] == [mode.encode("ascii"), b"pulse-4.4.0", b"4.4.0", commit.encode("ascii")],
            "unexpected native protocol or identity")


def frame(raw):
    head, sep, body = raw.partition(b"\n")
    version, trace, opaque = head.split(b"\t")
    require(sep and version == b"simumonde-native-fibrosis-capture-frame-v1"
            and trace.isdigit() and opaque.isdigit() and len(trace)<=5 and len(opaque)<=7,
            "invalid private capture frame")
    n,s = int(trace),int(opaque)
    require(str(n).encode()==trace and str(s).encode()==opaque and 1<=n<=16384
            and 1<=s<=8*1024*1024 and len(body)==n+s, "invalid private capture frame length")
    return body[:n],body[n:]


def rows(raw, kind, expected, width):
    out = {}
    for line in raw.decode("ascii").splitlines():
        p = line.split("\t")
        if p[0] != kind:
            continue
        t = int(p[1])
        values = tuple(map(float, p[2:]))
        if t in out or len(values) != width or not all(map(math.isfinite, values)):
            raise ValueError(f"{kind}: invalid row at {t}")
        out[t] = values
    if tuple(out) != expected:
        raise ValueError(f"{kind}: invalid grid {list(out)} != {expected}")
    return out


ARM = "pulse-default-virtual-support-v1"
BOUNDARY = "sample-before-support"
LIVE = "simumonde-native-fibrosis-support-v1"
AUDIT = "simumonde-native-oxygen-cycle-restore-audit-v1"
RESUME = "simumonde-native-fibrosis-resume-v1"


def check_trace(raw, mode, commit, *, grid, onset, cut, severity, state_size=None):
    """Bind all frame records to the actual local request and phase sequence."""
    header(raw, mode, commit)
    text = raw.decode("ascii")
    require(text.endswith("\n"), "native completion is missing")
    first, *body = text[:-1].split("\n")
    h = first.split("\t")
    suffix = tuple(at for at in grid if at >= cut)

    def number(token, maximum):
        require(token.isdigit() and len(token) <= len(str(maximum)), "malformed native count")
        value = int(token)
        require(str(value) == token and 0 < value <= maximum, "unbounded native count")
        return value

    if mode == RESUME:
        require(len(h) == 7 and h[4] == str(cut), "invalid restoration header")
        step = number(h[5], 100)
        require(state_size is not None and number(h[6], 8*1024*1024) == state_size,
                "restored input size does not match the captured checkpoint")
        expected = [("restored", str(at)) for at in suffix]
        complete = ["complete", str(grid[-1])]
    else:
        require(mode in (LIVE, AUDIT) and len(h) == (11 if mode == AUDIT else 10),
                "invalid native observation header")
        require(math.isfinite(float(h[4])) and packed([float(h[4])]) == packed([float(severity)]),
                "unbound model parameter")
        require(h[5:7] == [ARM, str(onset)] and h[8:10] == [str(len(grid)), BOUNDARY],
                "unbound model grid or action boundary")
        if mode == AUDIT:
            require(h[10] == str(cut), "unbound audited checkpoint")
        step = number(h[7], 100)
        expected = []
        for at in grid:
            expected.append(("observation", str(at)))
            if at == onset:
                expected.append(("support", str(at)))
            if mode == AUDIT and at == cut:
                expected.append(("checkpoint", str(at)))
            if mode == AUDIT and at >= cut:
                expected.append(("restored", str(at)))
        complete = ["complete", str(grid[-1]), BOUNDARY, "oxygen-action-accepted"]
    require(100 % step == 0 and all(at % step == 0 for at in grid), "native lattice changed")
    require(len(body) == len(expected)+1 and body[-1].split("\t") == complete,
            "unexpected native completion or frame length")
    for line, ends in zip(body[:-1], expected, strict=True):
        fields = line.split("\t")
        require(tuple(fields[:2]) == ends, "native frame contains a missing or misordered event")
        if ends[0] == "support":
            require(fields[2:] == [ARM], "different support action")
        if ends[0] == "checkpoint":
            require(len(fields) == 3, "malformed native checkpoint event")
            number(fields[2], 8*1024*1024)


def check_clock(sequence, origin):
    require(math.isfinite(origin) and origin >= 0.0, "invalid origin clock")
    for at, signals in sequence.items():
        require(signals[0] >= 0.0 and abs((signals[0]-origin) - at/1000.0) <= 1e-8,
                "native sample clock changed")


def profile(probe, other_probe, data, definition, commit, peer_commit=None):
    attrs, severity, onset, cut, grid = definition
    args = [str(data),*attrs,severity,ARM,*map(str,(onset,cut,*grid))]
    scope = dict(grid=grid, onset=onset, cut=cut, severity=severity)
    suffix = tuple(t for t in grid if t >= cut)
    audit = native(probe, "--oxygen-cycle-restore-audit", args)
    check_trace(audit, AUDIT, commit, **scope)
    same_original = rows(audit, "observation", grid, len(FIELDS))
    same_restored = rows(audit, "restored", suffix, len(FIELDS))
    trace, state = frame(native(probe, "--fibrosis-support-capture-worker", args))
    check_trace(trace, LIVE, commit, **scope)
    fresh_original = rows(trace, "observation", grid, BASE_WIDTH)
    fresh = native(probe, "--fibrosis-support-resume-worker", args, state)
    check_trace(fresh, RESUME, commit, state_size=len(state), **scope)
    fresh_restored = rows(fresh, "restored", suffix, BASE_WIDTH)
    origin = same_original[0][0]
    for sequence in (same_original, same_restored, fresh_original, fresh_restored):
        check_clock(sequence, origin)
    for t in grid:
        require(packed(same_original[t][:BASE_WIDTH]) == packed(fresh_original[t]), "unstable live arm")
    report = {
        "profile": attrs[0], "cut_ms":cut, "postcut_pairs":len(suffix),
        "same_process": delta(same_original, same_restored, len(FIELDS)),
        "new_process": delta(fresh_original, fresh_restored, BASE_WIDTH),
        "factor_trace_sha256":digest(audit)
    }
    if other_probe:
        # Legacy native state goes from a trusted child directly to another child.
        legacy = native(other_probe, "--fibrosis-support-resume-worker", args, state)
        check_trace(legacy, RESUME, peer_commit, state_size=len(state), **scope)
        legacy_rows = rows(legacy, "restored", suffix, BASE_WIDTH)
        check_clock(legacy_rows, origin)
        report["legacy_in_candidate"] = delta(fresh_original, legacy_rows, BASE_WIDTH)
    return same_original, report


def delta(a, b, width):
    mismatch={}
    for i, label in enumerate(FIELDS[:width]):
        diffs=[(t, abs(a[t][i]-b[t][i])) for t in b
               if struct.pack("d", a[t][i]) != struct.pack("d", b[t][i])]
        if diffs:
            mismatch[label]={"first_ms":diffs[0][0], "count":len(diffs),
                             "max_abs":max(d for _,d in diffs)}
    return mismatch

def stage_binary(src, expected, target):
    require(SHA_RE.fullmatch(expected), "expected a trusted local executable digest")
    raw = read_regular(src, MAX_BINARY)
    require(digest(raw)==expected, "unexpected local executable digest")
    with target.open("xb") as file:
        file.write(raw)
    target.chmod(0o500)
    return target



def candidate_revision(layout):
    """Only these two known compiler layouts are accepted, never a free-form hash."""
    if layout == "source-export":
        return ""
    if layout == "pinned-worktree":
        return REVISION[:7]
    raise ValueError("unrecognized candidate source layout")


def verify(args, matrix=None, matrix_sha=None):
    if matrix is None:
        matrix=tuple(Case(f"case-{i:02}",item) for i,item in enumerate(CASES,1))
    require(args.pristine_sha256!=args.candidate_sha256, "use two distinct engine builds")
    pristine_commit = REVISION[:7]
    candidate_commit = candidate_revision(args.candidate_layout)
    with tempfile.TemporaryDirectory(prefix="simumonde-oxygen-cycle-audit-") as work:
        root=Path(work)
        pristine=stage_binary(args.pristine,args.pristine_sha256,root/"pristine")
        candidate=stage_binary(args.candidate,args.candidate_sha256,root/"candidate")
        data=root/"assets"
        actual,_=snapshot_data(args.data,data)
        require(actual==MANIFEST_SHA, "unexpected native technical data manifest")
        with ThreadPoolExecutor(max_workers=4) as pool:
            jobs=[(case.case_id,pool.submit(profile,pristine,candidate,data,case.native,pristine_commit,candidate_commit),
                   pool.submit(profile,candidate,None,data,case.native,candidate_commit)) for case in matrix]
            cases=[]
            for case_id,first,second in jobs:
                before, original=first.result()
                after, patched=second.result()
                row={"pristine":original,"experimental":patched,
                     "uninterrupted_trace_diff":delta(before,after,len(FIELDS))}
                if matrix_sha is not None:
                    row["case_id"]=case_id
                cases.append(row)
        report={"scope":PATCH_SCOPE, "source_revision":REVISION,
                "same_process_signals":len(FIELDS), "fresh_process_signals":BASE_WIDTH,
                "pristine_sha256":args.pristine_sha256,"candidate_sha256":args.candidate_sha256,
                "candidate_source_layout":args.candidate_layout,
                "candidate_native_revision":candidate_commit if candidate_commit else None,
                "native_state_distributed":False,"clinical_validation":False,
                "general_replay_guarantee":False,"cases":cases}
        if matrix_sha is not None:
            report["matrix_sha256"]=matrix_sha
            report["scope"]="operator-authored-fictional-snapshot-matrix-only"
        return report


def closes_sampled_gap(report):
    if len(report["cases"])!=len(CASES):
        return False
    for case,(profile,_,_,cut,grid) in zip(report["cases"],CASES,strict=True):
        expected=(profile[0],cut,sum(t>=cut for t in grid))
        for mode in ("pristine","experimental"):
            got=case[mode]
            if (got["profile"],got["cut_ms"],got["postcut_pairs"])!=expected:
                return False
        if not (
            case["pristine"]["new_process"].get("cardiac-output",{}).get("count",0)>0
            and case["pristine"]["same_process"].get("mean-cycle-arterial-o2",{}).get("count",0)>0
            and case["pristine"]["legacy_in_candidate"].get("cardiac-output",{}).get("count",0)>0
            and not case["experimental"]["same_process"] and not case["experimental"]["new_process"]
            and not case["uninterrupted_trace_diff"]
        ):
            return False
    return True



def matrix_gate(coverage):
    """Report scoped observations without admitting any old or arbitrary checkpoint."""
    cases = coverage["cases"]
    passes = bool(cases) and all(
        case["pristine_difference_observed"]
        and case["experimental_matches_same_process_samples"]
        and case["experimental_matches_new_process_samples"]
        and case["uninterrupted_samples_match_between_builds"]
        for case in cases
    )
    return {
        "sampled_repair_demonstrated_for_every_case": passes,
        "new_state_evidence_scope": "configured-fixtures-and-sampled-signals-only",
        "observed_legacy_divergence_cases": sum(case["legacy_difference_observed"] for case in cases),
        "legacy_exact_replay_supported": False,
        "public_checkpoint_input_allowed": False,
        "production_provider_changed": False,
    }


def verify_support_windows(args):
    """Compare separately SHA-pinned native workers, never exchanging snapshots."""
    specs = args.support_window
    require(2 <= len(specs) <= 4 and args.pristine_sha256 != args.candidate_sha256,
            "supply two to four fictional requests and two different trusted builds")
    plans = []
    for path, cut in specs:
        raw = read_regular(Path(path), 4096)
        plan = prepare(raw, cut.encode("ascii"))
        plans.append((digest(raw), plan))
    require(len({plan.profile for _,plan in plans}) == len(plans),
            "each fictional comparison must have a distinct profile")
    candidate_commit = candidate_revision(args.candidate_layout)
    with tempfile.TemporaryDirectory(prefix="simumonde-oxygen-window-audit-") as work:
        root = Path(work)
        pristine = stage_binary(args.pristine,args.pristine_sha256,root/"pristine")
        candidate = stage_binary(args.candidate,args.candidate_sha256,root/"candidate")
        assets = root/"assets"
        actual,_ = snapshot_data(args.data,assets)
        require(actual == MANIFEST_SHA, "unexpected native technical data manifest")
        def compare(plan, arm):
            wire = [str(assets),*plan.native_arguments(arm)]
            a, resumed_a = read_trace(native(pristine,"--copd-private-support-replay",wire),
                                      plan,arm,REVISION[:7])
            b, resumed_b = read_trace(native(candidate,"--copd-private-support-replay",wire),
                                      plan,arm,candidate_commit)
            i = plan.grid.index(plan.cut)
            suffix = plan.grid[i:]
            record = {
                "arm":arm, "postcut_pairs":len(suffix),
                "pristine_restore_difference":measured_differences(a[i:],resumed_a,suffix),
                "experimental_restore_difference":measured_differences(b[i:],resumed_b,suffix),
                "continuous_cross_build_difference":measured_differences(a,b,plan.grid),
            }
            return a,b,record
        with ThreadPoolExecutor(max_workers=3) as pool:
            cases=[]
            for request_sha,plan in plans:
                executions=list(pool.map(lambda arm: compare(plan,arm),WINDOW_ARMS))
                stop=plan.grid.index(plan.on)+1
                for build in (0,1):
                    reference=executions[0][build]
                    require(all(not measured_differences(reference[:stop],result[build][:stop],plan.grid[:stop])
                                for result in executions[1:]),"the no-support reference does not match the pre-support prefix")
                cases.append({"request_sha256":request_sha,"event_ms":plan.event,"support_ms":plan.on,
                              "cut_ms":plan.cut,"withdrawal_ms":plan.off,
                              "arms":[x[2] for x in executions]})
    records=[arm for case in cases for arm in case["arms"]]
    return {"scope":"private-in-process-fictional-support-window-audit-v1","cases":cases,
            "sampled_signal_pairs":sum(a["postcut_pairs"] for a in records)*len(WINDOW_SIGNALS),
            "sampled_repair_demonstrated_for_every_arm":all(a["pristine_restore_difference"]
                and not (a["experimental_restore_difference"] or a["continuous_cross_build_difference"])
                for a in records),
            "trusted_pristine_sha256":args.pristine_sha256,"trusted_candidate_sha256":args.candidate_sha256,
            "native_provider_changed":False,"checkpoint_input_allowed":False,
            "native_state_distributed":False,"general_replay_guarantee":False,"clinical_validation":False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("data","pristine","candidate"):
        parser.add_argument("--"+name,type=Path,required=True)
    for name in ("pristine","candidate"):
        parser.add_argument("--"+name+"-sha256",required=True)
    parser.add_argument("--candidate-layout", choices=("source-export", "pinned-worktree"),
                        default="source-export",
                        help="how the SHA-pinned candidate was built; never inferred from its output")
    studies=parser.add_mutually_exclusive_group()
    studies.add_argument("--matrix",type=Path,help="bounded fictional case matrix")
    studies.add_argument("--support-window",action="append",nargs=2,metavar=("RECIPE","CUT_MS"),
                         help="audit a fictional support-window recipe at an interior sample; supply for two to four cases")
    parser.add_argument("--require-sampled-repair", action="store_true",
                        help="fail a supplied matrix if any sampled candidate arm still diverges")
    args=parser.parse_args()
    if args.require_sampled_repair and not (args.matrix or args.support_window):
        parser.error("--require-sampled-repair needs --matrix or --support-window")
    try:
        if args.support_window:
            report=verify_support_windows(args)
            print(json.dumps(report,sort_keys=True))
            if args.require_sampled_repair and not report["sampled_repair_demonstrated_for_every_arm"]:
                raise SystemExit(3)
            return
        raw=read_regular(args.matrix,MATRIX_LIMIT) if args.matrix else None
        matrix=parse_matrix(raw) if raw is not None else None
        report=verify(args,matrix,digest(raw) if raw is not None else None)
        if matrix is not None:
            report["observed_coverage"]=summarize(matrix,report["cases"])
            report["compatibility"]=matrix_gate(report["observed_coverage"])
    except (OSError,ValueError,TypeError,subprocess.SubprocessError) as error:
        parser.exit(2, f"restore experiment refused: {error}\n")
    if matrix is not None:
        # The expanded report records observations, it does not certify replay.
        print(json.dumps(report,sort_keys=True))
        if args.require_sampled_repair and not report["compatibility"]["sampled_repair_demonstrated_for_every_case"]:
            raise SystemExit(3)
        return
    report["sampled_gap_closed"]=closes_sampled_gap(report)
    print(json.dumps(report,sort_keys=True))
    raise SystemExit(0 if report["sampled_gap_closed"] else 1)


if __name__ == "__main__":
    main()
