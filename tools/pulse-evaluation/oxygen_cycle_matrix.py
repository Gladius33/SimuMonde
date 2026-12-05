"""Bounds for additional fictional native snapshot regression cases."""
from dataclasses import dataclass
import math
import re

from study_inputs import DECIMAL, require

SCHEMA=b"simumonde-fictional-oxygen-cycle-matrix-v1"
LIMIT=8192
MAX_CASES=6


@dataclass(frozen=True)
class Case:
    case_id: str
    native: tuple


def bounded_scalar(raw,lo,hi):
    require(len(raw)<=32 and DECIMAL.fullmatch(raw),"invalid fictional matrix scalar")
    value=float(raw)
    require(math.isfinite(value) and lo<=value<=hi,"fictional matrix scalar outside supported bounds")
    return format(value,".17g")


def offset(raw):
    require(re.fullmatch(rb"(?:0|[1-9][0-9]{0,4})",raw),"invalid fictional matrix time")
    t=int(raw)
    require(t<=60000 and t%100==0,"fictional matrix time outside bounded native grid")
    return t


def parse_matrix(raw):
    require(0<len(raw)<=LIMIT and raw.isascii() and raw.endswith(b"\n") and b"\r" not in raw,
            "invalid bounded fictional matrix")
    head,*records=raw[:-1].split(b"\n")
    require(head==SCHEMA and 2<=len(records)<=MAX_CASES,"invalid fictional matrix schema or case count")
    scenarios=[]
    unique_inputs=set()
    for index,line in enumerate(records,1):
        field=line.split(b"\t")
        require(13<=len(field)<=25 and field[0]==b"case" and field[1]==f"case-{index:02}".encode("ascii"),
                "unexpected fictional matrix case order or width")
        _,case_id,sex,age,height,weight,shape,onset,cut,*grid=field
        require(sex in (b"female",b"male"),"unsupported fictional sex model")
        params = tuple(bounded_scalar(v,*bounds) for v,bounds in zip((age,height,weight),
                                              ((18,65),(1.,2.5),(30,200)),strict=True))
        coefficient=bounded_scalar(shape,.01,.35)
        onset,cut=offset(onset),offset(cut)
        times=tuple(map(offset,grid))
        require(times[0]==0 and all(a<b for a,b in zip(times,times[1:]))
                and 0<onset<cut<times[-1] and onset in times and cut in times
                and sum(t>cut for t in times)>=2,"invalid sampled onset or checkpoint grid")
        native=((sex.decode("ascii"),*params),coefficient,onset,cut,times)
        require(native not in unique_inputs,"duplicate fictional native procedure")
        unique_inputs.add(native)
        scenarios.append(Case(case_id.decode("ascii"),native))
    require(len({case.native[0] for case in scenarios})>=2,"the matrix must exercise two distinct inputs")
    return tuple(scenarios)


def summarize(matrix,observed):
    """Report closure only at paired signals in the advertised time sample set."""
    require(isinstance(observed,list) and len(observed)==len(matrix),"missing fictional case evidence")
    cases=[]
    for expected,record in zip(matrix,observed,strict=True):
        profile,_,_,cut,grid=expected.native
        suffix=set(t for t in grid if t>=cut)
        require(record["case_id"]==expected.case_id,"unbound fictional case receipt")
        for mode in ("pristine","experimental"):
            parts=record[mode]
            require((parts["profile"],parts["cut_ms"],parts["postcut_pairs"])==
                    (profile[0],cut,len(suffix)),"unbound sampled checkpoint evidence")
        scans=((record["pristine"]["same_process"],suffix),(record["pristine"]["new_process"],suffix),
               (record["pristine"]["legacy_in_candidate"],suffix),
               (record["experimental"]["same_process"],suffix),(record["experimental"]["new_process"],suffix),
               (record["uninterrupted_trace_diff"],set(grid)))
        for signals,times in scans:
            require(isinstance(signals,dict),"missing grouped measured evidence")
            for difference in signals.values():
                require(type(difference["count"]) is int and 0<difference["count"]<=len(times)
                        and type(difference["first_ms"]) is int and difference["first_ms"] in times
                        and type(difference["max_abs"]) in (int,float)
                        and math.isfinite(difference["max_abs"]) and difference["max_abs"]>=0,
                        "invalid grouped observed difference")
        pristine_same,pristine_new,legacy,patched_same,patched_new,live=(group for group,_ in scans)
        cases.append({
            "case_id":expected.case_id,
            "cut_ms":cut,
            "postcut_pairs":len(suffix),
            "pristine_difference_observed":bool(pristine_same or pristine_new),
            "legacy_difference_observed":bool(legacy),
            "experimental_matches_same_process_samples":not patched_same,
            "experimental_matches_new_process_samples":not patched_new,
            "uninterrupted_samples_match_between_builds":not live,
        })
    return {
        "cases":cases,
        "pair_count":sum(case["postcut_pairs"] for case in cases),
        "pristine_cases_with_differences":sum(case["pristine_difference_observed"] for case in cases),
        "legacy_cases_with_differences":sum(case["legacy_difference_observed"] for case in cases),
        "experimental_cases_with_any_sample_difference":sum(
            not (case["experimental_matches_same_process_samples"] and case["experimental_matches_new_process_samples"])
            for case in cases
        ),
        "uninterrupted_cases_with_any_sample_difference":sum(
            not case["uninterrupted_samples_match_between_builds"] for case in cases
        ),
        "scope":"observed-grid-and-signals-only",
        "guarantees_other_checkpoints":False,
    }
